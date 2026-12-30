//! Renderer-agnostic binding evaluator, timeline controller, and atomic scene state machine.

use std::collections::HashMap;
use std::path::Path;
use uuid::Uuid;
use viz_audio::FeatureFrame;
use viz_contract::{
    property_rule, Binding, BindingMode, BindingTarget, CurveKind, Manifest,
};
use viz_package::{load_and_validate_package, LoadOutcome, ValidatedPackage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineState {
    Idle,
    Validating,
    Loading,
    Ready,
    Playing,
    Paused,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, Default)]
pub struct NodeState {
    pub scale_uniform: f32,
    pub rotation_offset: [f32; 3],
    pub translation_offset: [f32; 3],
    pub emission_multiplier: f32,
    pub light_intensity_multiplier: f32,
}

impl NodeState {
    pub fn identity() -> Self {
        Self {
            scale_uniform: 1.0,
            rotation_offset: [0.0; 3],
            translation_offset: [0.0; 3],
            emission_multiplier: 1.0,
            light_intensity_multiplier: 1.0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DesiredState {
    pub time_seconds: f64,
    pub nodes: HashMap<Uuid, NodeState>,
    pub effect_spawn_rates: HashMap<String, f32>,
}

fn eval_curve(u: f32, curve: CurveKind) -> f32 {
    match curve {
        CurveKind::Linear => u,
        CurveKind::EaseIn => u * u,
        CurveKind::EaseOut => 1.0 - (1.0 - u) * (1.0 - u),
        CurveKind::Smoothstep => u * u * (3.0 - 2.0 * u),
    }
}

pub struct BindingEvaluator {
    bindings: Vec<Binding>,
    values: Vec<f32>,
    sensitivity: f32,
}

impl BindingEvaluator {
    pub fn from_manifest(manifest: &Manifest) -> Self {
        let values = manifest
            .bindings
            .iter()
            .map(|b| Self::map_goal(b, 0.0, manifest.controls.sensitivity))
            .collect();
        Self {
            bindings: manifest.bindings.clone(),
            values,
            sensitivity: manifest.controls.sensitivity,
        }
    }

    pub fn set_sensitivity(&mut self, s: f32) {
        self.sensitivity = s.clamp(0.0, 4.0);
    }

    pub fn reset(&mut self) {
        for (i, b) in self.bindings.iter().enumerate() {
            self.values[i] = Self::map_goal(b, 0.0, self.sensitivity);
        }
    }

    fn map_goal(b: &Binding, raw_feature: f32, sensitivity: f32) -> f32 {
        let s = (raw_feature * sensitivity).clamp(0.0, 1.0);
        let span = (b.input_range[1] - b.input_range[0]).max(1e-6);
        let u = ((s - b.input_range[0]) / span).clamp(0.0, 1.0);
        let c = eval_curve(u, b.curve);
        b.output_range[0] + c * (b.output_range[1] - b.output_range[0])
    }

    pub fn step(&mut self, features: &FeatureFrame, dt: f32, time_seconds: f64) -> DesiredState {
        let mut out = DesiredState {
            time_seconds,
            nodes: HashMap::new(),
            effect_spawn_rates: HashMap::new(),
        };
        let dt_safe = dt.max(0.0);

        for (i, b) in self.bindings.iter().enumerate() {
            let feat = features.signal(b.input);
            let goal = Self::map_goal(b, feat, self.sensitivity);
            let cur = self.values[i];
            let tau_ms = if goal >= cur { b.attack_ms } else { b.release_ms };
            let next = if tau_ms <= 0.0 {
                goal
            } else {
                let tau_s = tau_ms / 1000.0;
                let alpha = 1.0 - (-dt_safe / tau_s).exp();
                cur + alpha * (goal - cur)
            };
            self.values[i] = next;

            let prop_name = match &b.target {
                BindingTarget::Node { property, .. } => property.as_str(),
                BindingTarget::Effect { property, .. } => property.as_str(),
            };
            let clamped = if let Some(rule) = property_rule(prop_name) {
                next.clamp(rule.min, rule.max)
            } else {
                next
            };

            match &b.target {
                BindingTarget::Node { node, property } => {
                    let ns = out.nodes.entry(*node).or_insert_with(NodeState::identity);
                    match (property.as_str(), b.mode) {
                        ("scale.uniform", BindingMode::Multiply) => ns.scale_uniform = clamped,
                        ("rotation.x", BindingMode::Add) => ns.rotation_offset[0] = clamped,
                        ("rotation.y", BindingMode::Add) => ns.rotation_offset[1] = clamped,
                        ("rotation.z", BindingMode::Add) => ns.rotation_offset[2] = clamped,
                        ("translation.x", BindingMode::Add) => ns.translation_offset[0] = clamped,
                        ("translation.y", BindingMode::Add) => ns.translation_offset[1] = clamped,
                        ("translation.z", BindingMode::Add) => ns.translation_offset[2] = clamped,
                        ("material.emissionMultiplier", BindingMode::Set) => ns.emission_multiplier = clamped,
                        ("light.intensityMultiplier", BindingMode::Set) => ns.light_intensity_multiplier = clamped,
                        _ => {}
                    }
                }
                BindingTarget::Effect { effect, property } => {
                    if property == "spawnRate" {
                        out.effect_spawn_rates.insert(effect.clone(), clamped);
                    }
                }
            }
        }
        out
    }
}

pub struct RuntimeSession {
    pub state: EngineState,
    pub active_package: Option<ValidatedPackage>,
    pub evaluator: Option<BindingEvaluator>,
    pub scene_time: f64,
}

impl RuntimeSession {
    pub fn new() -> Self {
        Self {
            state: EngineState::Idle,
            active_package: None,
            evaluator: None,
            scene_time: 0.0,
        }
    }

    /// Atomic package load / hot-swap: on failure, the previous active scene remains intact.
    pub fn load_package(&mut self, path: &Path) -> Result<(), viz_contract::ValidationReport> {
        let prev_state = self.state;
        self.state = EngineState::Validating;
        match load_and_validate_package(path) {
            LoadOutcome::Invalid(report) => {
                // Restore previous scene state if one was already active
                self.state = if self.active_package.is_some() {
                    prev_state
                } else {
                    EngineState::Failed
                };
                Err(report)
            }
            LoadOutcome::Valid(pkg) => {
                self.state = EngineState::Loading;
                let eval = BindingEvaluator::from_manifest(&pkg.manifest);
                self.active_package = Some(pkg);
                self.evaluator = Some(eval);
                self.scene_time = 0.0;
                self.state = EngineState::Ready;
                Ok(())
            }
        }
    }

    pub fn play(&mut self) {
        if self.active_package.is_some() {
            self.state = EngineState::Playing;
        }
    }

    pub fn pause(&mut self) {
        if self.state == EngineState::Playing {
            self.state = EngineState::Paused;
        }
    }

    pub fn seek(&mut self, seconds: f64) {
        if let Some(pkg) = &self.active_package {
            let dur = pkg.manifest.timeline.duration_seconds;
            self.scene_time = if pkg.manifest.timeline.loop_flag {
                seconds.rem_euclid(dur)
            } else {
                seconds.clamp(0.0, dur)
            };
            if let Some(ev) = &mut self.evaluator {
                ev.reset();
            }
        }
    }

    pub fn tick(&mut self, features: &FeatureFrame, dt: f32) -> Option<DesiredState> {
        let pkg = self.active_package.as_ref()?;
        if self.state == EngineState::Playing {
            let dur = pkg.manifest.timeline.duration_seconds;
            self.scene_time += dt as f64;
            if pkg.manifest.timeline.loop_flag {
                self.scene_time = self.scene_time.rem_euclid(dur);
            } else if self.scene_time > dur {
                self.scene_time = dur;
            }
        }
        self.evaluator
            .as_mut()
            .map(|ev| ev.step(features, dt, self.scene_time))
    }
}

impl Default for RuntimeSession {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use viz_contract::AudioInput;

    #[test]
    fn normative_bass_scale_example_and_no_drift() {
        let b = Binding {
            id: "bass-test".into(),
            target: BindingTarget::Node {
                node: Uuid::nil(),
                property: "scale.uniform".into(),
            },
            input: AudioInput::Bass,
            mode: BindingMode::Multiply,
            input_range: [0.0, 1.0],
            output_range: [1.0, 1.5],
            curve: CurveKind::Linear,
            attack_ms: 0.0,
            release_ms: 0.0,
        };
        let mut ev = BindingEvaluator {
            bindings: vec![b],
            values: vec![1.0],
            sensitivity: 1.0,
        };
        let mut f = FeatureFrame::default();
        f.bands[1] = 0.8;
        let mut last_scale = 0.0;
        for _ in 0..10_000 {
            let state = ev.step(&f, 1.0 / 60.0, 0.0);
            last_scale = state.nodes[&Uuid::nil()].scale_uniform;
        }
        assert!((last_scale - 1.4).abs() < 1e-6, "expected 1.4, got {last_scale}");
        let base_scale = 2.0_f32;
        assert!(((base_scale * last_scale) - 2.8).abs() < 1e-5);
    }
}
