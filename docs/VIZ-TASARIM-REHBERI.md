# `.viz` Tek Motor Mimarisi ve Tasarım Rehberi (VPF v1.0)

Bu belge, Blender’da üretilecek **tüm yeni 3B visualizer tasarımlarının** tek motor üzerinde sıfır sahneye özel kodla çalışması için uyulması gereken kesin standartları tanımlar.

---

## 1. Tek Motor Mimarisi

Canlı masaüstü uygulaması ve bağımsız CLI aracı aynı ortak çekirdek katmanları kullanır:

```text
Blender (Studio / MCP / Exporter)
        │
        ▼  (.viz — ZIP tabanlı tek sözleşme paketi)
  viz-contract   → şema, capability registry, sınırlar ve hata kodları
  viz-package    → güvenli ZIP okuyucu, SHA-256 doğrulama, GLB payload
  viz-audio      → 48 kHz FFT, bant enerjileri, kick / onset / RMS analizi
  viz-runtime    → BindingEvaluator (attack/release, eğriler, clamp)
        │
        ├── Canlı Masaüstü Uygulaması (RTX 4060 Ti GPU 3B GLB + shader + canlı ses)
        └── Bağımsız CLI Aracı (validate, inspect, benchmark, headless sesli render)
```

**Temel kural:** Yeni bir sahne eklemek için Rust tarafında sahneye özel tek satır kod yazılmaz. Motor yalnızca sözleşmede tanımlı UUID’leri, materyal özelliklerini, GLB animasyonlarını, ses bağlantılarını ve efekt presetlerini okur.

---

## 2. Bir `.viz` Paketinin Yapısı

`.viz`, şifresiz ve UTF-8 göreli yollar kullanan bir ZIP konteyneridir. Dışarıdan ağ bağlantısı, dosya sistemi yolu veya çalıştırılabilir kod içeremez.

```text
tasarim-adi.viz
  manifest.json      # Zorunlu: kimlik, kamera, zaman çizelgesi, capability, bindings, effects
  scene.glb          # Zorunlu: self-contained glTF 2.0 (geometri, materyal, animasyon, UUID extras)
```

### Zorunlu `manifest.json` alanları

| Alan | Açıklama |
|---|---|
| `formatVersion` | `"1.0.0"` |
| `id` | Küçük harfli benzersiz slug (`^[a-z][a-z0-9_-]{1,63}$`) |
| `revision` | Tasarım sürümü (SemVer, ör. `"1.0.0"`) |
| `title` | Uygulama tema listesinde görünen başlık |
| `scene` | `{ "path": "scene.glb", "sceneIndex": 0 }` |
| `assets` | `manifest.json` dışındaki her dosyanın boyutu (`bytes`) ve SHA-256 özeti |
| `requiredCapabilities` | Yalnızca desteklenen registry yetenekleri (`gltf.core@1` zorunlu) |
| `render` | `camera` UUID, `backgroundLinear`, `exposureEv`, `toneMapping`, `bloom`, `preferredAspect` |
| `timeline` | `durationSeconds`, `loop`, `clips` |
| `controls` | `sensitivity` (`[0,4]`), `seed` |
| `bindings` | Ses sinyali → düğüm/efekt özelliği eşlemeleri |
| `effects` | Desteklenen çalışma zamanı efektleri (`particle.ring@1`) |

---

## 3. Desteklenen Yetenekler (VPF v1.0)

| Capability | Durum | Kullanım |
|---|---|---|
| `gltf.core@1` | Destekleniyor | Mesh, hiyerarşi, PBR, kamera, transform animasyonu |
| `gltf.lights@1` | Destekleniyor | `KHR_lights_punctual` (`SUN`, `POINT`, `SPOT`) |
| `binding.scalar@1` | Destekleniyor | Skaler ses → düğüm transform bağlantıları |
| `material.emission@1` | Destekleniyor | Düğüm bazlı emisyon çarpanı ve HDR parlama |
| `post.bloom@1` | Destekleniyor | Kontrollü bloom yoğunluğu |
| `particle.ring@1` | Destekleniyor | Anchor merkezli radyal parçacık halkası |

---

## 4. Blender Sahne Kuralları

### 4.1 Koleksiyon düzeni
- `VIZ_GEOMETRY` — Dışa aktarılacak tüm 3B meshler ve parent Empty’ler
- `VIZ_CAMERAS` — Ana perspektif kamera
- `VIZ_LIGHTS` — Yalnızca `SUN`, `POINT` veya `SPOT` ışıklar
- `VIZ_EFFECT_ANCHORS` — Efekt bağlantı Empty’leri (ör. `HaloAnchor`)
- `VIZ_HELPERS` — Yalnızca Blender önizlemesinde kullanılan yardımcılar (dışa aktarılmaz)

### 4.2 Geometri ve eksenler
- Birim ölçeği `1.0` (metre). Blender Z-up koordinatları glTF exporter tarafından otomatik Y-up’a çevrilir.
- **Eğriler (Curve)** dışa aktarmadan önce mutlaka **Mesh**’e çevrilmelidir.
- Dinamik **Geometry Nodes** kullanılıyorsa dışa aktarmadan önce realize edilmeli veya çalışma zamanı efekt presetiyle değiştirilmelidir.
- Kalıcı UUID (`viz_id`) tüm export edilen nesnelere atanmalıdır; duplicate edilen nesnelere yeni UUID verilir.

### 4.3 Materyaller ve emisyon
- Yalnızca glTF PBR `Principled BSDF` zinciri desteklenir (`Base Color`, `Metallic`, `Roughness`, `Emission Color`, `Emission Strength`).
- Prosedürel node ağları (`Noise`, `Voronoi`, `ColorRamp` vb.) glTF’e otomatik aktarılmaz; **sabit emisyon/renk değerleri** veya **bake edilmiş dokular** kullanılmalıdır.
- **Otomatik reaktif enerji yüzeyi:** Bir düğüme `material.emissionMultiplier` bağlantısı verilirse ve materyali metalik değilse (`metallic < 0.25`), GPU görüntüleyici o yüzeye kendi `emissiveFactor` rengini koruyarak animasyonlu Fresnel ve enerji damar efekti uygular. Bu davranış düğüm adına bağlı değildir; her tasarımda otomatik çalışır.
- Compositor glow’a güvenilmemelidir; sahnenin parlaklık hiyerarşisi `emissiveFactor`, `emissiveStrength` ve `render.bloom` ile kurulmalıdır.

### 4.4 Işıklar
- `AREA` ışıklar `KHR_lights_punctual` standardında yoktur; strict export öncesi `POINT`, `SPOT` veya `SUN` ışık türüne dönüştürülmelidir.

### 4.5 Animasyon
- Kesintisiz döngü için ilk ve son kare eşdeğer olmalıdır (ör. `0° → 360°`, `LINEAR` interpolasyon).
- 16 saniye × 24 FPS için kare aralığı `1..385` kullanılır.
- Aynı düğüm/özellik üzerinde çakışan birden fazla animation clip bulunmamalıdır.

### 4.6 Kaynak bütçeleri (VPF v1.0 sınırları)
- En fazla **4.096** düğüm
- En fazla **2.000.000** üçgen (canlı 60+ FPS için hedef: **50.000 – 250.000** üçgen)
- En fazla **128** doku (tek doku maks. **4096×4096**)
- Toplam parçacık kapasitesi maks. **200.000**
- En fazla **512** binding, **64** efekt, **32** clip
- `.viz` paket boyutu maks. **512 MiB**

---

## 5. Ses Sinyalleri ve Binding Sözleşmesi

Tüm giriş sinyalleri `[0, 1]` aralığındadır:

- `audio.sub` (20–60 Hz)
- `audio.bass` (60–250 Hz)
- `audio.lowMid` (250–500 Hz)
- `audio.mid` (500–2000 Hz)
- `audio.highMid` (2000–6000 Hz)
- `audio.high` (6000–16000 Hz)
- `audio.rms` (geniş bant RMS)
- `audio.kick` (düşük frekans transient)
- `audio.onset` (geniş bant spectral flux transient)

### Desteklenen hedef özellikler

| Hedef | Property | Mode | Aralık |
|---|---|---|---|
| `node` | `scale.uniform` | `multiply` | `[0.01, 20.0]` |
| `node` | `rotation.x` / `y` / `z` | `add` | `[-2π, 2π]` rad |
| `node` | `translation.x` / `y` / `z` | `add` | `[-100, 100]` m |
| `node` | `material.emissionMultiplier` | `set` | `[0.0, 32.0]` |
| `node` | `light.intensityMultiplier` | `set` | `[0.0, 16.0]` |
| `effect` | `spawnRate` | `set` | `[0.0, 100000.0]` |

Desteklenen eğriler (`curve`): `linear`, `ease_in`, `ease_out`, `smoothstep`.

---

## 6. Yeni Tasarım Üretim Kontrol Listesi

1. Blender’da sahneyi yukarıdaki koleksiyon ve eksen kurallarıyla modelle.
2. `AREA` ışıkları `POINT`/`SPOT`/`SUN` yap; eğrileri mesh’e çevir; prosedürel materyalleri doğrudan PBR değerlerine veya bake dokuya indirge.
3. Her export edilecek nesneye kalıcı `viz_id` UUID ata; `VIZ_HELPERS` koleksiyonunu export dışı bırak.
4. Ses bağlantılarını (`bindings`) ve gerekirse `particle.ring@1` efektini tanımla.
5. Studio strict exporter ile `.viz` çıktısı al (`0 hata, 0 uyarı`), ardından CLI doğrulayıcıdan geçir ve paketi `dist/` klasörüne bırak. Masaüstü uygulaması açılışta paketi otomatik keşfeder ve tema listesinde gösterir.

---

## 7. Yapılmaması Gerekenler

- Rust kodunda düğüm adına veya tasarıma özel `if` koşulları eklemek.
- GLB içine dış URI, yerel disk yolu veya internet URL’si koymak.
- Strict export’ta desteklenmeyen `AREA` ışık veya realize edilmemiş Geometry Nodes bırakmak.
- Sadece Blender compositor’a bağlı parlama efekti kurmak.
- Aynı düğümün aynı özelliğine çakışan iki `binding` veya iki `animation clip` tanımlamak.
