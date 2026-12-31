use crate::audio::AudioFrame;
use crate::shaders::{ColorPalette, ShaderEngine};
use crate::themes::{ThemeCategory, VisualizerTheme};
use crate::viz::{discover_viz_packages, VizTheme};
use macroquad::prelude::*;

struct EmptyStageTheme;

impl VisualizerTheme for EmptyStageTheme {
    fn id(&self) -> &'static str {
        "awaiting-design"
    }

    fn name(&self) -> &'static str {
        "Yeni Tasarım Bekleniyor"
    }

    fn category(&self) -> ThemeCategory {
        ThemeCategory::ThreeD
    }

    fn clear_color(&self, _frame: &AudioFrame) -> Color {
        Color::new(0.012, 0.015, 0.028, 1.0)
    }

    fn render_custom(&mut self, frame: &AudioFrame, _engine: &ShaderEngine) {
        let w = screen_width();
        let h = screen_height();
        let cx = w * 0.5;
        let cy = h * 0.5;
        let pulse = 1.0 + frame.bass * 0.12;
        draw_circle_lines(cx, cy, 88.0 * pulse, 2.0, Color::new(0.2, 0.72, 1.0, 0.35));
        draw_circle_lines(cx, cy, 128.0 * (1.0 + frame.mid * 0.06), 1.0, Color::new(0.45, 0.35, 1.0, 0.2));
    }
}

pub struct ThemeMeta {
    pub index: usize,
    pub id: &'static str,
    pub name: &'static str,
    pub category: ThemeCategory,
}

pub struct ThemeRegistry {
    themes: Vec<Box<dyn VisualizerTheme>>,
    active: usize,
}

impl ThemeRegistry {
    pub fn new(initial_id: Option<&str>) -> Self {
        let mut themes: Vec<Box<dyn VisualizerTheme>> = Vec::new();
        for path in discover_viz_packages() {
            if let Ok(vt) = VizTheme::load_from_path(&path) {
                themes.push(Box::new(vt));
            }
        }
        if themes.is_empty() {
            themes.push(Box::new(EmptyStageTheme));
        }

        let active = initial_id
            .and_then(|id| themes.iter().position(|t| t.id() == id))
            .unwrap_or(0);

        Self { themes, active }
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active_meta(&self) -> ThemeMeta {
        let t = &self.themes[self.active];
        ThemeMeta {
            index: self.active,
            id: t.id(),
            name: t.name(),
            category: t.category(),
        }
    }

    pub fn list_category(&self, category: ThemeCategory) -> Vec<ThemeMeta> {
        self.themes
            .iter()
            .enumerate()
            .filter(|(_, t)| t.category() == category)
            .map(|(index, t)| ThemeMeta {
                index,
                id: t.id(),
                name: t.name(),
                category: t.category(),
            })
            .collect()
    }

    pub fn select(&mut self, index: usize) {
        if index < self.themes.len() {
            self.active = index;
        }
    }

    pub fn next(&mut self) {
        if !self.themes.is_empty() {
            self.active = (self.active + 1) % self.themes.len();
        }
    }

    pub fn prev(&mut self) {
        if !self.themes.is_empty() {
            self.active = (self.active + self.themes.len() - 1) % self.themes.len();
        }
    }

    pub fn select_random(&mut self, seed: u64) {
        if self.themes.len() > 1 {
            let mut next = (seed as usize) % self.themes.len();
            if next == self.active {
                next = (next + 1) % self.themes.len();
            }
            self.active = next;
        }
    }

    pub fn render_active(
        &mut self,
        shader_engine: &mut ShaderEngine,
        frame: &AudioFrame,
        _palette: ColorPalette,
        _dt: f32,
        _w: f32,
        _h: f32,
    ) {
        let theme = &mut self.themes[self.active];
        clear_background(theme.clear_color(frame));
        theme.render_custom(frame, shader_engine);
    }
}
