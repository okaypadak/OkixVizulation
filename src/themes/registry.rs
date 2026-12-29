use crate::audio::AudioFrame;
use crate::shaders::ShaderEngine;
use crate::themes::items;
use crate::themes::{ThemeCategory, VisualizerTheme};
use macroquad::prelude::*;

struct ThemeEntry {
    theme: Box<dyn VisualizerTheme>,
    material: Option<Material>,
}

pub struct ThemeMeta {
    pub index: usize,
    pub name: &'static str,
    pub category: ThemeCategory,
}

pub struct ThemeRegistry {
    entries: Vec<ThemeEntry>,
    active_index: usize,
}

impl ThemeRegistry {
    pub fn new(shader_engine: &ShaderEngine) -> Self {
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
            // 3D Themes
            Box::new(items::synthwave_grid::SynthwaveGridTheme),
            Box::new(items::audio_core::AudioCoreTheme),
            Box::new(items::eq_city::EqualizerCityTheme),
            Box::new(items::warp_tunnel::WarpTunnelTheme),
            Box::new(items::orbit_field::OrbitFieldTheme),
            Box::new(items::black_hole::BlackHoleTheme),
            Box::new(items::ferrofluid::FerrofluidTheme),
            Box::new(items::vector_lab::VectorLabTheme),
            Box::new(items::wave_mesh::WaveMeshTheme),
            Box::new(items::pyro_metal::PyroMetalTheme),
        ];

        let mut entries = Vec::with_capacity(themes.len());
        let mut active_index = 0;

        for (i, theme) in themes.into_iter().enumerate() {
            if theme.id() == "winamp" {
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
        }
    }

    pub fn active_index(&self) -> usize {
        self.active_index
    }

    pub fn active_meta(&self) -> ThemeMeta {
        let t = &self.entries[self.active_index].theme;
        ThemeMeta {
            index: self.active_index,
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
                name: e.theme.name(),
                category: e.theme.category(),
            })
            .collect()
    }

    pub fn select(&mut self, index: usize) {
        if index < self.entries.len() {
            self.active_index = index;
        }
    }

    pub fn next(&mut self) {
        if !self.entries.is_empty() {
            self.active_index = (self.active_index + 1) % self.entries.len();
        }
    }

    pub fn prev(&mut self) {
        if !self.entries.is_empty() {
            let len = self.entries.len();
            self.active_index = (self.active_index + len - 1) % len;
        }
    }

    pub fn render_active(
        &mut self,
        shader_engine: &ShaderEngine,
        frame: &AudioFrame,
        w: f32,
        h: f32,
    ) {
        let entry = &mut self.entries[self.active_index];
        clear_background(entry.theme.clear_color(frame));
        if let Some(mat) = &entry.material {
            shader_engine.draw_material(mat, frame, w, h);
        } else {
            entry.theme.render_custom(frame, shader_engine);
        }
    }
}
