# Docket — devam notları

## 9 Aralık 2026 — CI: windows/macos onay ve Grok testleri

- Kök neden: `claude-permission`, `hook-approvals` ve `grok-statusline` testleri betiklere sahte yapılandırma klasörünü yalnızca `XDG_CONFIG_HOME` ile veriyordu. Betikler Windows'ta `APPDATA`, macOS'ta `~/Library/Application Support` kullandığı için gerçek kullanıcı klasörüne bakıp istek dosyasını bulamadı ("Unexpected end of JSON input", "request was written while waiting").
- Düzeltme: `tests/config-root.mjs` her platformun beklediği ortam değişkenlerini (HOME/USERPROFILE/APPDATA/XDG_CONFIG_HOME) ayarlıyor; üç test dosyası bunu kullanıyor. Windows'ta POSIX izin biti olmadığından `0o600` doğrulaması yalnızca Windows dışında yapılıyor.
- İkinci kök neden: `npm run verify` her çalıştırmada farklı yerde kırılıyordu (genişlik 376/380, uyarı rengi eski palette kalıyor): `tests/browser.mjs` `evaluate` yavaş runner'larda viewport/stil değişikliğinden bir kare önce okuyordu. Her okumadan önce iki kare (en fazla 150 ms) bekleniyor.
- Üçüncü kök neden: `futures_util::join!` özelliği `async-await-macro` ister; `Cargo.toml` yalnızca `sink` açıyordu. Linux'ta başka bağımlılıklar özelliği açtığı için derleniyordu, Windows/macOS'ta `cargo test` derlenemiyordu. Özellik açıkça eklendi (sürüm değişmedi, Cargo.lock aynı).
- Dördüncü kök neden (Rust testleri): test geçici klasörleri nanosaniye saatiyle adlandırılıyordu; Windows/macOS'ta saat kaba olduğundan paralel testler aynı klasöre düştü (`AlreadyExists`). Sayaç eklendi (antigravity, approvals, cursor, grok). Ölü hook PID'ini eleme yalnızca Linux'ta (`/proc`) uygulanıyor; bu doğrulama ayrı bir `#[cfg(target_os = "linux")]` teste ayrıldı, diğer platformlarda hook'un kendi zaman aşımı temizler.
- Doğrulama: Linux'ta `npm test` 41/41, `verify` PASS. Windows/macOS sonucu CI'da izlenecek.

## 4 Aralık 2026 — çoklu ajan: limit, onay, token, compact

- CI windows/macos `verify` kırmızısının nedeni CSS değil test harness yarışıydı: `Page.navigate` yeni belge yüklenmeden dönüyor, ölçüm `.embed` sınıfı eklenmeden yapılıyordu (416-40=376, 420-40=380). `tests/browser.mjs` düzeltildi.
- Üst bölüm "Kalan limit": kurulu her ajan için 5 saatlik ve haftalık pencere. Claude (status line `rate_limits`), Antigravity (`agy usage`, yalnız haftalık), Grok (`grok usage`, tek dönem), OpenCode Zen free (veritabanındaki `FreeUsageLimitError` kayıtlarından açılış saati). Cursor için yerel kaynak yok.
- Grok CLI adaptörü: oturumlar, bağlam, limit, token.
- Ortak onay köprüsü: Claude (PermissionRequest), Cursor (shell/MCP), Antigravity (PreToolUse) için İzin ver/Reddet; Grok yalnızca Reddet/Devam. Docket kapalıysa veya hata olursa ajanın kendi istemi çıkar. "Sadece riskli" kapsam ayarı.
- Token grafiğine Grok, Antigravity ve Cursor eklendi. Her oturumda bağlam yüzdesi; %50'de compact düğmesi. tmux içindeki Claude/Grok/Antigravity oturumlarına Docket `/compact` gönderir.
- Kullanıcı ayarlarına kurulanlar (yedekler `*.bak-docket-20261204*`): `~/.claude/settings.json` (statusLine, PermissionRequest), `~/.cursor/hooks.json`, `~/.gemini/antigravity-cli/settings.json`, `~/.gemini/config/hooks.json`, `~/.grok/config.toml`, `~/.grok/hooks/docket.json`.
- Doğrulama (Fedora): Rust 59/59, JS 41/41, verify PASS. Claude onayı canlıda denendi. agy ve Grok onayları karar dosyasıyla denendi. Cursor onayı ve panoya kopyalama canlıda denenmedi.
- Açık: OpenCode ve Cursor bağlam yüzdesi yok; Cursor "İzin ver"in Cursor istemini atladığı doğrulanmadı.

## 15 Kasım 2026 — Docket adı

- Ürün adı **Docket** oldu: yerel klasör `C:\Users\Mustafa\docket`, npm paketi `docket`, Rust paketi/kütüphanesi `docket` / `docket_lib`, Tauri ürün adı `Docket`, kimlik `dev.mustafarikan.docket`.
- Arayüzde marka `DOCKET`, localStorage anahtarları `docket.*`, tepsi kimliği `docket-tray`, CI artefaktı `docket-*` oldu.
- GitHub deposu `MustafArikan/Docket` (private) olarak açıldı. İlk commit `77aa4c3` `main` dalına push edildi; `main` artık `origin/main`'i takip ediyor.
- npm ve crates.io'da `docket` adı alınmış. GitHub Releases ile dağıtımda sorun yok; npm/crates yayını için `docket-app` gibi bir ad gerekir.
- Yeni release `dist/Docket.exe` olarak üretildi; eski `NOBET.exe` kopyaları geçersiz. Masaüstü kopyası `C:\Users\Mustafa\Desktop\Docket.exe`; eski masaüstü ikilisi kaldırıldı.
- Doğrulama: JS 8/8, Rust 11/11, Chromium verify 400/416/420 px geçti; `shoot` dört görseli yeniledi. Release 8.8 MB, PE subsystem 2. Gerçek exe başlığı `Docket - ajan kontrol paneli`, gerçek pencere görüntüsü `artifacts/app-window-docket.png`.

## 15 Kasım 2026 — karar kartları

- Karar kartları yeniden düzenlendi. Eylem düğmeleri başlık satırına alındı; istek, gerekçe ve sonuç metni tam genişlikte okunuyor.
- Her karta görünür `amaç` satırı eklendi: compact "Bağlamı %31'e indirip çalışmayı sürdürmek"; Codex onayı "Chat 1'in değişikliklerini testle doğrulamak".
- Alt bağlam satırı onayın sonucunu gösteriyor: "%87 → %31" ve "test çalışır · cwd kota-widget-mockup".
- `verify.mjs` amaç ve sonuç metinlerini doğruluyor. `shoot.mjs` kararlar bölümünü `artifacts/decisions.png` olarak kaydediyor.
- JS testleri 8/8, Chromium verify 400/416/420 px geçti.

## 14 Kasım 2026

### Kapsam ve kaynaklar

- Çalışma klasörü: `C:\Users\Mustafa\docket`.
- Kullanıcının verdiği plan: `docs/Docket_Widget_Gelistirme_Plani.md`. İlk oturum hedefi yalnızca 1. iş paketi; canlı sağlayıcılara henüz geçilmedi.
- Kaynak mockup: `C:\Users\Mustafa\Desktop\kota-widget-mockup`. Kaynaklar değiştirilmedi; arayüz `ui/`, dört görsel referans `tests/references/` altına kopyalandı.
- Private GitHub deposu `https://github.com/MustafArikan/nobet` olarak açıldı; 15 Kasım'da ürün adı Docket oldu ve depo `MustafArikan/Docket` adresine taşındı. İlk commit `77aa4c3` push edildi; `main` `origin/main`'i takip ediyor.
- Rust 1.100.0, Node 22.23.2, Tauri CLI 2.12.4 / Rust Tauri 2.12.5. Kullanıcı Rust, C++ Build Tools/MSVC + SDK ve npm/Cargo bağımlılıklarını kurdu. İlk `link.exe` hatası çözüldü.

### Yapılanlar

- Tauri 2 + statik HTML/CSS/JS kabuğu; 416 px başlangıç genişliği.
- Tek örnek eklentisi: ikinci başlatma mevcut paneli açar. Windows sol tepsi tıklaması, tüm hedeflerde tepsi aç/gizle/çıkış menüsü.
- Kapatma/gizleme uygulamayı sonlandırmaz; açık Çıkış komutu sonlandırır. Tepsi kurulamazsa uygulama yine açılır.
- Kullanıcı gerçek Windows tepsi menüsünden pencerenin açıldığını doğruladı. İlk başlangıçta görünmeme sorunu için ilk odaksız olayın gizleme üretmesi engellendi; yalnız gerçek odaklı → odaksız geçiş gizler.
- Kullanıcının sonraki istekleri: Windows başlık çerçevesi kaldırıldı, saydam pencere + yarı saydam koyu panel yapıldı. Kullanıcı saydam görünümü beğendiğini belirtti.
- DOCKET başlığı sürükleme alanıdır. Pin açıkken sürükleme ve boyutlandırma kilitlenir; odak kaybında açık kalır. Yeniden gösterme erişilebilir konum/boyutu korur; ekran dışına taşmışsa kurtarılır.
- Ayarlar → Üstte göster: Windows'ta topmost ve odak kaybında açık kalma birlikte uygulanır. Linux'ta doğrulanana kadar seçenek devre dışıdır. Yerel işlem hatasında düğme yalancı başarı göstermez; Rust durumu geri alınır.
- Sağ kaydırma çubuğu gizlendi; tekerlek/klavye kaydırması korunuyor.
- 60 saniyede bir sessiz otomatik yenileme; manuel düğme duruyor. **Veri kaynağı hâlâ demo:** bu yenileme canlı kota okuması değildir.
- Opak panel ve Aydınlık tema ayarları eklendi; bu iki tercih WebView localStorage içinde yeniden açılış için saklanıyor. Pin/topmost/konum henüz uygulama yeniden başlatmaları arasında saklanmıyor.
- UI'da görünür örnek etiketi var; footer'daki sahte “OpenCode canlı” iddiası kaldırıldı. Demo compact/izin işlemleri gerçek sağlayıcıya gitmez.
- Dar pencere, menü, Escape, hata ve çift tıklama kontrolleri; taşınabilir Chromium pipe test aracı; rastgele yerel port ve geçici profil; ekran görüntüsü komutları.
- Windows NSIS ve Ubuntu `.deb` için ayrı CI işleri yazıldı; CI henüz GitHub'da çalıştırılmadı.

### Doğrulamalar

- `npm.cmd test`: son genişletilmiş sürüm 8/8 geçti.
- `npm.cmd run verify`: 400/416/420 px, kaydırma, grafik, menü/odak/Escape, pin sürükleme kilidi, topmost IPC, tema/opaklık ve reload kalıcılığı, sessiz 60s yenileme geçti.
- `cargo test --locked --manifest-path src-tauri/Cargo.toml`: 11/11 geçti (odak, pin/topmost gizleme politikası, monitör geometri hesapları).
- Bağımsız kod incelemesindeki iki önemli monitör bulgusu düzeltildi: mevcut/ana ekranı karıştırma ve normal yeniden açılışta boyut büyütüp yeniden merkezleme. Son düzeltme sonrasında Rust testleri 11/11 ve release derlemesi yeniden geçti.
- Kaynak mockup'tan gelen küçük yazı uyarıları açık, bastırılmadı; yeni ayar satırları ve örnek açıklaması 12 px. Aydınlık tema/yarı saydam yüzey için renkler uyarlandı.
- Bilgisayar kullanım araçları (`list_windows`/tarayıcı inventory) zaman aşımına uğradı; Windows kabulünde kullanıcının gözlemleri esas alındı. Gerçek Wayland testi yapılmadı.

### Teslim durumu

- Windows optimize release üretildi: `dist/Docket.exe` (yaklaşık 9.2 MB). PE başlığı Windows x64 GUI/konsolsuz olarak doğrulandı. `npm.cmd run tauri build -- --no-bundle` geçti.
- NSIS kurulum paketi, NSIS 3.13 ZIP indirmesinde sandbox ağ engeline (10013) takıldı. Normal `.exe` bu hatadan bağımsız üretildi. `.deb` oluşturulmadı.
- Masaüstüne doğrudan kopyalama izin hatasıyla engellendi. Kullanıcıya `copy /Y "C:\Users\Mustafa\docket\dist\Docket.exe" "C:\Users\Mustafa\Desktop\Docket.exe"` komutu verildi. Dosyanın masaüstünde bulunduğu henüz doğrulanmadı.
- Son tam kontrollerde 8/8 JS, 11/11 Rust ve Chromium verify geçti. Koyu/aydınlık ekran görüntüleri incelendi; 320px kısa ekranda ayar menüsü 302.4px içinde. Yeniden açmada görünür konum ve boyut korunuyor; minimize pencere önce geri yüklenip sonra geometri kontrol ediliyor.
- Nihai derleme: `artifacts/cargo-test-final.log` 11/11; `artifacts/release-final.log` başarılı optimize release (1m31s); en güncel ikili yeniden `dist/Docket.exe` konumuna kopyalandı. Geçici derleme hataları son çalıştırmada yok. Derleme çıktıları `artifacts/`, `dist/`, `target/` Git dışında.
- `docs/desktop-validation.md` gerçek masaüstü kontrol listesidir. Windows ölçek, ikinci monitör çıkarma, temiz kurulum/kaldırma ve Linux GNOME/KDE Wayland/X11 kontrolleri henüz tamamlanmadı.

### Yarın nereden devam edilecek?

1. Bu notu ve `docs/desktop-validation.md` dosyasını oku. Kullanıcı son isteklerin tamamlanmasını, masaüstüne exe eklenmesini ve bugünlük durulmasını istedi.
2. Masaüstü/release uygulamasında pin ile sürükleme kilidi, konum korunması, Üstte göster, ilk açılış görünürlüğü, tema/opaklık ve sessiz yenilemeyi kullanıcıyla doğrula. Geliştirme sürümü açıksa tepsiden Çıkış ile kapatıp release sürümünü aç; tek örnek eklentisi aksi halde eski süreci öne getirir.
3. Native pin/topmost/konum tercihlerinin yeniden başlatmada sıfırlandığını unutma; kalıcılık 2. iş paketinin işi.
4. GitHub ilk commit/push tamam; CI sonucunu kontrol et. Ardından gerçek Linux Wayland erişilebilirlik kapısı. Kabul geçmeden veri entegrasyonlarını tamamlanmış sayma.
5. Sonraki plan: demo/canlı ayrımı ve kalıcılık → Codex `account/rateLimits/read` → gerçek oturum/token → OpenCode izin/compact. ChatGPT sohbet mesaj limiti ile Codex kotasını karıştırma. Bilinmeyen değer tahmin edilmez.
