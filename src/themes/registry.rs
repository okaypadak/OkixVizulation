use crate::audio::AudioFrame;
use crate::shaders::{ColorPalette, ShaderEngine};
use crate::themes::{ThemeCategory, VisualizerTheme};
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
    theme: EmptyStageTheme,
}

impl ThemeRegistry {
    pub fn new(_initial_id: Option<&str>) -> Self {
        Self {
            theme: EmptyStageTheme,
        }
    }

    pub fn active_index(&self) -> usize {
        0
    }

    pub fn active_meta(&self) -> ThemeMeta {
        ThemeMeta {
            index: 0,
            id: self.theme.id(),
            name: self.theme.name(),
            category: self.theme.category(),
        }
    }

    pub fn list_category(&self, _category: ThemeCategory) -> Vec<ThemeMeta> {
        vec![self.active_meta()]
    }

    pub fn select(&mut self, _index: usize) {}
    pub fn next(&mut self) {}
    pub fn prev(&mut self) {}
    pub fn select_random(&mut self, _seed: u64) {}

    pub fn render_active(
        &mut self,
        shader_engine: &mut ShaderEngine,
        frame: &AudioFrame,
        _palette: ColorPalette,
        _dt: f32,
        _w: f32,
        _h: f32,
    ) {
        clear_background(self.theme.clear_color(frame));
        self.theme.render_custom(frame, shader_engine);
    }
}
