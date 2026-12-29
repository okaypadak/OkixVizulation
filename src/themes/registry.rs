use crate::audio::AudioFrame;
use crate::shaders::{ColorPalette, ShaderEngine};
use crate::themes::items;
use crate::themes::{ThemeCategory, VisualizerTheme};
use macroquad::prelude::*;

struct ThemeEntry {
    theme: Box<dyn VisualizerTheme>,
    material: Option<Material>,
}

pub struct ThemeMeta {
    pub index: usize,
    pub id: &'static str,
    pub name: &'static str,
    pub category: ThemeCategory,
}

const CROSSFADE_DURATION: f32 = 0.55;

pub struct ThemeRegistry {
    entries: Vec<ThemeEntry>,
    active_index: usize,
    prev_index: Option<usize>,
    fade_progress: f32,
}

impl ThemeRegistry {
    pub fn new(shader_engine: &ShaderEngine, initial_id: Option<&str>) -> Self {
        let themes: Vec<Box<dyn VisualizerTheme>> = vec![
            // 2D Themes
            Box::new(items::pulse_ring::PulseRingTheme),
            Box::new(items::cyber_bars::CyberBarsTheme),
            Box::new(items::fluid_wave::FluidWaveTheme),
            Box::new(items::particles::ParticlesTheme),
            Box::new(items::clean_studio::CleanStudioTheme),
            Box::new(items::aurora::AuroraTheme),
            Box::new(items::mandala::MandalaTheme),
            Box::new(items::neon_rain::NeonRainTheme),
            Box::new(items::trance::TranceTheme::new()),
            Box::new(items::dubstep::DubstepTheme),
            Box::new(items::winamp::WinampTheme::new()),
            Box::new(items::milkdrop::MilkDropTheme::new()),
            // 3D Themes
            Box::new(items::synthwave_grid::SynthwaveGridTheme),
            Box::new(items::audio_core::AudioCoreTheme),
            Box::new(items::eq_city::EqualizerCityTheme::new()),
            Box::new(items::warp_tunnel::WarpTunnelTheme),
            Box::new(items::orbit_field::OrbitFieldTheme),
            Box::new(items::black_hole::BlackHoleTheme),
            Box::new(items::ferrofluid::FerrofluidTheme),
            Box::new(items::vector_lab::VectorLabTheme),
            Box::new(items::wave_mesh::WaveMeshTheme::new()),
            Box::new(items::pyro_metal::PyroMetalTheme),
        ];

        let mut entries = Vec::with_capacity(themes.len());
        let mut active_index = 0;
        let target_id = initial_id.unwrap_or("winamp");

        for (i, theme) in themes.into_iter().enumerate() {
            if theme.id() == target_id {
                active_index = i;
            }
            let material = theme
                .fragment_shader()
                .map(|src| shader_engine.compile_fragment(theme.name(), src));
            entries.push(ThemeEntry { theme, material });
        }

        Self {
            entries,
            active_index,
            prev_index: None,
            fade_progress: 1.0,
        }
    }

    pub fn active_index(&self) -> usize {
        self.active_index
    }

    pub fn active_meta(&self) -> ThemeMeta {
        let t = &self.entries[self.active_index].theme;
        ThemeMeta {
            index: self.active_index,
            id: t.id(),
            name: t.name(),
            category: t.category(),
        }
    }

    pub fn list_category(&self, category: ThemeCategory) -> Vec<ThemeMeta> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.theme.category() == category)
            .map(|(index, e)| ThemeMeta {
                index,
                id: e.theme.id(),
                name: e.theme.name(),
                category: e.theme.category(),
            })
            .collect()
    }

    pub fn select(&mut self, index: usize) {
        if index < self.entries.len() && index != self.active_index {
            self.prev_index = Some(self.active_index);
            self.active_index = index;
            self.fade_progress = 0.0;
        }
    }

    pub fn next(&mut self) {
        if !self.entries.is_empty() {
            let next = (self.active_index + 1) % self.entries.len();
            self.select(next);
        }
    }

    pub fn prev(&mut self) {
        if !self.entries.is_empty() {
            let len = self.entries.len();
            let prev = (self.active_index + len - 1) % len;
            self.select(prev);
        }
    }

    pub fn select_random(&mut self, seed: u64) {
        if self.entries.len() <= 1 {
            return;
        }
        let mut next = (seed as usize) % self.entries.len();
        if next == self.active_index {
            next = (next + 1) % self.entries.len();
        }
        self.select(next);
    }

    pub fn render_active(
        &mut self,
        shader_engine: &mut ShaderEngine,
        frame: &AudioFrame,
        palette: ColorPalette,
        dt: f32,
        w: f32,
        h: f32,
    ) {
        if self.fade_progress < 1.0 {
            self.fade_progress = (self.fade_progress + dt / CROSSFADE_DURATION).min(1.0);
            if self.fade_progress >= 1.0 {
                self.prev_index = None;
            }
        }

        let both_shaders = self.entries[self.active_index].material.is_some()
            && self
                .prev_index
                .map(|i| self.entries[i].material.is_some())
                .unwrap_or(true);

        let needs_composite = (self.prev_index.is_some() || palette != ColorPalette::Original)
            && self.entries[self.active_index].material.is_some()
            && both_shaders;

        if !needs_composite {
            let entry = &mut self.entries[self.active_index];
            clear_background(entry.theme.clear_color(frame));
            if let Some(mat) = &entry.material {
                shader_engine.draw_material(mat, frame, w, h);
            } else {
                entry.theme.render_custom(frame, shader_engine);
            }

            // Smooth fade-in veil when transitioning involving a custom 3D / ping-pong theme.
            if self.prev_index.is_some() && self.fade_progress < 1.0 {
                let veil_alpha = (1.0 - self.fade_progress).powf(1.6) * 0.92;
                draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, veil_alpha));
            }
            return;
        }

        let (rt_a, rt_b) = shader_engine.ensure_composite_targets(w, h);
        let tw = rt_a.texture.width();
        let th = rt_a.texture.height();

        {
            set_camera(&Camera2D {
                render_target: Some(rt_b.clone()),
                zoom: vec2(2.0 / tw, 2.0 / th),
                target: vec2(tw * 0.5, th * 0.5),
                ..Default::default()
            });
            let entry = &mut self.entries[self.active_index];
            clear_background(entry.theme.clear_color(frame));
            if let Some(mat) = &entry.material {
                shader_engine.draw_material(mat, frame, tw, th);
            }
            set_default_camera();
        }

        let mix_val = if let Some(prev_i) = self.prev_index {
            set_camera(&Camera2D {
                render_target: Some(rt_a.clone()),
                zoom: vec2(2.0 / tw, 2.0 / th),
                target: vec2(tw * 0.5, th * 0.5),
                ..Default::default()
            });
            let entry = &mut self.entries[prev_i];
            clear_background(entry.theme.clear_color(frame));
            if let Some(mat) = &entry.material {
                shader_engine.draw_material(mat, frame, tw, th);
            }
            set_default_camera();
            self.fade_progress
        } else {
            1.0
        };

        shader_engine.composite_to_screen(
            rt_a.texture.clone(),
            rt_b.texture.clone(),
            mix_val,
            palette,
            w,
            h,
        );
    }
}
