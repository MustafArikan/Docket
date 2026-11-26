# Pencere kabuğu doğrulama kaydı

## Otomatik kontroller — 14 Kasım 2026

| Kontrol | Durum | Kanıt / sınır |
|---|---|---|
| `npm.cmd test` | Geçti: 8/8 | İlk durum yükleme, yanıt bekleme, çift tıklama, hata, gizle/çıkış ayrımı, pin sürükleme kilidi ve topmost kontrolü. |
| `npm.cmd run verify` | Geçti | Chromium: 400/416/420 px, kısa ekran kaydırma, görünür örnek etiketi, grafik, menü odağı ve Escape; tema/opaklık kalıcılığı, sessiz 60s yenileme; native IPC sınırı taklit edilir. |
| `npm.cmd run shoot` | Geçti | `artifacts/{widget,short,board}.png`; widget ve kısa ekran görselleri incelendi. |
| Rust durum/geometri testleri | Geçti: 11/11 | Pin/topmost, gerçek odak geçişi, görünür konum ve negatif monitör koordinatları doğrulandı. |
| Rust biçimi / durum testlerinin tip kontrolü | Geçti | `cargo fmt --check`; `rustc --test --emit=metadata src-tauri/src/state.rs`. Metadata üretimi testlerin çalıştığı anlamına gelmez. |
| `cargo test --locked --manifest-path src-tauri/Cargo.toml` | Geçti | 11 birim testi, 0 hata; ana ikili test hedefi ve doctest hedefi de başarıyla tamamlandı. |
| `npm.cmd run tauri build -- --no-bundle` | Geçti | Optimize Windows release ikilisi üretildi; `dist/Docket.exe` olarak kopyalandı. PE başlığı Windows x64 GUI subsystem (konsolsuz) doğrulandı. |
| NSIS / `.deb` | Eksik | NSIS aracı indirilirken sandbox ağ engeli (10013). Normal `.exe` üretildi. Linux `.deb` derlenmedi. |
| Masaüstü kopyası | Kullanıcı adımı bekliyor | `C:\Users\Mustafa\Desktop\Docket.exe` yazımı sandbox tarafından reddedildi. Kullanıcıya tek CMD copy komutu verildi; doğrudan masaüstüne eklenmiş sayılmıyor. |
| Aydınlık/koyu görsel kontrol | Geçti | `artifacts/settings-{dark,light}.png` incelendi; 320 px yükseklikte ayar menüsünün altı 302.4 px içinde. |
| Görsel tarama | Açık uyarılar | Kaynak mockup'taki 8–10.5 px yazı boyutları ve dekoratif pulse uyarıları mevcut; bastırılmadı. Yeni örnek açıklaması ve yeni masaüstü düğmelerinin kullandığı ayar satırları 12 px. Eski ekranın tamamını bu teslimde yeniden düzenleme kararı alınmadı. |

## Docket adı release — 15 Kasım 2026

| Kontrol | Durum | Kanıt / sınır |
|---|---|---|
| `npm.cmd test` | Geçti: 8/8 | Paket adı `docket`; davranış testleri değişmedi. |
| `cargo test --manifest-path src-tauri/Cargo.toml` | Geçti: 11/11 | Paket/kütüphane `docket` / `docket_lib`; testler değişmedi. |
| `npm.cmd run verify` | Geçti | Chromium 400/416/420 px, kaydırma, grafik, menü/odak/Escape, masaüstü IPC. |
| `npm.cmd run shoot` | Geçti | `artifacts/{widget,short,board,decisions}.png` yenilendi; DOCKET markası 416 px'te taşmıyor. |
| `npm.cmd run tauri build -- --no-bundle` | Geçti | `dist/Docket.exe`, 8.8 MB; PE subsystem 2 (GUI). |
| Masaüstü kopyası | Geçti | `C:\Users\Mustafa\Desktop\Docket.exe`; eski `NOBET.exe` kaldırıldı. |
| Gerçek pencere | Geçti | Başlık `Docket - ajan kontrol paneli`; `artifacts/app-window-docket.png`. |

## Bağımsız kod incelemesi

- **Önemli bulgu düzeltildi:** yüksek ana ekran/kısa ikinci ekran durumunda pencereyi ana ekran yüksekliğine göre büyütüp bulunduğu ekranda ortalama hatası. Boyut hesabı artık ortalamanın kullandığı mevcut monitörü seçiyor; mevcut monitör bilinmiyorsa ana monitöre dönüyor. `geometry.rs` içinde kısa mevcut ekran, ana ekran yedeği ve alt yükseklik sınırı için üç regresyon testi eklendi; C++ kurulumu sonrasında üçü de çalıştırılıp geçti.
- **Küçük bulgu ertelendi:** `state.rs` test adları odak kaybını ima ediyor, testler yalnızca saklanan sabitleme durumunu kontrol ediyor. Gerçek odak kaybı davranışı aşağıdaki masaüstü kabulüne bırakıldı; bu testler onun kanıtı olarak sunulmuyor.
- **Kapsam kararları:** sağlayıcılar, tercih kalıcılığı ve gerçek ajan işlemleri sonraki iş paketleri. Eski tasarımın tipografisini yeniden tasarlamak bu teslimde yapılmadı. Yerel derleme, tepsi ve Wayland davranışı statik incelemeyle doğrulanmış sayılmıyor.
- Yayın kararı: kaynak kod ve Windows release `.exe` hazır; kullanıcı tepsiden pencere açılmasını ve saydam görünümü doğruladı. Tam masaüstü kabulü, NSIS kurulum testi ve Linux doğrulaması bekleniyor. 1. iş paketinin tüm teslim ölçütleri henüz tamamlanmadı.

## Gerçek masaüstü kabulü — henüz yapılmadı

Her testte işletim sistemi, masaüstü sürümü, ölçek, paket sürümü ve gözlenen sonucu kaydedin. “Derlendi” ile “çalıştı” aynı sonuç değildir.

| Hedef | Sürüm / oturum | Sonuç |
|---|---|---|
| Windows 11 x64 | %100 / %150, WebView2 | Bekliyor |
| Ubuntu 24.04 GNOME Wayland | Gösterge var ve yok | Bekliyor |
| KDE Plasma Wayland | Masaüstü sürümü kaydedilecek | Bekliyor |
| Linux X11 | Dağıtım/masaüstü kaydedilecek | Bekliyor |
| Debian 13, güncel Linux Mint ve Pop!_OS | `.deb`, kurulum ve başlatıcı | Bekliyor |
| Güncel Fedora | `.rpm`, GNOME Wayland ve tepsi yokken geri açma | Bekliyor |
| Güncel Arch, Manjaro ve openSUSE Tumbleweed | AppImage, açılış ve ikinci çalıştırma | Bekliyor |

Her hedefte:

- [ ] Uygulamayı paketten kur, uygulama menüsünden aç; tek panel görünür.
- [ ] Sabitle kapalıyken başka uygulamaya geç: panel gizlenir.
- [ ] Sabitle açıkken başka uygulamaya geç: panel açık kalır; sürekli üstte değildir.
- [ ] Çerçevesiz pencerede Alt+F4 paneli gizler; süreç çalışmaya devam eder.
- [ ] Tepsi menüsündeki “Widget’ı aç” gizli ve minimize paneli geri getirir.
- [ ] Windows'ta sol tepsi tıklaması paneli açar; sağ tık menüyü açar.
- [ ] Göstergeyi gizle veya tepsi uzantısı olmayan GNOME oturumunu kullan; başlatıcıdan uygulamayı ikinci kez aç: mevcut panel görünür, ikinci uygulama örneği oluşmaz.
- [ ] Sabit panel ikinci monitördeyken monitörü çıkar; başlatıcıdan yeniden aç: görünür ekrana gelir. Wayland konumlandırmayı yönetiyorsa görünürlük/klavye erişimini kaydet.
- [ ] Ana ekran yüksek, ikinci ekran kısa/ölçekli olsun. Paneli ikinci ekrana taşı ve yeniden aç: yükseklik bulunduğu ekranın mantıksal yüksekliğine uyar; başlık çubuğu ve alt kenar ekran içinde kalır.
- [ ] Pencereyi kısa ekranda ve 400–420 px aralığında kullan; yatay taşma yok, karar alanına dikey kaydırmayla erişilir.
- [ ] Tab/Enter, görünür odak ve Escape sırasını dene; Türkçe etiketler doğru.
- [ ] Ayarlar → Gizle / Çıkış ve tepsi → Gizle / Çıkış ayrı davranır. Çıkıştan sonra süreç ve tepsi kaybolur; yeniden başlatılabilir.
- [ ] Kurulum, yeniden kurulum/güncelleme ve kaldırma temiz kullanıcı profilinde geçer.

## Veri bağlantısına geçiş kapısı

Windows ve en az bir gerçek Linux Wayland oturumundaki pencere kabulü kayda geçmeden 2. iş paketine geçilmez. Bu teslim gerçek kota/oturum, kimlik bilgisi, izin veya compact entegrasyonu içermez.
