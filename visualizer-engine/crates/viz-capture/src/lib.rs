//! FFmpeg discovery, shell-free rawvideo + audio mux subprocess, atomic output rename, and ffprobe check.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn media_command(name: &str) -> Command {
    let executable = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let configured = std::env::var_os("VISUALIZER_FFMPEG_DIR")
        .map(|dir| PathBuf::from(dir).join(&executable));
    let adjacent = std::env::current_exe().ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(&executable)))
        .filter(|path| path.is_file());
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(configured.or(adjacent).unwrap_or_else(|| executable.into()));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    command
}

#[cfg(windows)]
fn publish_new_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileW;

    let wide = |path: &Path| -> std::io::Result<Vec<u16>> {
        let mut chars: Vec<u16> = path.as_os_str().encode_wide().collect();
        if chars.contains(&0) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        chars.push(0);
        Ok(chars)
    };
    let source = wide(source)?;
    let destination = wide(destination)?;
    // Both UTF-16 buffers are NUL-terminated and valid for the duration of this call.
    if unsafe { MoveFileW(source.as_ptr(), destination.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn publish_new_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    std::fs::hard_link(source, destination)?;
    let _ = std::fs::remove_file(source);
    Ok(())
}

#[derive(Debug, Clone)]
pub struct EncoderInfo {
    pub ffmpeg_available: bool,
    pub ffprobe_available: bool,
    pub nvenc_available: bool,
    pub selected_default: String,
}

pub fn probe_encoders() -> EncoderInfo {
    let ffmpeg_ok = media_command("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    let ffprobe_ok = media_command("ffprobe")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    let nvenc_ok = if ffmpeg_ok {
        media_command("ffmpeg")
            .args(["-hide_banner", "-encoders"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains("h264_nvenc"))
            .unwrap_or(false)
    } else {
        false
    };

    // Default to libx264 in auto mode until a GPU render adapter is active;
    // h264_nvenc remains explicitly selectable via --encoder nvenc when available.
    let selected_default = "libx264".to_string();

    EncoderInfo {
        ffmpeg_available: ffmpeg_ok,
        ffprobe_available: ffprobe_ok,
        nvenc_available: nvenc_ok,
        selected_default,
    }
}

pub struct FfmpegPipe {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    diagnostics: Option<std::thread::JoinHandle<String>>,
    tmp_path: PathBuf,
    final_path: PathBuf,
    overwrite: bool,
    pub video_codec: String,
    finished: bool,
}

impl FfmpegPipe {
    pub fn start(
        output_path: &Path,
        audio_path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        encoder_pref: &str,
        overwrite: bool,
    ) -> Result<Self, String> {
        if output_path.exists() && !overwrite {
            return Err(format!(
                "ENCODER_FAILED: output '{}' already exists (pass --overwrite to replace).",
                output_path.display()
            ));
        }
        if let Some(parent) = output_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("ENCODER_FAILED: cannot create output dir: {e}"))?;
            }
        }
        let info = probe_encoders();
        if !info.ffmpeg_available {
            return Err("ENCODER_FAILED: install FFmpeg on PATH, place it beside the app, or set VISUALIZER_FFMPEG_DIR.".into());
        }

        let video_codec = match encoder_pref {
            "nvenc" => {
                if info.nvenc_available {
                    "h264_nvenc".to_string()
                } else {
                    eprintln!("WARN: h264_nvenc requested but unavailable; falling back to libx264.");
                    "libx264".to_string()
                }
            }
            "x264" => "libx264".to_string(),
            _ => {
                // Default to libx264 unless GPU adapter is explicitly active (avoids headless driver errors)
                "libx264".to_string()
            }
        };

        let pid = std::process::id();
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let tmp_name = format!(
            ".{}.{pid}.{seq}.{ts_ms}.tmp.mp4",
            output_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("render")
        );
        let tmp_path = output_path.with_file_name(tmp_name);

        let mut cmd = media_command("ffmpeg");
        cmd.args([
            "-n",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            &format!("{width}x{height}"),
            "-framerate",
            &fps.to_string(),
            "-i",
            "pipe:0",
            "-i",
            audio_path.to_str().ok_or("ENCODER_FAILED: invalid audio path encoding")?,
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c:v",
            &video_codec,
        ]);
        if video_codec == "libx264" {
            cmd.args(["-preset", "veryfast", "-crf", "20"]);
        }
        cmd.args([
            "-pix_fmt",
            "yuv420p",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-colorspace",
            "bt709",
            "-c:a",
            "aac",
            "-af",
            "apad",
            "-shortest",
            "-movflags",
            "+faststart",
            tmp_path.to_str().ok_or("ENCODER_FAILED: invalid temp path encoding")?,
        ]);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("ENCODER_FAILED: failed to spawn ffmpeg: {e}"))?;
        let stdin = child.stdin.take();
        let diagnostics = child.stderr.take().map(|mut stderr| {
            std::thread::spawn(move || {
                let mut saved = Vec::new();
                let mut buffer = [0; 4096];
                while let Ok(n) = stderr.read(&mut buffer) {
                    if n == 0 {
                        break;
                    }
                    let remaining = 32_768usize.saturating_sub(saved.len());
                    saved.extend_from_slice(&buffer[..n.min(remaining)]);
                }
                String::from_utf8_lossy(&saved).into_owned()
            })
        });

        Ok(Self {
            child: Some(child),
            stdin,
            diagnostics,
            tmp_path,
            final_path: output_path.to_path_buf(),
            overwrite,
            video_codec,
            finished: false,
        })
    }

    pub fn write_frame(&mut self, rgba: &[u8]) -> Result<(), String> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| "ENCODER_FAILED: ffmpeg stdin closed.".to_string())?;
        stdin
            .write_all(rgba)
            .map_err(|e| format!("ENCODER_FAILED: write frame failed: {e}"))
    }

    pub fn finish(mut self, mut keep_running: impl FnMut() -> bool) -> Result<Option<PathBuf>, String> {
        self.stdin.take(); // close pipe so ffmpeg flushes
        let child = self
            .child
            .as_mut()
            .ok_or_else(|| "ENCODER_FAILED: ffmpeg process already closed.".to_string())?;
        let status = loop {
            if !keep_running() {
                return Ok(None);
            }
            match child.try_wait().map_err(|e| format!("ENCODER_FAILED: wait failed: {e}"))? {
                Some(status) => break status,
                None => std::thread::sleep(Duration::from_millis(25)),
            }
        };
        self.child.take();
        let err_text = self.diagnostics.take().and_then(|reader| reader.join().ok()).unwrap_or_default();
        if !status.success() {
            return Err(format!("ENCODER_FAILED: ffmpeg exited with {status}: {err_text}"));
        }
        if !keep_running() {
            return Ok(None);
        }
        if self.overwrite {
            std::fs::rename(&self.tmp_path, &self.final_path)
        } else {
            // Publish without overwriting if another export created the destination first.
            publish_new_file(&self.tmp_path, &self.final_path)
        }
        .map_err(|e| format!("ENCODER_FAILED: could not publish output: {e}"))?;
        self.finished = true;
        Ok(Some(self.final_path.clone()))
    }
}

impl Drop for FfmpegPipe {
    fn drop(&mut self) {
        if !self.finished {
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some(reader) = self.diagnostics.take() {
                let _ = reader.join();
            }
            if self.tmp_path.exists() {
                let _ = std::fs::remove_file(&self.tmp_path);
            }
        }
    }
}

/// Inspect an encoded MP4 via ffprobe and return its JSON metadata.
pub fn probe_media(path: &Path) -> Result<serde_json::Value, String> {
    let out = media_command("ffprobe")
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_streams",
            "-show_format",
            path.to_str().ok_or("invalid path")?,
        ])
        .output()
        .map_err(|e| format!("ffprobe failed: {e}"))?;
    if !out.status.success() {
        return Err("ffprobe exited with non-zero status".into());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("invalid ffprobe json: {e}"))
}
