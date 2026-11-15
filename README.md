# Docket

Ajan kontrol paneli. Windows ve Linux için 416 px masaüstü paneli. **Bu teslim yalnızca geliştirme planının 1. iş paketidir:** pencere, tepsi, sabitleme ve tek örnek. Ekrandaki kota, grafik, oturumlar ve ajan işlemleri örnektir.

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

## Ubuntu 24.04

```sh
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev librsvg2-dev libayatana-appindicator3-dev patchelf
npm ci
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
npm run tauri build -- --bundles deb
```

Node.js 22+ ve Rust stable ayrıca kurulu olmalıdır. `.deb` dosyası `src-tauri/target/release/bundle/deb/` altına yazılır. GNOME'da tepsi göstergesi bulunmayabilir; uygulamayı menüden yeniden açmak aynı paneli gösterir. Wayland'da pencere konumunu masaüstü yöneticisi belirleyebilir.

## Davranış

- **Sabitle:** konum/sürükleme ve boyutlandırma kilitlenir; odak başka uygulamaya geçtiğinde panel açık kalır. Yeniden gösterme görünür konum/boyutu değiştirmez. Bu aşamada sabitleme yeniden başlatmada sıfırlanır.
- **Üstte göster:** Ayarlar içindeki ayrı seçenek, Windows'ta diğer uygulamaların üstünde tutar ve odak kaybında gizlenmeyi engeller. Linux'ta doğrulanana kadar devre dışıdır.
- **Görünüm:** Windows çerçevesi yoktur; üstteki DOCKET alanından sürüklenir. Varsayılan panel yarı saydamdır. Ayarlar içindeki Opak panel ve Aydınlık tema tercihleri yeniden açılışta korunur.
- **Kaydırma:** sağ kaydırma çubuğu gizlidir; tekerlek ve klavye ile kaydırma korunur.
- **Yenileme:** her 60 saniyede sessizce yenilenir; manuel düğme korunur. Henüz canlı veri sağlayıcısı bağlı değildir.
- **Serbest panel:** odak kaybında gizlenir.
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

[Ürün kapsamı](PRODUCT.md) · [Orijinal geliştirme planı](docs/Docket_Widget_Gelistirme_Plani.md) · [Bu oturumun uygulama planı](docs/superpowers/plans/2026-11-14-widget-shell.md)

## GitHub'a ilk gönderim

Depo adı **Docket** olacak. GitHub'daki mevcut private depoyu (`MustafArikan/nobet`) **Settings → Rename** ile `docket` yapın; GitHub eski URL'leri yeni adrese yönlendirir. Depo adı yerel klasör adından bağımsızdır, commit geçmişi etkilenmez. Yerel sandbox `.git/config` yazımına izin vermediğinden commit/push henüz yapılmadı. Kendi terminalinizde, test sonucunu kontrol ettikten sonra:

```powershell
cd C:\Users\Mustafa\docket
git add .
git commit -m "feat: add Docket desktop agent panel"
git remote add origin https://github.com/MustafArikan/docket.git
git push -u origin main
```

Not: npm ve crates.io'da `docket` adı başka paketler tarafından kullanılıyor. Uygulama GitHub sürümü olarak dağıtıldığı sürece bu bir engel değil; npm/crates üzerinden paket yayınlanacaksa `docket-app` gibi bir ad seçilmeli.

Git kimliğiniz mevcut global ayardan alınır. `node_modules`, derleme çıktıları, geçici test profilleri ve `artifacts` dışarıda bırakılır. Bu ilk gönderim tanımlı CI işlerini de başlatır; CI sonucu henüz doğrulanmadı.
