# Docket pencere kabuğu Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox syntax for tracking.

**Goal:** Verilen planın yalnızca 1. iş paketini mevcut tasarımla uygulamak.

**Architecture:** Mevcut statik arayüz `ui/` altında korunur; Tauri 2 pencerenin yaşam döngüsünü yönetir. Sabitleme Rust tarafında tutulur, arayüz IPC sonucunu bekler. Tek örnek eklentisi ikinci başlatmayı mevcut pencereye yönlendirir.

**Tech Stack:** HTML/CSS/JavaScript, Tauri 2, Rust, Node yerleşik test çalıştırıcısı ve mevcut Chromium CDP yaklaşımı.

**Spec:** ../../Docket_Widget_Gelistirme_Plani.md (özellikle “İlk geliştirme oturumunun çıktısı”).

## Global Constraints

- Başlangıç genişliği 416 CSS px; 400–420 px ve kısa ekranlarda erişilebilirlik.
- Sabitle = odak kaybında görünür kalma; always-on-top kullanılmaz.
- Windows sol tepsi tıklaması, Linux tepsi menüsü ve tüm hedeflerde ikinci başlatma.
- Kapatmak/gizlemek uygulamayı sonlandırmaz; “Çıkış” sonlandırır.
- Tepsi kurulamazsa uygulama açılır, yeniden başlatıcıdan erişim korunur.
- Veri entegrasyonu, tercihlerin kalıcılığı ve gerçek ajan işlemleri 2–5. iş paketlerine aittir. Örnekler görünür etiket taşır.

## Review Focus

- Gizli/minimize pencereyi ikinci başlatma açmalı; başka örnek oluşmamalı.
- Tepsi desteği olmayan Wayland oturumunda uygulama başlatıcıdan geri gelmeli.
- Rust hatası sabitleme düğmesinde yalancı başarı üretmemeli; çift tıklama tek işlem olmalı.
- Monitör çıkarılması ve kısa ekran pencereyi erişilemez bırakmamalı.
- Escape önce açık menüyü kapatmalı; bir sonraki Escape paneli gizlemeli.

### Task 1: Masaüstü komutları ve mevcut arayüz

**Files:** `ui/*`, `tests/desktop.test.mjs`, `package.json`, `PRODUCT.md`.

**Interfaces:** `bindDesktop(core, controls, showToast): Promise<void>`; Rust `get_pinned() -> bool`, `set_pinned(pinned: bool) -> bool`, `hide_widget()`, `quit_widget()`.

Sonraki kullanıcı istekleriyle IPC, `get_window_state() -> {pinned, alwaysOnTop, canAlwaysOnTop}` ve hata döndürebilen `set_pinned` / `set_always_on_top` komutlarına genişletildi. Her zaman üstte tutmama ilk kısıtı, kullanıcının açık isteğiyle ayrı bir Windows ayarı eklenerek değiştirildi. Çerçevesiz/saydam görünüm, konum kilidi, opak/aydınlık tercihleri ve sessiz 60s yenileme bu ek kapsamdadır.

- [x] Komut sonucu, hata, ilk yükleme ve çift tıklama testlerini yaz; `npm.cmd test` ile eksik uygulamadan dolayı başarısızlığı gör.
- [x] Yerel düğmeleri bağla; örnek veriyi görünür etiketle; mevcut demo etkileşimlerini koru.
- [x] `npm.cmd test` geçmeli. Chromium ile 400/416/420 px, menü/Escape, kısa ekran ve demo grafik regresyonlarını doğrula.

### Task 2: Tauri pencere yaşam döngüsü

**Files:** `src-tauri/Cargo.toml`, `build.rs`, `tauri.conf.json`, `capabilities/main.json`, `src/{main,lib,widget}.rs`, `icons/*`.

**Interfaces:** `WidgetState` tek sabitleme kaynağıdır; `show_widget(&AppHandle)` tüm açılış yollarının ortak işlevidir.

- [x] Sabit/serbest odak kaybı ve yeniden sabitleme Rust testlerini yaz.
- [x] Tek örnek eklentisi ilk kaydedilir; açma/minimizasyonu kaldırma/merkezleme/odak ortaklaştırılır. Desteklenmeyen Wayland konumlandırması açmayı engellemez.
- [x] Tepsi aç/gizle/çıkış ve Windows tıklamasını bağla. Tepsi hatası ana pencereyi engellemez.
- [x] Kapatma isteğini gizlemeye dönüştür; yalnız serbest panel odak kaybında gizlenir.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` ve `npm.cmd run tauri build -- --bundles nsis` çalıştır; ortam engelini başarı diye raporlama.

### Task 3: Taşınabilir doğrulama ve teslim

**Files:** `tests/browser.mjs`, `verify.mjs`, `shoot.mjs`, `README.md`, `docs/desktop-validation.md`, `.github/workflows/check.yml`.

- [x] Kullanıcı adı/sabit port yerine proje göreli yolları, geçici profil ve port gerektirmeyen CDP pipe kullan. Tarayıcı için `CHROME_PATH` desteği ekle.
- [x] UI kontrollerini geçer/kalır assertion'larına çevir; görselleri `artifacts/` altına yaz.
- [x] Windows/Linux derleme CI tanımı ve gerçek masaüstü kabul kontrol listesi ekle.
- [ ] `npm.cmd test`, `npm.cmd run verify`, mümkünse Rust test/derleme ve gerçek masaüstü kontrolünü kaydet. Linux masaüstü kabulü geçmeden veri bağlantısına geçme.

## Execution record

- Kullanıcı hazır planın incelenip uygulanmasını istedi; tasarım/onay turu tekrarlanmadı.
- `docket/` (o günkü adıyla `nobet/`) başlangıçta boş ve Git deposu değil; worktree/commit uygulanmaz. Kaynak mockup salt okunur tutuldu, dosyalar buraya kopyalandı.
- Kaynak yol kullanıcı tarafından verildi: `Desktop/kota-widget-mockup`.
- İlk inceleme: Cargo/Rust PATH üzerinde yok, standart `.cargo/bin` yok; npm registry isteği EACCES; WSL listeleme erişimi yok. Kullanıcı Rust kurulumunu yapıyor.
- Kullanıcı Rust 1.100.0 kurdu ve `npm install` çalıştırdı. 5/5 Node testi, Chromium doğrulaması ve görseller geçti. `cargo fmt --check` ve Rust durum testlerinin metadata derlemesi geçti; test ikilisi linker eksikliğinden çalıştırılamadı.
- Karar: İlk iki CDP denemesinde renderer yanıt vermedi; içerik süreçleri kısıtlı Windows oturumunda açılamıyordu. Yalnız bu repo için açılan geçici test tarayıcısında `--no-sandbox` kullanıldı; pipe ile sabit port ihtiyacı kaldırıldı. Uygulamanın CSP/yetki sınırları korunuyor.
- Kullanıcı `MustafArikan/nobet` reposunu oluşturdu; GitHub API ile private olduğu doğrulandı. 15 Kasım'da ürün adı Docket oldu; GitHub deposunun `docket` olarak yeniden adlandırılması bekliyor. Yerel Git yazımı `.git/config` izni nedeniyle engellendi; commit/push henüz yapılmadı.
- Kod incelemesi: `requesting-code-review` gereği salt okunur bağımsız inceleyiciye gönderildi. Native derleme ve gerçek masaüstü kabulü henüz geçmedi; veri iş paketlerine geçilmedi.
- Kullanıcı `cargo fetch` ile 458 crate indirdi. Tekrarlanan çevrimdışı `cargo test` bağımlılıkları buldu ve MSVC `link.exe` eksikliğinde durdu. C++ workload kurulumunun tamamlanması bekleniyor.
- Bağımsız inceleme tek önemli hata buldu: ana ekranla mevcut ekran arasında boyut/konum uyuşmazlığı. Mevcut ekran önceliği ortak saf geometri hesabına taşındı ve üç Rust regresyon testi yazıldı; metadata derlemesi geçti. Linker kurulumu tamamlanmadığı için çalışma zamanı RED→GREEN iddiası yok.
- Son doğrulama: `npm test` 5/5, `npm run verify` geçti; geometri ve sabitleme testleri metadata üretti. Küçük bulgu ertelendi: durum testlerinin adları focus olayını ima ediyor; kapsamı yalnızca durum kontrolü. Gerçek focus kabulü kontrol listesinde açık.
- Kullanıcı C++ kurulumunun süreceğini, bitince Cargo testini kendi terminalinde çalıştıracağını belirtti. Beklenen komutlar ve GitHub ilk gönderim adımları README'de; native kabul beklediğinden iş paketi tamamlandı olarak işaretlenmedi.
- C++ Build Tools kuruldu. Yerelde çevrimdışı `cargo test --locked --manifest-path src-tauri/Cargo.toml` çalıştırıldı: geometri/durum 5/5 geçti, ana ikili ve doctest hedefleri de başarılı. Kullanıcıya pencereyi açmak için test komutu yerine `npm.cmd run tauri dev` iletildi. Gerçek pencere/tepsi/Wayland kabulü hâlâ açık.
- Kullanıcının ek kapsamı tamamlandı: çerçevesiz saydam pencere, pin konum/boyut kilidi, Windows topmost, gizli scrollbar, kalıcı opak/aydınlık görünüm ve sessiz 60s yenileme. Son kanıtlar: JS 8/8, Rust 11/11, Chromium verify, optimize Windows release derlemesi geçti. `dist/Docket.exe` hazır; NSIS indirmesi ağ engeliyle, masaüstü kopyası dosya izniyle engellendi. Kullanıcıya tek kopyalama komutu verildi. Ayrıntılı devam notu `DEVLOG.md`.
