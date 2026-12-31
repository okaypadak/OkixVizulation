# OkixVizulation Mimari ve Ürün Şartnamesi (Tek Motor — VPF v1.0)

Bu belge, projedeki **tek gerçek mimari kılavuzdur**. Tüm yeni geliştirmeler, eklentiler ve görselleştirici tasarımları bu belgeye uygun olarak yapılır.

## 1. Temel İlke

- **Tek motor, tek sözleşme, sınırsız tasarım.**
- Yeni bir görselleştirici tasarımı eklemek için Rust kodunda sahneye özel değişiklik veya yeniden derleme **yapılmaz**.
- Tasarımlar **Visualizer Studio** (Blender 5.3.1 + Python) ile üretilir, **`.viz` (VPF v1.0)** formatında paketlenir ve **Visualizer Engine** (Rust) tarafından oynatılır veya videoya dönüştürülür.

## 2. Depo Yapısı

| Dizin | Sorumluluk |
|---|---|
| `contracts/v1/` | Kanonik VPF v1.0 JSON şeması, yetenek kayıt defteri, teknik şartname ve doğrulama paketleri. |
| `visualizer-studio/` | Blender 5.3.1 eklentisi, sahne şablonu, paketleyici, doğrulayıcı ve başsız dışa aktarma CLI'ı. |
| `visualizer-engine/` | **Tek** bağımsız Rust çalışma alanı (`viz-contract`, `viz-package`, `viz-audio`, `viz-runtime`, `viz-render`, `viz-capture`, `viz-app`). |
| `docs/` | Mimari kılavuz ve karar kayıtları (`ADR-001-renderer-decision.md`). |
| `archive-previews/` | Kaldırılan eski 31 görselleştiricinin referans ekran görüntüleri (salt arşiv). |

## 3. Studio ve Engine Sorumluluk Ayrımı

- **Studio (Üretim):** Modelleme, materyal, ışık, kamera, animasyon, ses tepki bağlayıcıları (`bindings`), efekt ankrajları (`effects`), GLB dışa aktarma, SHA-256 hesaplama ve paket doğrulama.
- **Engine (Çalışma Zamanı):** Güvenli paket açma, yeniden doğrulama, GLB sahne yükleme, ses çözümleme/yakalama, FFT/onset/kick DSP analizi, bağlayıcı değerlendirme, zaman çizelgesi/animasyon oynatma, görüntüleme (canlı pencere ve çevrimdışı kare üretimi) ve FFmpeg ile MP4 birleştirme.
- Studio ve Engine birbirinin kaynak koduna veya yerel dosya yollarına bağımlı değildir; yalnızca sürümlü `contracts/v1/` sözleşmesini paylaşırlar.

## 4. Veri Sözleşmesi (VPF v1.0)

- `.viz`, şifresiz, göreli POSIX yollu, UTF-8, deterministik bir ZIP konteyneridir.
- Zorunlu dosyalar: `manifest.json` ve kendi kendine yeten (harici URI içermeyen) `scene.glb`.
- Nesne referansları isim yerine kalıcı UUID (`viz_id` -> glTF `node.extras.viz_id`) üzerinden yapılır.
- Güvenlik limitleri (boyut, girdi sayısı, yol atlama/sembolik bağ reddi, SHA-256 kontrolü, `accessor`/`bufferView` sınır kontrolü, izinli `extensionsRequired`) hem Studio hem Engine tarafından zorunlu uygulanır.
- Hatalı veya desteklenmeyen paket yükleme girişiminde aktif sahne bozulmadan çalışmaya devam eder (atomik sıcak geçiş).

## 5. Ses ve Görüntüleme Akışı

- **Ses:** WAV (saf Rust), MP3/FLAC/OGG/AAC/M4A (Symphonia) çözümleme, 48 kHz mono analiz, FFT 2048, Hann pencere, hop 512, 6 bant + RMS + adaptif kick/onset algılama. Canlı oynatma ve giriş yakalama CPAL ile yapılır.
- **Görüntüleme:** Tüm görselleştirici efektleri `viz-render` adaptör sınırı arkasında çalışır. Mevcut sürümde gömülü PNG/JPEG temel renk ve emisyon dokulu 3B GLB sahneleri, anahtar kare animasyonları, `KHR_lights_punctual` ışıkları, `particle.ring@1` parçacıkları, HDR bloom ve ACES/Neutral ton eşleme deterministik olarak çizilir.
- **Video:** Shell kullanmadan güvenli FFmpeg alt süreciyle benzersiz geçici dosya üzerinden atomik `.mp4` çıktısı üretilir (BT.709 `yuv420p`, H.264/AAC). `auto` modu tutarlı biçimde `libx264` seçer ve raporlar; `h264_nvenc` isteğe bağlı olarak `--encoder nvenc` ile açılır.

## 6. Gelecek Genişleme (Linux / RTX 4060 Ti)

- Hedef Fedora Linux + NVIDIA RTX 4060 Ti ortamında GPU hesaplama (Bevy + `bevy_hanabi` vb.) arka ucu, mevcut `viz-render` sınırı korunarak eklenecek ve 1080p60 performans ölçümü gerçek donanımda raporlanacaktır.
- Linux PipeWire/PulseAudio monitör yakalama testi hedef Linux ortamında doğrulanacaktır.
