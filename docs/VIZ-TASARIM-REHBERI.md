# `.viz` Tek Motor Tasarım ve Animasyon Rehberi (VPF v1.0)

Bu belge, Blender’da üretilecek **tüm yeni 3B visualizer tasarımlarının ve animasyonlarının** tek motor üzerinde sıfır sahneye özel kodla, deterministik ve performanslı biçimde çalışması için uyulması gereken tek ve kesin standartları tanımlar.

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
        ├── Canlı Masaüstü Uygulaması (CPU üzerinde 3B GLB, canlı ses ve uyarlanabilir önizleme çözünürlüğü)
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
- Prosedürel node ağları (`Noise`, `Voronoi`, `ColorRamp` vb.) glTF’e otomatik aktarılmaz; **sabit emisyon/renk değerleri** veya **gömülü PNG/JPEG bake dokular** kullanılmalıdır.
- Ses tepkili emisyon, materyalin temel emisyonunu ölçekler. Enerji damarı, ızgara veya tarama çizgisi gibi desenleri gömülü emisyon dokusuna bake et.
- Compositor glow’a güvenilmemelidir; sahnenin parlaklık hiyerarşisi `emissiveFactor`, `emissiveStrength` ve `render.bloom` ile kurulmalıdır.

### 4.4 Işıklar
- `AREA` ışıklar `KHR_lights_punctual` standardında yoktur; strict export öncesi `POINT`, `SPOT` veya `SUN` ışık türüne dönüştürülmelidir.

### 4.5 Kaynak bütçeleri ve pratik canlı hedefler

| Kaynak | VPF v1.0 Sert Sınır (Aşılırsa Reddedilir) | Mevcut CPU Rasterizer İçin Pratik Canlı Hedef |
|---|---|---|
| Düğüm sayısı | `4.096` | Mümkün olduğunca az (tipik 10–300 düğüm) |
| Üçgen sayısı | `2.000.000` | Yalın geometri (yüksek üst üste binmeden kaçının) |
| Doku sayısı / boyutu | `128` doku, maks. `4096×4096` px (`512 MiB` çözülmüş) | `512–1024` px (detaylı odak dokularında `2048` px) |
| Toplam parçacık kapasitesi | `200.000` | Canlı önizlemede düşük–orta kapasite (`500–5.000`) |
| Binding / Efekt / Clip | `512` binding, `64` efekt, `32` clip | Yalnızca sahnenin gerçekten kullandığı kadar |
| Paket boyutu (`.viz`) | `512 MiB` (açılmış `1 GiB`, `128` girdi) | Hafif ve hızlı açılan paketler |

> **Önemli not:** Mevcut v1.0 motorunda 3B çizim ve parçacık simülasyonu CPU üzerinde çalışır (canlı pencerede GPU dokusu olarak sunulur). Çok yüksek poligon, ekranı kaplayan yoğun üst üste binen (`overdraw`) yüzeyler veya on binlerce parçacık canlı önizleme kare hızını düşürebilir; çevrimdışı video çıktısında ise deterministik olarak aynı görsel kalite korunur.

---

## 5. Ses Sinyalleri, Binding Sözleşmesi ve Efekt Parametreleri

### 5.1 Desteklenen ses sinyalleri
Tüm giriş sinyalleri `[0, 1]` aralığındadır (48 kHz mono analiz, FFT 2048, Hann pencere, hop 512):

| Sinyal | Aralık / Açıklama |
|---|---|
| `audio.sub` | 20–60 Hz (alt bas) |
| `audio.bass` | 60–250 Hz (bas) |
| `audio.lowMid` | 250–500 Hz (alt orta) |
| `audio.mid` | 500–2000 Hz (orta) |
| `audio.highMid` | 2000–6000 Hz (üst orta) |
| `audio.high` | 6000–16000 Hz (tiz) |
| `audio.rms` | Geniş bant RMS enerjisi (`-60 dB .. 0 dB` normalize) |
| `audio.kick` | Düşük frekans (20–150 Hz) adaptif spektral flux transient |
| `audio.onset` | Geniş bant adaptif spektral flux transient |

> Not: `audio.beat` (`audio.beat@1`) P2 için planlıdır; v1.0 içinde her zaman `0.0` döner.

### 5.2 Binding değerlendirme sırası
1. `s = clamp(feature * sensitivity, 0, 1)`
2. `u = clamp((s - inputMin) / (inputMax - inputMin), 0, 1)`
3. `c = curve(u)` — desteklenen eğriler: `linear`, `ease_in`, `ease_out`, `smoothstep`
4. `goal = outputMin + c * (outputMax - outputMin)`
5. Üstel yumuşatma: `alpha = (tau <= 0) ? 1 : 1 - exp(-dt / tau)`; `value += alpha * (goal - value)` (`goal > value` iken `attack`, `goal < value` iken `release` süresi kullanılır)
6. Uygulama modu: `set` (`value`), `add` (`base + value`), `multiply` (`base * value`), ardından özellik sınırlarına kırpma (`clamp`).

### 5.3 Desteklenen hedef özellikler (`properties`)

| Hedef | Property | Mode | İzinli Aralık | Gerekli Yetenek |
|---|---|---|---|---|
| `node` | `scale.uniform` | `multiply` | `[0.01, 20.0]` | `binding.scalar@1` |
| `node` | `rotation.x` | `add` | `[-2π, 2π]` rad | `binding.scalar@1` |
| `node` | `rotation.y` | `add` | `[-2π, 2π]` rad | `binding.scalar@1` |
| `node` | `rotation.z` | `add` | `[-2π, 2π]` rad | `binding.scalar@1` |
| `node` | `translation.x` | `add` | `[-100.0, 100.0]` m | `binding.scalar@1` |
| `node` | `translation.y` | `add` | `[-100.0, 100.0]` m | `binding.scalar@1` |
| `node` | `translation.z` | `add` | `[-100.0, 100.0]` m | `binding.scalar@1` |
| `node` | `material.emissionMultiplier` | `set` | `[0.0, 32.0]` | `material.emission@1` |
| `node` | `light.intensityMultiplier` | `set` | `[0.0, 16.0]` | `gltf.lights@1` |
| `effect` | `spawnRate` | `set` | `[0.0, 100000.0]` | `particle.ring@1` |

### 5.4 `particle.ring@1` zorunlu parametreleri
v1.0 içinde desteklenen tek çalışma zamanı parçacık efektidir. Parçacıklar bağlı olduğu ankraj Empty düğümünün dünya konumunda **XZ düzleminde** (`+Y` yukarı) radyal olarak doğar ve dışa doğru hareket eder:

- `radius`: `(0.0, 100.0]`
- `capacity`: `[1, 200000]` (tüm efektlerin toplamı da en fazla `200000`)
- `spawnRate`: `[0.0, 100000.0]` (ses bağlayıcısı ile dinamik sürülebilir)
- `lifetimeSeconds`: `(0.0, 60.0]`
- `speed`: `[0.0, 100.0]`
- `size`: `(0.0, 10.0]`
- `colorLinear`: `[r, g, b]`, her bileşen `[0.0, 16.0]`

---

## 6. Animasyon Katmanları ve Tür Bazlı Kurallar

### 6.1 Motorun değerlendirme sırası
VPF v1.0 motoru her karede animasyonları aşağıdaki **kesin sırayla** uygular:

```text
1. Temel Düğüm Pozu (GLB node translation / rotation / scale)
        │
        ▼
2. Katman 1 — GLB Anahtar Kare Animasyonları (timeline.clips)
        │   (yalnızca translation, rotation [SLERP], scale; LINEAR veya STEP)
        ▼
3. Katman 2 — Ses Tepkili Bağlayıcılar (bindings)
        │   (keyframe pozunun üzerine uygulanır; add / multiply / set)
        ▼
4. Hiyerarşi Yayılımı (parent → child dünya matrisleri)
        │
        ▼
5. Katman 3 — Çalışma Zamanı Efektleri (particle.ring@1)
            (ankraj Empty düğümünün dünya konumuna göre XZ düzleminde simüle edilir)
```

### 6.2 Döngüsel dönme, yörünge ve hareket (Keyframe Clips)
- **Desteklenen kanallar:** Yalnızca `translation`, `rotation` (kuaterniyon SLERP) ve `scale`.
- **Desteklenen interpolasyon:** Yalnızca `LINEAR` ve `STEP`. Blender'da Bezier/Cubic eğrilerle çalışıldıysa dışa aktarmadan önce anahtar kareleri **bake edip `LINEAR` interpolasyona** çevirin.
- **Zaman penceresi:** Her klip `startSeconds` ve `endSeconds` aralığında aktiftir. Yerel zaman `(t_scene - startSeconds) * speed` şeklinde hesaplanır; `repeat` açıksa klip süresi boyunca başa sarar.
- Kesintisiz döngü için başlangıç ve bitiş karesi eşdeğer olmalıdır (ör. `0° → 360°`, aynı konum/ölçek). 16 saniye × 24 FPS için kare aralığı `1..385` kullanılır.
- Bileşik yörünge hareketleri için **parent Empty rig** yapısı kurun: dış Empty yörüngeyi döndürür, alt mesh kendi ekseninde döner.
- Aynı düğüm ve aynı kanal üzerinde aynı zaman penceresinde çakışan birden fazla klip tanımlanmamalıdır.

### 6.3 Kamera animasyonları
- Yalnızca **perspektif kamera** kullanın.
- Kameranın konumunu ve dönüşünü doğrudan anahtar kareleyebilir veya kamerayı bir **parent Empty yörünge rigine** bağlayıp Empty düğümünü döndürebilirsiniz.
- **Kameraya ve kameranın parent zincirine asla ölçek (`scale`) animasyonu veya `scale.uniform` bağlayıcısı vermeyin.** Motorun kamera ters matrisi rijit (ortonomal 3×3 dönüş + öteleme, ölçeksiz) varsayımına göre hesaplanır; ölçek verilmesi görüş açısını ve projeksiyonu bozar.

### 6.4 Ses tepkili nabız / çekirdek (Pulse / Bass Core)
- Merkez çekirdek/halka için `scale.uniform` (`multiply`, `[0.01, 20.0]`) özelliğini `audio.sub`, `audio.bass` veya `audio.kick` sinyaliyle sürün.
- Önerilen zarf ayarları: hızlı atak (`attack`: `0.02–0.06` sn), yumuşak bırakma (`release`: `0.15–0.35` sn).
- Çarpma (`multiply`) modunun öngörülebilir kalması için düğümün Blender'daki temel ölçeğini `[1.0, 1.0, 1.0]` bırakın (boyutu Edit Mode'da ayarlayıp *Apply Scale* yapın).

### 6.5 Frekans bantlı diziler (Ekolayzır / Çubuk / Halkalar)
- Her çubuk veya halka segmentini benzersiz `viz_id` taşıyan **ayrı mesh düğümleri** olarak düzenleyin.
- 6 frekans bandına (`audio.sub`, `audio.bass`, `audio.lowMid`, `audio.mid`, `audio.highMid`, `audio.high`) dağıtın.
- Tek eksenli yükseklik veya ileri-geri hareket için `translation.x/y/z` (`add`), açısal salınım için `rotation.x/y/z` (`add`), genel büyüme için `scale.uniform` (`multiply`) kullanın; görsel vurguyu `material.emissionMultiplier` (`set`) ile güçlendirin.

### 6.6 Emisyon ve ışık animasyonları
- Desenli parlama için prosedürel shader nodları yerine **gömülü PNG/JPEG `emissiveTexture`** bake edin.
- Dinamik parlaklık için mesh üzerinde `material.emissionMultiplier` (`set`), ışık üzerinde `light.intensityMultiplier` (`set`) kullanın.
- Parlama hiyerarşisini Blender compositor glow yerine materyal emisyonu ve `render.bloom` ile kurun.

### 6.7 Parçacık halkası animasyonları (`particle.ring@1`)
- Efekt ankrajı olan Empty nesnesini `VIZ_EFFECT_ANCHORS` koleksiyonuna yerleştirin ve benzersiz `viz_id` atayın.
- Ankraj Empty düğümünü keyframe veya binding ile hareket ettirebilirsiniz; parçacık halkası ankrajın güncel dünya konumunda doğmaya devam eder.
- Vuruş veya tiz patlaması hissi için efektin `spawnRate` özelliğini `audio.kick`, `audio.onset` veya `audio.high` sinyaline bağlayın.
- Dairesel yayılımın XZ düzleminde (`+Y` yukarı) gerçekleştiğini göz önünde bulundurarak kamera açısını ve sahne yerleşimini planlayın.

### 6.8 Karma (Hibrit) animasyonlar
Aynı düğümde farklı özellikler güvenle birleştirilebilir:
- **Örnek güvenli kombinasyon:** Bir halka düğümünde sürekli `rotation` keyframe döngüsü + `audio.bass → scale.uniform` (`multiply`) + `audio.kick → material.emissionMultiplier` (`set`).
- **Çakışma kuralı:** Aynı `(targetId, property)` çiftine iki farklı bağlayıcı tanımlamayın (`VIZ_BINDING_CONFLICT`).
- **Dönüş sırası notu:** Motor `rotation` bağlayıcısını, anahtar kare kuaterniyonunun üzerine Euler XYZ ofset kuaterniyonu çarparak (`local_r * q_off`) uygular; yerel eksenlerin beklenen yönde olduğundan emin olun.

---

## 7. Desteklenmeyen Animasyonlar ve Motora Uygun Alternatifler

| Blender / glTF Özelliği | v1.0 Durumu | Motora Uygun Alternatif |
|---|---|---|
| Morph Targets / Shape Keys (`weights`) | Desteklenmiyor | Şekli rijit alt mesh parçalarına bölün; `translation`, `rotation` veya `scale.uniform` bağlayıcılarıyla sürün. |
| Armature / Bone Skinning | Desteklenmiyor | Kemik hiyerarşisini parent/child Empty + rijit mesh dönüşümleriyle yeniden kurun. |
| `CUBICSPLINE` / Bezier F-Curve | Desteklenmiyor | Dışa aktarmadan önce anahtar kareleri örnekleyip `LINEAR` interpolasyona bake edin. |
| Prosedürel Shader / Animasyonlu UV / Material Node Animasyonu | Desteklenmiyor | Görünümü gömülü PNG/JPEG temel renk ve emisyon dokularına bake edin; yoğunluğu `material.emissionMultiplier` ile sürün. |
| Canlı Geometry Nodes Animasyonu | Desteklenmiyor | Mesh'i realize edip anahtar kare/binding ile sürün veya `particle.ring@1` efektine dönüştürün. |
| Tek eksenli (non-uniform) ölçek binding'i (`scale.x/y/z`) | Desteklenmiyor | Yalnızca `scale.uniform` desteklenir; tek eksen etkisi için ayrı eksene hizalı alt mesh'ler, `translation.x/y/z` veya `rotation.x/y/z` kullanın. |
| `particle.burst@1` | Planlı (P2) — v1.0'da yok | `particle.ring@1` ve yüksek `spawnRate` tepkili `audio.kick`/`audio.onset` bağlayıcısı kullanın. |
| `material.displace@1` | Planlı (P2) — v1.0'da yok | Geometriyi önceden şekillendirip `scale.uniform` ve `material.emissionMultiplier` ile nabız verin. |
| `post.chromatic@1`, `post.motionblur@1` | Planlı (P2) — v1.0'da yok | HDR `render.bloom` ve kontrast/emisyon dengesi kullanın. |
| `audio.beat@1` | Planlı (P2) — v1.0'da `0.0` | `audio.kick` (alt frekans vuruşu) veya `audio.onset` (geniş bant başlangıç) kullanın. |

---

## 8. Üretim ve Dışa Aktarma Öncesi Kontrol Listesi

1. Sahne `VIZ_GEOMETRY`, `VIZ_CAMERAS`, `VIZ_LIGHTS`, `VIZ_EFFECT_ANCHORS` koleksiyonlarına ayrıldı; `VIZ_HELPERS` export dışı bırakıldı.
2. Tüm eğriler (Curve) mesh’e çevrildi; `AREA` ışıklar `POINT`/`SPOT`/`SUN` yapıldı; Shape Key, Armature/Skinning ve canlı Geometry Nodes bırakılmadı.
3. Prosedürel materyaller sabit PBR değerlerine veya gömülü PNG/JPEG dokulara bake edildi; dış URI veya yerel yol yok.
4. Tüm animasyon eğrileri `LINEAR` veya `STEP` interpolasyonda; kesintisiz döngülerde başlangıç = bitiş.
5. Kamerada ve parent zincirinde **ölçek animasyonu veya `scale.uniform` binding'i yok**.
6. Export edilecek tüm nesnelerde benzersiz `viz_id` UUID var; aynı `(targetId, property)` çiftine çakışan binding veya aynı düğüm/kanala çakışan clip yok.
7. Parçacık efektlerinde yalnızca `particle.ring@1` kullanıldı ve toplam kapasite `200.000` sınırının altında.
8. Studio strict export **0 hata, 0 uyarı** ile tamamlandı; ardından Engine tarafında paket doğrulama, inceleme ve kısa bir sesli video render testi başarıyla geçti. Paket `dist/` klasörüne bırakıldı.

---

## 9. Yapılmaması Gerekenler

- Rust kodunda düğüm adına veya tasarıma özel `if` koşulları eklemek.
- GLB içine dış URI, yerel disk yolu veya internet URL’si koymak.
- Strict export’ta desteklenmeyen `AREA` ışık, Shape Key, Armature veya realize edilmemiş Geometry Nodes bırakmak.
- Kameraya veya kamera parent zincirine ölçek animasyonu / `scale.uniform` bağlayıcısı vermek.
- Sadece Blender compositor’a bağlı parlama efekti kurmak.
- Aynı düğümün aynı özelliğine çakışan iki `binding` veya iki `animation clip` tanımlamak.
