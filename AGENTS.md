# AGENTS.md — Proje Kuralları

Bu depoda çalışan tüm yapay zeka ajanları aşağıdaki kurallara uymak zorundadır.

## Zorunlu Mimari Kaynak

Önce şu belgeyi oku ve tüm değişiklikleri ona göre yap:
- `docs/MIMARI.md`

Yardımcı teknik kayıtlar:
- `docs/ADR-001-renderer-decision.md`
- `contracts/v1/specification.md`
- `contracts/v1/manifest.schema.json`
- `contracts/v1/capabilities.json`

## Yapılmaması Gerekenler (KESİN YASAK)

1. **İkinci motor veya eski kod geri getirme:** Silinen eski `pulse_visualizer` uygulamasını, eski 31 gömülü temayı veya ayrı bir render yolunu geri ekleme. Tek motor `visualizer-engine/`'dir.
2. **Sahneye özel Rust kodu yazma:** Yeni bir tasarım için `visualizer-engine/` içinde o sahneye özel kod, sabit kimlik veya gömülü shader yazma. Tasarımlar yalnızca `.viz` paketi olarak eklenir.
3. **Sözleşme kopyalarını ayrıştırma:** `contracts/v1/` değiştirildiğinde `visualizer-studio/contracts/v1/` ve `visualizer-engine/contracts/v1/` kopyalarını eşzamanlı güncelle ve bayt eşitliği testini geçir.
4. **Test edilmemiş yetenek ilan etme:** Çalıştırılmamış veya tam uygulanmamış bir özelliği `capabilities.json` içinde `supported` olarak işaretleme; sahte/mock test sonucu raporlama.
5. **Güvenlik kontrollerini gevşetme:** ZIP yol atlama, sembolik bağ, şifreli arşiv, SHA-256 hash, harici GLB URI veya `accessor`/`bufferView` sınır kontrollerini devre dışı bırakma.
6. **Platform uyumsuz ağır bağımlılık ekleme:** Mevcut Windows GNU ortamında derlenmeyen veya Linux/X11 zorunlu kılan ağır bağımlılıkları (örn. doğrulanmamış Bevy/Hanabi sürümleri) koşullu derleme ve kullanıcı onayı olmadan ana pakete ekleme.
7. **Çift ses veya çift video hattı kurma:** Mevcut `symphonia` / `cpal` tabanlı `viz-audio` varken ikinci bir ses oynatıcı/çözümleyici (örn. `rodio`) ekleme.
8. **Sabit geçici video dosya adı kullanma:** FFmpeg çıktılarında çakışabilecek sabit `.tmp.mp4` adı kullanma; benzersiz geçici dosya + atomik yeniden adlandırma + hata temizliğini koru.
9. **Arşiv görsellerini silme:** `archive-previews/` altındaki 31 referans ekran görüntüsünü kullanıcı açıkça istemeden silme.
10. **Blender sahnesini sessizce bozma:** Dışa aktarma sırasında kullanıcının açık sahne seçimini, aktif nesnesini veya mevcut `viz_id` değerlerini sessizce değiştirme.
11. **Otomatik push veya yıkıcı git işlemi yapma:** Kullanıcı açıkça istemeden `git push`, `reset --hard`, veya geçmiş yeniden yazma işlemleri yapma.

## Değişiklik Sonrası Doğrulama

- Engine: `cargo test --manifest-path visualizer-engine/Cargo.toml --workspace` (sıfır uyarı)
- Studio: `python -m unittest discover -s visualizer-studio/tests -v`
- Blender varsa: `blender_export_integration.py` testi
- Commit mesajlarını **Türkçe** yaz.
