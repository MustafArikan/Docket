# Docket

Docket, Windows, Linux ve macOS hedefleyen 416 px masaüstü ajan panelidir. Masaüstü görünümü makinede kurulu kodlama ajanlarının (Codex, Claude Code, Cursor, Antigravity CLI, OpenCode, Grok CLI) kalan limitlerini, son 24 saatin saatlik token kullanımını, canlı oturumlarını ve bekleyen izin isteklerini gösterir. Tarayıcı görünümü örnek veri kullanır.

Mevcut mockup `ui/` altında korunur. Normal tarayıcı girişinde tanıtım panosu, `?embed=1` ile panel görünür. Masaüstü uygulaması paneli doğrudan açar. Ayrı bir ön yüz derleyicisi veya sunucu kurulumu gerekmez.

## Windows kurulumu

Node.js 22+, Rust stable MSVC, WebView2 ve Visual Studio 2022 Build Tools içindeki **Desktop development with C++** bileşeni (MSVC ve Windows SDK) gerekir. Kurulumdan sonra yeni terminal açın.

```powershell
cd C:\Users\Mustafa\docket
npm.cmd ci
cargo test --manifest-path src-tauri/Cargo.toml
npm.cmd run tauri dev
```

`npm.cmd`, PowerShell'in `.ps1` yürütme ilkesini değiştirmeden npm'i çalıştırır. İlk Cargo çalıştırması Rust bağımlılıklarını indirir. `link.exe not found` hatası Rust hatası değildir; C++ workload/SDK kurulumunu kontrol edin.

Kurulum paketi:

```powershell
npm.cmd run tauri build -- --bundles nsis
```

Çıktı: `src-tauri/target/release/bundle/nsis/`.

## Linux paketleri

CI, Linux x86_64 için üç paket hedefler. Dağıtım ve masaüstü doğrulaması [kabul matrisinde](docs/desktop-validation.md) izlenir.

| Dağıtım | Paket |
|---|---|
| Ubuntu 24.04+, Debian 13+, güncel Linux Mint ve Pop!_OS | `.deb`, `sudo apt install ./docket.deb` |
| Güncel Fedora | `.rpm`, `sudo dnf install ./docket.rpm` |
| Güncel Arch, Manjaro ve openSUSE Tumbleweed | AppImage, dosyaya çalıştırma izni verip aç |

Komutlarda indirdiğin dosyanın adını kullan. AppImage FUSE nedeniyle açılamazsa `./Docket.AppImage --appimage-extract-and-run` ile çalıştır. CI tabanı Ubuntu 24.04 olduğu için eski dağıtımların çalışma zamanı uyumluluğu ayrıca doğrulanmalı.

### Ubuntu 24.04 üzerinde kaynak koddan derleme

```sh
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential libxdo-dev libdbus-1-dev libssl-dev librsvg2-dev libayatana-appindicator3-dev patchelf
npm ci
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
npm run tauri build -- --bundles deb,rpm,appimage
```

Node.js 22+ ve Rust stable ayrıca kurulu olmalıdır. `.deb` dosyası `src-tauri/target/release/bundle/deb/` altına yazılır. GNOME'da tepsi göstergesi bulunmayabilir; uygulamayı menüden yeniden açmak aynı paneli gösterir. Wayland'da pencere konumunu masaüstü yöneticisi belirleyebilir.

## macOS kurulumu

Node.js 22+, Rust stable ve Xcode Command Line Tools gerekir. Uygulamayı geliştirme modunda açmak için `npm ci` ve `npm run tauri dev` çalıştır. DMG üretmek için `npm run tauri build -- --bundles dmg` kullan. macOS paneli opaktır ve Dock simgesinden geri açılabilir.

## Sağlayıcı bağlantıları

| Ajan | Oturum | Bağlam | Limit | İzin ver / Reddet | Compact |
|---|---|---|---|---|---|
| Codex | App Server soketi | var | 5 saat + haftalık | var | gerçek |
| OpenCode | yerel servis | yok | Zen free: limit takılması ve açılış saati | var | gerçek |
| Claude Code | `claude agents --json` | status line | 5 saat + haftalık (status line) | PermissionRequest kancası | komut (tmux/pano) |
| Cursor | hooks | yok | kaynak yok | shell + MCP kancası | yok |
| Antigravity CLI | statusLine | var | haftalık (`agy usage`) | PreToolUse kancası | komut (tmux/pano) |
| Grok CLI | `active_sessions.json` | status line | tek dönem (`grok usage`) | yalnızca Reddet / Devam | komut (tmux/pano) |

Kurulum adımları her ajanın kendi klasöründedir: [Claude](integrations/claude/README.md), [Cursor](integrations/cursor/README.md), [Antigravity](integrations/antigravity/README.md), [OpenCode](integrations/opencode/README.md), Grok (`integrations/grok/`).

- **Limit verisi uydurulmaz.** Kaynağı olmayan pencere "pencere yok" ya da "limit verisi yok" olarak görünür, sıfır yazılmaz. Sıfırlanma zamanı geçmiş okuma "eski veri" olarak işaretlenir. Son okunan değer `~/.cache/docket/*-limits.json` içinde saklanır, ajan kapalıyken de görünür.
- **Onay köprüsü:** Kancalar isteği `~/.config/dev.mustafarikan.docket/approvals/` altına yazar (0600) ve Docket'in kararını bekler. Docket kapalıysa, zaman aşımında veya hatada kanca karar vermez ve ajanın kendi onay istemi çıkar; hiçbir şeye kendiliğinden izin verilmez. Ayarlardaki "Onay: sadece riskli" anahtarı okuma gibi zararsız araçları Docket'e sormadan geçirir.
- **Compact:** Codex ve OpenCode API ile gerçekten compact edilir. Claude, Grok ve Antigravity dışarıdan compact tetiklemeye izin vermez. Oturum tmux içinde çalışıyorsa Docket, ajanın süreç ağacından paneli bulur ve oturum boştayken `/compact` + Enter gönderir; tmux dışında komut panoya kopyalanır. Düğme bağlam %50'yi geçince görünür. Gönderilmemiş taslak yazı varsa `/compact` onun sonuna eklenir.
- **Cursor:** Docket kapalıyken Cursor her shell ve MCP çağrısında kendi onayını ister, çünkü Cursor'da boş kanca cevabı komutu onaysız çalıştırır.

## Kota ve model kullanımı

Saatlik token grafiği şu kaynakları toplar: Codex oturum kayıtları (`CODEX_HOME`), Claude Code yerel kullanım meta verisi, OpenCode 2.x veritabanı (salt okunur), Grok `usage.json`, Antigravity `transcript.jsonl` ve Cursor stop kancasının yazdığı `cursor-usage.jsonl`. Ham transcript içeriği ve e-posta adresi saklanmaz. Grafik tüm modelleri veya seçilen modeli gösterir; modeller `Sağlayıcı · model adı` biçiminde listelenir. Cursor verisi kanca kurulduktan sonraki turlardan başlar.

## Davranış

- **Sabitle:** konum/sürükleme ve boyutlandırma kilitlenir; odak başka uygulamaya geçtiğinde panel açık kalır. Yeniden gösterme görünür konum/boyutu değiştirmez. Bu aşamada sabitleme yeniden başlatmada sıfırlanır.
- **Üstte göster:** Windows'ta Ayarlar içindeki seçenek paneli diğer uygulamaların üstünde tutar ve odak kaybında gizlenmeyi engeller. GNOME Wayland'da Docket başlığına sağ tıklayıp pencere menüsünden **Her Zaman Üstte** seçeneğini aç.
- **Görünüm:** Windows çerçevesi yoktur; üstteki DOCKET alanından sürüklenir. Windows ve Linux'ta varsayılan panel yarı saydamdır. Ayarlar içindeki Opak panel ve Aydınlık tema tercihleri yeniden açılışta korunur.
- **Kaydırma:** sağ kaydırma çubuğu gizlidir; tekerlek ve klavye ile kaydırma korunur.
- **Yenileme:** ilk açılışta ve her 60 saniyede Codex verisi okunur. Manuel yenileme düğmesi de aynı okumayı başlatır.
- **Serbest panel:** odak kaybında gizlenir. Linux Wayland oturumlarında Gizle, Escape veya pencereyi kapatma ile saklanır.
- **Kapat / Gizle:** paneli gizler; uygulamayı sonlandırmaz.
- **Çıkış:** tepsi menüsünden veya Ayarlar içinden uygulamayı kapatır.
- **Escape:** önce açık oturum menüsünü/ayarları kapatır; açık menü yoksa paneli gizler.
- **Yeniden aç:** Windows'ta sol tepsi tıklaması; tüm hedeflerde tepsi menüsündeki “Widget’ı aç” veya uygulamayı tekrar başlatma. İkinci süreç mevcut pencereyi açıp kapanır.
- **Tepsi yoksa:** uygulama yine açılır ve uygulama başlatıcıdan geri çağrılabilir. Görev çubuğu girişi de korunur.

## Doğrulama

```sh
npm test
npm run verify
npm run shoot
cargo test --manifest-path src-tauri/Cargo.toml
```

İlk komut Node'un yerleşik test çalıştırıcısını kullanır ve hesap/ağ istemez. `verify` gerçek Chromium'da boyut, kaydırma, grafik, menü, klavye ve UI–IPC sınırını doğrular. Chrome veya Edge otomatik bulunur; gerekirse `CHROME_PATH` ile tarayıcı dosyasını seçin. `shoot` görselleri `artifacts/` altına yazar (`OUTPUT_DIR` ile değiştirilebilir).

Test tarayıcısı yalnızca proje dosyalarını sunan loopback sunucusunu kullanır, rastgele port ve ayrı geçici profil açar. Kısıtlı Windows test ortamında Chromium içerik süreçleri için `--no-sandbox` kullanılır; Tauri uygulamasının güvenlik ayarları bundan etkilenmez. Gerçek kullanıcı tarayıcısı/profili kullanılmaz.

CI, Windows NSIS ve Ubuntu `.deb` derlemelerini ayrı işletim sistemlerinde tanımlar. CI derlemesi, gerçek tepsi/Wayland testi yerine geçmez. [Masaüstü kabul kaydı](docs/desktop-validation.md) tamamlanmadan 1. iş paketi kabul edilmiş sayılmaz ve veri bağlantılarına geçilmez.

[Ürün kapsamı](PRODUCT.md) · [Orijinal geliştirme planı](docs/Docket_Widget_Gelistirme_Plani.md) · [Çoklu platform ve canlı Codex planı](docs/superpowers/plans/2026-11-26-cross-platform-codex.md) · [Canlı sağlayıcı bağlantıları planı](docs/superpowers/plans/2026-11-26-live-providers.md)

## GitHub

Depo: [MustafArikan/Docket](https://github.com/MustafArikan/Docket) (private). Çoklu ajan çalışması `wip/multi-agent` dalında.

Not: npm ve crates.io'da `docket` adı başka paketler tarafından kullanılıyor. Uygulama GitHub sürümü olarak dağıtıldığı sürece bu bir engel değil; npm/crates üzerinden paket yayınlanacaksa `docket-app` gibi bir ad seçilmeli.

Git kimliğiniz mevcut global ayardan alınır. `node_modules`, derleme çıktıları, geçici test profilleri ve `artifacts` dışarıda bırakılır. CI durumu için [DEVLOG](DEVLOG.md) dosyasına bak.
