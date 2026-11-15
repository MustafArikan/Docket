# Docket | Windows ve Linux widget geliştirme planı

**Hedef** — Birden çok kodlama ajanıyla çalışırken üç soruyu tek bakışta cevaplamak: Abonelikten ne kadar kaldı? Hangi oturumun bağlamı doluyor? Hangi oturum benden karar bekliyor?

**İlk sürüm önerisi** — Mevcut Türkçe tasarımı kullanan, sistem tepsisinden açılan ve masaüstünde açık kalabilen bağımsız bir panel. “Sabitle”, odağı başka uygulamaya verince panelin görünür kalması anlamına gelir. Her zaman diğer pencerelerin üstünde tutma ayrı bir özelliktir ve yalnızca doğrulanan ortamlarda sunulur. Windows Widgets panosuna, KDE’ye veya GNOME’a özel eklentiler sonraki bir ürün kararıdır. Docket ürün adıdır.

## 1. Başlangıç noktası

| Eldeki dosya | Üretime taşınacak bölüm | Yapılacak değişiklik |
|---|---|---|
| `PRODUCT.md` | Kota → token etkinliği → oturumlar → bekleyen kararlar sırası | Windows hedefini Linux davranışları ve destek matrisiyle genişlet. |
| `index.html`, `styles.css` | 416 CSS piksel genişlik, Türkçe etiketler, grafik, oturum menüleri, klavye odağı | `?embed=1` görünümünü ürün penceresinin temeli yap. Tanıtım panosunu demo girişinde tut. |
| `app.js` | Aralık seçimi, grafik aç/kapat, menüler ve ayarlar | Sabit örnekleri ve zamanlayıcıyla üretilen başarıları demo verisine taşı. Üretim arayüzünü arka uçtan gelen duruma bağla. |
| `verify.mjs`, `shoot.mjs`, dört PNG | Grafik, menü, compact ve görünüm için karşılaştırma örnekleri | Kullanıcı adı, Chrome yolu, sabit port ve çıktı dizinini taşınabilir yap. Raporlanan kritik değerleri geçer/kalır testlerine çevir. |

## 2. Mimari kararı

**Öneri: Tauri 2 + mevcut HTML/CSS/JavaScript + Rust.** İlk sürümün işi küçük bir pencereyi yönetmek, yerel kaynakları okumak ve kullanıcının seçtiği işlemi doğru oturuma iletmek. Tauri ile bugünkü arayüz korunabilir. Electron da aynı arayüzü taşıyabilir ve Chromium sürümünü sabitler, ancak her kurulum kendi tarayıcı çalışma ortamını taşır. Tauri tercihinin doğrulama maliyeti, Windows ve Linux web görünümlerinin ikisinde de tasarımı test etmektir.

| Önerilen dosya veya alan | Sorumluluk |
|---|---|
| `ui/index.html`, `ui/styles.css`, `ui/app.js` | Görüntüleme, klavye etkileşimi, kullanıcı niyeti. Yerel veriyi metin olarak işle. |
| `src-tauri/src/widget.rs` | Tek örnek, göster/gizle, sabitleme, tepsi menüsü, uygulama başlatıcısından tekrar açma. |
| `src-tauri/src/state.rs` | Kota pencereleri, oturumlar, token dilimleri, bekleyen kararlar, kaynak durumu ve güncellenme zamanı. |
| `src-tauri/src/providers/{codex,opencode}.rs` | Sağlayıcının sürümünü ve desteklediği alanları algılama, ham veriyi ortak modele çevirme. |
| `src-tauri/src/commands.rs` | `get_snapshot`, `refresh`, `set_pinned`, `respond_permission`, `compact_session`. Her işlemde hedef ve yetenek kontrolü. |
| `tests/fixtures/`, `tests/ui/` | Kimlik bilgisi içermeyen örnek kayıtlar ve hesap gerektirmeyen regresyon testleri. |

Rust tarafı yerel yolları ve bağlantıları yönetir. Arayüz ilk açılışta tek bir durum görüntüsü alır; sonraki değişiklikleri olaylarla işler. Kaynak hatası yalnızca ilgili sağlayıcının satırını etkiler. Kullanıcı tercihleri işletim sisteminin uygulama ayar dizininde tutulur. İlk sürümde ayrı bir sunucu kurulumu gerekmez; canlı OpenCode işlevleri kullanıcının çalışan yerel OpenCode sunucusuna bağlıdır.

## 3. İlk sürümde sağlayıcı kapsamı

| Kaynak | Widget’ta gösterilecek | Kullanılabilir işlem ve sınırı |
|---|---|---|
| Codex | Desteklenen hesapta kalan kota ve yenilenme zamanı; okunabilen oturumlardan bağlam ve token etkinliği | İlk sürümde salt okunur. Docket’in yönetmediği Codex Desktop oturumları için onay ve compact kapalı. |
| OpenCode | Yerel sunucudaki oturumlar, durum, bekleyen izinler, kaynağın bildirdiği tokenlar ve bağlam | Sürümün desteklediği kapsamda bir kez izin ver, kalıcı izin ver, reddet ve oturumu özetle (compact). Ürün notuna göre bu hesapta abonelik kotası yok; kartta “Kota bilgisi yok” görünür. |
| Claude ve Gemini | Bağlantı ve adaptör durumu | Sonraki sürümde, desteklenen veri kaynağı doğrulandıkça etkinleştir. Mevcut kimlik bilgisi tek başına çalışan entegrasyon sayılmaz. |
| Caveman | Sonraki sürümde, kaynak sağlarsa istek ve tasarruf istatistikleri | Tasarruf miktarı ile kalan karar hakkı ayrı ölçümlerdir. Mockup’taki “25k karar” canlı değere taşınmaz. |

## 4. Uygulama sırası ve teslim ölçütleri

| Sıra | İş paketi | Bittiğini nasıl anlarız? |
|---|---|---|
| 1 | **İki sistemde çalışan pencere.** Tauri projesinde 416 px paneli paketle. Windows’ta tepsi tıklaması; Linux’ta tepsi menüsünde “Widget’ı aç” ve uygulamalar menüsünden açma. Sabitle, gizle ve çıkış davranışlarını bağla. | Windows 11 ve bir Linux Wayland oturumunda kurulu uygulama açılır. Sabit panel odak kaybında kalır, serbest panel gizlenir. Tepsi görünmediğinde başlatıcı aynı paneli yeniden açar. |
| 2 | **Demo ve canlı durum.** Sabit kota, grafik, oturum ve kararları ayrı demo kaynağına taşı. Canlı ekranda bilinmiyor, bağlı değil, güncel ve son bilinen durumlarını ayır. Grafik ve sabitleme tercihlerini sakla. | Hiçbir ajan kurulu olmayan makinede canlı ekran uydurma yüzde göstermez. Demo açıldığında örnek etiketi görünür. Yeniden başlatmada tercihler korunur. |
| 3 | **Codex kotası.** Kurulu CLI sürümünde app-server protokolünü doğrula. `account/rateLimits/read` ve destekleniyorsa güncelleme bildirimini kullan. Kalan yüzdeyi geçerli ölçümde `100 − usedPercent` olarak hesapla. Pencere sürelerini yanıttan al. | Kullanım %38 ise %62 kaldı görünür. Geçerli %0 kalan ile eksik veri ayrılır. İkinci pencere eksikse haftalık değer türetilmez. Oturum açılamazsa diğer sağlayıcılar çalışır. |
| 4 | **Gerçek oturumlar ve token grafiği.** Codex kayıtlarını yapılandırılmış kullanıcı dizininden artımlı oku. OpenCode sunucu adresini ayarlardan al, kurulu sürümün şemasını kontrol et ve oturumları eşitle. Kimlikte sağlayıcı, sunucu/proje ve oturum bilgisini koru. | İki projedeki aynı adlı oturum ayrı satırdır. Aynı olay yeniden okunduğunda toplam artmaz. 24 saat, 7 gün ve 30 gün görünümü, kontrol verisindeki toplamları verir. |
| 5 | **OpenCode kararları.** Kartta oturum, tam komut ve çalışma dizinini; compact kartında eşik ve güncel doluluğu göster. İzin cevabını sağlayıcının bekleyen istek kimliğine bağla. Sabit yüzde düşüşünü kaldır. | Zararsız bir deneme isteği için üç izin seçeneği ayrı ayrı doğrulanır. Çift tıklama tek istek üretir. Başka istemcide kapanmış istekte liste yenilenir. Compact sonrasında kart gerçek sonucu bekler; yeni doluluk bilinmiyorsa açıkça belirtir. |
| 6 | **Paketler ve sürüm testi.** Windows için NSIS `.exe`, Ubuntu için `.deb` üret. Her paketi kendi işletim sisteminde derle. Kurulum, açılış, çıkış, güncelleme ve kaldırmayı temiz kullanıcı profillerinde dene. | Aşağıdaki matris gerçek masaüstü oturumlarında geçer. Aynı görsel referanslar ve anonim veri örnekleriyle iki platformda da temel akış tamamlanır. |

**İlk geliştirme oturumunun çıktısı:** Yalnızca 1. iş paketini tamamla. Linux tarafında simge gizliyken ve ikinci kez başlatıldığında pencerenin erişilebilirliğini göster. Bu deneme geçince aynı kabuğa veri bağlamaya başla.

## 5. Verinin ve işlemlerin doğruluğu

- **Token muhasebesi.** Bazı kaynaklar cache’i girişin, reasoning’i çıkışın içinde sayabilir. Adaptör her alanın anlamını fixture ile doğrular ve grafikte birbirini dışlayan dilimler üretir. Cache’i açmak kaynaktaki toplam tüketimi artırmaz. Bilinmeyen ayrıntılar tahmin edilmez. 24 saat görünümüne yalnız günlük toplam dönen bir kaynaktan saatlik seri üretilmez.
- **Yenileme ve kesinti.** Panel açılışında son görüntüyü ve zamanını göster; arka planda yenile. OpenCode olay akışı kopunca gecikmeyi artırarak yeniden bağlan ve bekleyen istekleri sunucuyla tekrar eşitle. Donmuş veri “son güncelleme” etiketi taşır.
- **İzin ve compact.** İşlem anında isteğin hâlâ beklediğini ve hedef oturumun eşleştiğini doğrula. “Her zaman” seçeneğinde sağlayıcının uygulayacağı kapsam görünür olmalı. Gönderim sonrası bağlantı kesilirse sonucu sorgula; yazma isteğini körlemesine tekrarlama. “Compact’ı ertele” yerel hatırlatmayı kapatır. “Durdur” ancak adaptör ve hedef aktif işlem doğrulanırsa sonraki sürümde açılır.
- **Yerel erişim.** Sunucu adresini tek bir Windows portuna sabitleme. İlk sürümde loopback bağlantısı kullan. Parolayı işletim sisteminin kimlik kasasında tut veya oturumluk iste. Codex oturum açma işini kendi istemcisine bırak. Komut metnini panelde görüntüle; widget’ın görevi OpenCode’a karar kimliğiyle cevap iletmektir. Normal günlüklerde parola, komut içeriği ve konuşma tutma.

## 6. Platform ve yayın doğrulaması

| Hedef | Özellikle denenecek davranış |
|---|---|
| Windows 11 x64 | Tepsi simgesi, görev çubuğu konumu, %100 ve %150 ölçek, ikinci monitör çıkarılınca erişilebilir pencere, WebView2 kurulumu. |
| Ubuntu 24.04 LTS x64 / GNOME Wayland | Tepsi göstergesi varken menüden ve gösterge yokken uygulama başlatıcısından erişim. Yerleşimi masaüstü yönetiyorsa açılan panel görünür ve klavyeyle kullanılabilir kalmalı. |
| KDE Plasma / Wayland ve bir Linux X11 oturumu | Tepsi menüsü, sabitleme, odak kaybı ve pencere kapandıktan sonra tekrar açma. Dağıtım ve masaüstü sürümünü test kaydına yaz; yayın notunda denenen hedefleri belirt. |
| Tüm hedefler | Kısa ekranda dikey kaydırma, 400–420 px genişlikte yatay taşma olmaması, Türkçe karakterler, Tab/Enter/Escape kullanımı, görünür odak, azaltılmış hareket, metinde 4,5:1 ve büyük veride 3:1 kontrast. |

**CI ve yayın kapısı.** Önerilen komutlar: `npm test` arayüz ve veri örnekleri, `cargo test --manifest-path src-tauri/Cargo.toml` çekirdek ve adaptörler, `npm run tauri build` hedef platform paketi. Bu komutlar proje kurulurken tanımlanacak. Masaüstü testinde gerçek tepsi ve pencere yöneticisi kullanılacak. Üretim sürümü için en az bir gerçek Codex kota okuması ve izole bir OpenCode oturumunda gerçek izin/compact turu kayda geçmeli.

## Teknik dayanaklar

- [Tauri sistem tepsisi ve Linux olay kısıtları](https://v2.tauri.app/learn/system-tray/)
- [Tauri platform paketleri](https://v2.tauri.app/distribute/)
- [Codex App Server ve hesap kota pencereleri](https://developers.openai.com/codex/app-server/)
- [OpenCode v1 yerel sunucu, OpenAPI, izin ve oturum özeti](https://opencode.ai/v1/docs/server/). Üretimde kurulu sunucunun sunduğu şema esas alınacak.

**Planın doğrulama sınırı.** Kaynak klasörü ve teknik belgeler incelendi. Makinedeki ajan hesaplarına erişim, canlı veri doğrulaması, paket derleme ve iki işletim sistemindeki masaüstü testleri uygulama aşamasının teslimleridir.
