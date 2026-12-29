use macroquad::prelude::*;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

/// Optional MP4 screen recorder powered by `ffmpeg` (when available on PATH).
pub struct VideoRecorder {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    width: usize,
    height: usize,
    output_path: Option<PathBuf>,
    flip_buf: Vec<u8>,
    frame_accum: f32,
}

impl VideoRecorder {
    pub fn new() -> Self {
        Self {
            child: None,
            stdin: None,
            width: 0,
            height: 0,
            output_path: None,
            flip_buf: Vec::new(),
            frame_accum: 0.0,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.child.is_some()
    }

    pub fn start(&mut self, w: usize, h: usize) -> Result<String, String> {
        if self.is_recording() {
            return Ok("Kayıt zaten sürüyor".to_string());
        }
        // Ensure even dimensions for H.264 yuv420p.
        let ew = (w & !1).max(64);
        let eh = (h & !1).max(64);

        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let file_name = format!("pulse_record_{}.mp4", ts);
        let out_path = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(&file_name);

        let mut child = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s",
                &format!("{}x{}", ew, eh),
                "-r",
                "30",
                "-i",
                "-",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "20",
                "-pix_fmt",
                "yuv420p",
                out_path.to_str().unwrap_or(&file_name),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Video kaydı için ffmpeg bulunamadı".to_string())?;

        self.stdin = child.stdin.take();
        self.child = Some(child);
        self.width = ew;
        self.height = eh;
        self.output_path = Some(out_path);
        self.flip_buf.resize(ew * eh * 4, 0);
        self.frame_accum = 0.0;

        Ok(format!("Kayıt başladı: {} ({}x{})", file_name, ew, eh))
    }

    pub fn capture_frame(&mut self, dt: f32) {
        if !self.is_recording() {
            return;
        }
        self.frame_accum += dt;
        // Record at smooth 30 fps.
        if self.frame_accum < 1.0 / 30.0 {
            return;
        }
        self.frame_accum %= 1.0 / 30.0;

        let img = get_screen_data();
        let src_w = img.width();
        let src_h = img.height();
        let copy_w = self.width.min(src_w);
        let copy_h = self.height.min(src_h);
        let row_bytes = copy_w * 4;
        let dst_stride = self.width * 4;
        let src_stride = src_w * 4;

        // OpenGL screen data is bottom-up, flip vertically for ffmpeg.
        for y in 0..copy_h {
            let src_row = (src_h - 1 - y) * src_stride;
            let dst_row = y * dst_stride;
            if src_row + row_bytes <= img.bytes.len() && dst_row + row_bytes <= self.flip_buf.len()
            {
                self.flip_buf[dst_row..dst_row + row_bytes]
                    .copy_from_slice(&img.bytes[src_row..src_row + row_bytes]);
            }
        }

        if let Some(stdin) = &mut self.stdin {
            if stdin.write_all(&self.flip_buf).is_err() {
                self.stop();
            }
        }
    }

    pub fn stop(&mut self) -> Option<String> {
        self.stdin.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.wait();
            return self
                .output_path
                .take()
                .and_then(|p| p.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()))
                .map(|name| format!("Kayıt kaydedildi: {}", name));
        }
        None
    }
}

impl Drop for VideoRecorder {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
