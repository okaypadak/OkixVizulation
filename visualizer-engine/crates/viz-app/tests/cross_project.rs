use std::collections::HashSet;
use std::path::PathBuf;
use viz_audio::FeatureFrame;
use viz_package::{load_and_validate_package, LoadOutcome};
use viz_render::{HeadlessBackend, RendererBackend};
use viz_runtime::RuntimeSession;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("contracts")
        .join("v1")
        .join("fixtures")
}

#[test]
fn all_positive_fixtures_validate_and_load_on_same_engine() {
    let dir = fixtures_dir();
    let mut session = RuntimeSession::new();
    let mut backend = HeadlessBackend::default();

    for name in ["minimal-static.viz", "energy-ring.viz", "bass-ring.viz"] {
        let p = dir.join(name);
        assert!(p.exists(), "fixture missing: {}", p.display());
        session
            .load_package(&p)
            .unwrap_or_else(|r| panic!("{name} should be valid, got {:?}", r.errors));
        let pkg = session.active_package.as_ref().unwrap();
        backend.load_scene(pkg).unwrap();
        session.play();
        let mut feat = FeatureFrame::default();
        feat.bands[1] = 0.75;
        let state = session.tick(&feat, 1.0 / 60.0).unwrap();
        backend.apply_frame(&state);
        backend.render_frame().unwrap();
        assert_eq!(backend.frames_rendered, 1);
    }
}

#[test]
fn validated_package_retains_the_original_glb_payload() {
    let path = fixtures_dir().join("energy-ring.viz");
    let pkg = match load_and_validate_package(&path) {
        LoadOutcome::Valid(pkg) => pkg,
        LoadOutcome::Invalid(report) => panic!("fixture invalid: {:?}", report.errors),
    };
    let file = std::fs::File::open(path).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut expected = Vec::new();
    std::io::Read::read_to_end(&mut zip.by_name("scene.glb").unwrap(), &mut expected).unwrap();
    assert_eq!(pkg.scene_glb, expected);
    assert_eq!(pkg.scene_glb_bytes, expected.len());
}

#[test]
fn all_negative_fixtures_return_canonical_error_codes() {
    let inv = fixtures_dir().join("invalid");
    let cases = [
        ("hash-mismatch.viz", "VIZ_ASSET_HASH_MISMATCH"),
        ("unsupported-capability.viz", "VIZ_CAPABILITY_UNSUPPORTED"),
        ("missing-target.viz", "VIZ_TARGET_MISSING"),
        ("zip-slip.viz", "VIZ_ZIP_PATH_INVALID"),
        ("invalid-glb.viz", "VIZ_GLB_INVALID"),
    ];
    for (file, expected_code) in cases {
        let p = inv.join(file);
        match load_and_validate_package(&p) {
            LoadOutcome::Valid(_) => panic!("{file} unexpectedly validated"),
            LoadOutcome::Invalid(report) => {
                let codes: HashSet<&str> = report.errors.iter().map(|e| e.code.as_str()).collect();
                assert!(
                    codes.contains(expected_code),
                    "{file}: expected {expected_code}, got {codes:?}"
                );
            }
        }
    }
}

#[test]
fn failed_hot_swap_preserves_active_scene() {
    let dir = fixtures_dir();
    let mut session = RuntimeSession::new();
    session.load_package(&dir.join("energy-ring.viz")).unwrap();
    session.play();
    assert_eq!(session.active_package.as_ref().unwrap().manifest.id, "energy-ring");

    let res = session.load_package(&dir.join("invalid").join("hash-mismatch.viz"));
    assert!(res.is_err());
    assert_eq!(session.active_package.as_ref().unwrap().manifest.id, "energy-ring");
    assert_eq!(session.state, viz_runtime::EngineState::Playing);
}

#[test]
fn contract_copies_are_byte_identical() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..");
    for fname in ["manifest.schema.json", "capabilities.json", "specification.md"] {
        let canon = std::fs::read(root.join("contracts").join("v1").join(fname)).unwrap();
        let studio = std::fs::read(root.join("visualizer-studio").join("contracts").join("v1").join(fname)).unwrap();
        let engine = std::fs::read(root.join("visualizer-engine").join("contracts").join("v1").join(fname)).unwrap();
        assert_eq!(canon, studio, "Studio contract mismatch for {fname}");
        assert_eq!(canon, engine, "Engine contract mismatch for {fname}");
    }
}

#[test]
fn offscreen_render_produces_non_blank_rgba_pixels() {
    let dir = fixtures_dir();
    let mut session = RuntimeSession::new();
    session.load_package(&dir.join("energy-ring.viz")).unwrap();
    session.play();
    let mut backend = HeadlessBackend::default();
    let cfg = viz_render::RenderConfig { width: 160, height: 90 };
    backend.resize(cfg);
    backend.load_scene(session.active_package.as_ref().unwrap()).unwrap();
    let mut feat = FeatureFrame::default();
    feat.bands[1] = 0.85;
    feat.bands[5] = 0.7;
    feat.kick = 1.0;
    let state = session.tick(&feat, 1.0 / 30.0).unwrap();
    backend.apply_frame(&state);
    let mut rgba = vec![0u8; 160 * 90 * 4];
    backend.render_rgba(&mut rgba).unwrap();
    let max_blue = rgba.iter().skip(2).step_by(4).copied().max().unwrap_or(0);
    assert!(max_blue > 120, "expected bright cyan/blue rendered ring, max_blue={max_blue}");
}

#[test]
fn wav_roundtrip_and_feature_extraction() {
    let tmp = std::env::temp_dir().join("viz_test_tone.wav");
    let sr = 48_000u32;
    let samples: Vec<f32> = (0..(sr as usize))
        .map(|i| 0.5 * (std::f32::consts::TAU * 100.0 * i as f32 / sr as f32).sin())
        .collect();
    viz_audio::write_wav_mono_i16(&tmp, sr, &samples).unwrap();
    let decoded = viz_audio::decode_wav_file(&tmp).unwrap();
    let _ = std::fs::remove_file(&tmp);
    assert!((decoded.duration_seconds() - 1.0).abs() < 0.01);
    let feats = decoded.extract_features();
    assert!(!feats.is_empty());
    let max_bass = feats.iter().map(|f| f.bands[1]).fold(0.0_f32, f32::max);
    assert!(max_bass > 0.7, "expected strong bass energy, got {max_bass}");
}
