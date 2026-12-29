use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct AppSettings {
    pub theme_id: String,
    pub gain: f32,
    pub volume: f32,
    pub speed: f32,
    pub palette: usize,
    pub dj_mode: bool,
    pub dj_interval_secs: f32,
    pub last_device: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme_id: "winamp".to_string(),
            gain: 1.35,
            volume: 0.90,
            speed: 1.0,
            palette: 0,
            dj_mode: false,
            dj_interval_secs: 30.0,
            last_device: String::new(),
        }
    }
}

impl AppSettings {
    fn config_path() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                return Some(
                    PathBuf::from(appdata)
                        .join("pulse_visualizer")
                        .join("settings.cfg"),
                );
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
                return Some(
                    PathBuf::from(xdg)
                        .join("pulse_visualizer")
                        .join("settings.cfg"),
                );
            }
            if let Some(home) = std::env::var_os("HOME") {
                return Some(
                    PathBuf::from(home)
                        .join(".config")
                        .join("pulse_visualizer")
                        .join("settings.cfg"),
                );
            }
        }
        None
    }

    pub fn load() -> Self {
        let mut s = Self::default();
        let Some(path) = Self::config_path() else {
            return s;
        };
        let Ok(content) = fs::read_to_string(path) else {
            return s;
        };

        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            match key {
                "theme_id" => s.theme_id = val.to_string(),
                "gain" => {
                    if let Ok(n) = val.parse::<f32>() {
                        s.gain = n.clamp(0.25, 4.0);
                    }
                }
                "volume" => {
                    if let Ok(n) = val.parse::<f32>() {
                        s.volume = n.clamp(0.0, 1.5);
                    }
                }
                "speed" => {
                    if let Ok(n) = val.parse::<f32>() {
                        s.speed = n.clamp(0.35, 2.2);
                    }
                }
                "palette" => {
                    if let Ok(n) = val.parse::<usize>() {
                        s.palette = n.min(4);
                    }
                }
                "dj_mode" => s.dj_mode = val == "true" || val == "1",
                "dj_interval_secs" => {
                    if let Ok(n) = val.parse::<f32>() {
                        s.dj_interval_secs = n.clamp(10.0, 180.0);
                    }
                }
                "last_device" => s.last_device = val.to_string(),
                _ => {}
            }
        }

        s
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = format!(
            "theme_id={}\ngain={:.3}\nvolume={:.3}\nspeed={:.3}\npalette={}\ndj_mode={}\ndj_interval_secs={:.1}\nlast_device={}\n",
            self.theme_id,
            self.gain,
            self.volume,
            self.speed,
            self.palette,
            self.dj_mode,
            self.dj_interval_secs,
            self.last_device
        );
        let _ = fs::write(path, body);
    }
}
