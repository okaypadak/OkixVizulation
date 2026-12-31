# OkixVizulation

**Tek motor, tek sözleşme, sınırsız 3B tasarım.**  
**One engine, one contract, limitless 3D design.**

[English](#english) · [Türkçe](#türkçe)

---

<a name="english"></a>

## English

**OkixVizulation** is a standalone, contract-driven **3D audio visualizer** platform built around **VPF v1.0** (`.viz`) packages.

- **No engine recompilation for new designs:** Scenes are authored in Blender with **OkixVizulation Studio**, validated and packaged into self-contained `.viz` archives, and played back or rendered to video by **OkixVizulation Engine** (Rust).
- **Real-time & offline audio analysis:** Decodes WAV, MP3, FLAC, OGG, AAC, and M4A files (plus live CPAL audio input/loopback capture), running 48 kHz mono FFT 2048 analysis (Hann window, hop 512) with 6 frequency bands, RMS, and adaptive kick/onset detection.
- **Deterministic 3D rendering:** Supports GLB 2.0 geometry, node hierarchies, cameras, `KHR_lights_punctual` lighting, keyframe animations, embedded PNG/JPEG textures (base color, emissive, normal, metallic/roughness, occlusion), `particle.ring@1` particles, HDR bloom, and ACES/Neutral tone mapping.
- **Video export:** Muxes offline frames and audio into BT.709 `yuv420p` H.264/AAC `.mp4` videos through FFmpeg using atomic temporary output files. `auto` selects `libx264`; optional `h264_nvenc` is available via `--encoder nvenc`.
- **Safe package validation:** Enforces strict contract, SHA-256, ZIP traversal/symlink/encryption, external GLB URI, and `accessor`/`bufferView` bounds checks on both Studio and Engine sides. Invalid loads preserve the active scene (atomic hot-swap).

### Repository Structure

| Path | Description |
| --- | --- |
| `contracts/v1/` | Canonical VPF v1.0 JSON schema, capability registry, specification, and fixtures. |
| `visualizer-studio/` | Blender add-on, scene template, packager, validator, and headless export CLI. |
| `visualizer-engine/` | Standalone Rust workspace (`viz-contract`, `viz-package`, `viz-audio`, `viz-runtime`, `viz-render`, `viz-capture`, `viz-app`). |
| `docs/` | Architecture guide, ADR, and design guide. |
| `archive-previews/` | Reference screenshots of archived legacy visualizers. |

### Quick Start

#### Windows

- Build the portable package: run `Derle.bat` (or `visualizer-engine\Package-Windows.ps1`).
- Launch the player: run `Calistir.bat`.

#### Engine CLI

```bash
# Run workspace tests
cargo test --manifest-path visualizer-engine/Cargo.toml --workspace

# Inspect capabilities and validate a package
cargo run --manifest-path visualizer-engine/Cargo.toml -p viz-app -- capabilities --json
cargo run --manifest-path visualizer-engine/Cargo.toml -p viz-app -- validate contracts/v1/fixtures/energy-ring.viz --json

# Play interactively
cargo run --manifest-path visualizer-engine/Cargo.toml -p viz-app -- play contracts/v1/fixtures/energy-ring.viz --audio song.wav

# Render to MP4
cargo run --manifest-path visualizer-engine/Cargo.toml -p viz-app -- render contracts/v1/fixtures/energy-ring.viz --audio song.wav --fps 30 --width 1280 --height 720 --output out.mp4 --overwrite
```

#### Player Shortcuts (Windows)

| Key | Action |
| --- | --- |
| `F2` | Open a `.viz` scene |
| `F3` | Open an audio file |
| `F4` | Capture default WASAPI loopback output |
| `F5` | Capture default microphone |
| `F6` | Export MP4 from the selected audio file |
| `F7` | Cancel active export |
| `F8` | Cycle preview resolution (adaptive / 360p / 720p / 1080p) |

#### Studio (Python / Blender)

```bash
# Run unit tests
python -m unittest discover -s visualizer-studio/tests -v

# Validate a .viz package
python -m compiler.validation ../contracts/v1/fixtures/energy-ring.viz --json

# Headless Blender export (run from visualizer-studio/)
blender -b --factory-startup scene.blend --python cli/export_scene.py -- --output dist/scene.viz --strict
```

### Exit Codes

| Code | Meaning |
| --- | --- |
| `0` | Success |
| `2` | Invalid CLI arguments |
| `3` | Invalid contract or package |
| `4` | Unsupported capability |
| `5` | Device or render failure |
| `6` | Encoder failure |

---

<a name="türkçe"></a>

## Türkçe

**OkixVizulation**, **VPF v1.0** (`.viz`) paketleri üzerine kurulu, bağımsız ve sözleşme tabanlı bir **3B ses görselleştirici** platformudur.

- **Yeni tasarımlar için motoru yeniden derlemeye gerek yok:** Sahneler Blender üzerinde **OkixVizulation Studio** ile hazırlanır, doğrulanıp kendi kendine yeten `.viz` paketlerine dönüştürülür ve **OkixVizulation Engine** (Rust) ile canlı oynatılır ya da videoya dönüştürülür.
- **Gerçek zamanlı ve çevrimdışı ses analizi:** WAV, MP3, FLAC, OGG, AAC ve M4A dosyalarını (ayrıca CPAL ile canlı mikrofon ve sistem sesi yakalamayı) çözer; 48 kHz mono FFT 2048 (Hann pencere, hop 512), 6 frekans bandı, RMS ve adaptif kick/onset algılama çalıştırır.
- **Deterministik 3B görüntüleme:** GLB 2.0 geometri, hiyerarşi, kameralar, `KHR_lights_punctual` ışıkları, anahtar kare animasyonları, gömülü PNG/JPEG dokular (temel renk, emisyon, normal, metalik/pürüzlülük, occlusion), `particle.ring@1` parçacıkları, HDR bloom ve ACES/Neutral ton eşlemeyi destekler.
- **Video dışa aktarma:** Kareleri ve sesi FFmpeg ile benzersiz geçici dosya ve atomik yeniden adlandırma kullanarak BT.709 `yuv420p` H.264/AAC `.mp4` olarak birleştirir. `auto` modu `libx264` seçer; isteğe bağlı `h264_nvenc` `--encoder nvenc` ile açılır.
- **Güvenli paket doğrulama:** Sözleşme, SHA-256, ZIP yol atlama/sembolik bağ/şifreleme, harici GLB URI ve `accessor`/`bufferView` sınır kontrolleri hem Studio hem Engine tarafında uygulanır. Hatalı yükleme girişiminde aktif sahne bozulmadan çalışmaya devam eder (atomik sıcak geçiş).

### Depo Yapısı

| Dizin | Açıklama |
| --- | --- |
| `contracts/v1/` | Kanonik VPF v1.0 JSON şeması, yetenek kayıt defteri, teknik şartname ve doğrulama paketleri. |
| `visualizer-studio/` | Blender eklentisi, sahne şablonu, paketleyici, doğrulayıcı ve başsız dışa aktarma CLI'ı. |
| `visualizer-engine/` | Bağımsız Rust çalışma alanı (`viz-contract`, `viz-package`, `viz-audio`, `viz-runtime`, `viz-render`, `viz-capture`, `viz-app`). |
| `docs/` | Mimari kılavuz, karar kayıtları (ADR) ve tasarım rehberi. |
| `archive-previews/` | Arşivlenen eski görselleştiricilerin referans ekran görüntüleri. |

### Hızlı Başlangıç

#### Windows

- Taşınabilir paketi derlemek için: `Derle.bat` (veya `visualizer-engine\Package-Windows.ps1`).
- Oynatıcıyı başlatmak için: `Calistir.bat`.

#### Engine CLI

```bash
# Çalışma alanı testlerini çalıştır
cargo test --manifest-path visualizer-engine/Cargo.toml --workspace

# Yetenekleri listele ve paket doğrula
cargo run --manifest-path visualizer-engine/Cargo.toml -p viz-app -- capabilities --json
cargo run --manifest-path visualizer-engine/Cargo.toml -p viz-app -- validate contracts/v1/fixtures/energy-ring.viz --json

# Canlı oynat
cargo run --manifest-path visualizer-engine/Cargo.toml -p viz-app -- play contracts/v1/fixtures/energy-ring.viz --audio song.wav

# MP4 olarak dışa aktar
cargo run --manifest-path visualizer-engine/Cargo.toml -p viz-app -- render contracts/v1/fixtures/energy-ring.viz --audio song.wav --fps 30 --width 1280 --height 720 --output out.mp4 --overwrite
```

#### Oynatıcı Kısayolları (Windows)

| Tuş | İşlev |
| --- | --- |
| `F2` | `.viz` sahnesi aç |
| `F3` | Ses dosyası aç |
| `F4` | Varsayılan WASAPI sistem sesini yakala |
| `F5` | Varsayılan mikrofonu yakala |
| `F6` | Seçili ses dosyasından MP4 dışa aktar |
| `F7` | Devam eden dışa aktarmayı iptal et |
| `F8` | Önizleme çözünürlüğünü değiştir (adaptif / 360p / 720p / 1080p) |

#### Studio (Python / Blender)

```bash
# Birim testlerini çalıştır
python -m unittest discover -s visualizer-studio/tests -v

# .viz paketi doğrula (visualizer-studio/ içinden)
python -m compiler.validation ../contracts/v1/fixtures/energy-ring.viz --json

# Başsız Blender dışa aktarma (visualizer-studio/ içinden)
blender -b --factory-startup scene.blend --python cli/export_scene.py -- --output dist/scene.viz --strict
```

### Çıkış Kodları

| Kod | Anlamı |
| --- | --- |
| `0` | Başarılı |
| `2` | Geçersiz CLI argümanı |
| `3` | Geçersiz sözleşme veya paket |
| `4` | Desteklenmeyen yetenek |
| `5` | Cihaz veya render hatası |
| `6` | Kodlayıcı (encoder) hatası |
