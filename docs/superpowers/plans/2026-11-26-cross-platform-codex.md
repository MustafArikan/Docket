# Docket çoklu platform ve canlı Codex verisi planı

**Hedef.** Tauri 2, Rust ve mevcut HTML/CSS/JS ile çalışan kompakt bir Docket paneli. İlk canlı veri kapsamı Codex kotası ve son 24 saatin saatlik token kullanımı. Mevcut Windows ve Linux hedeflerine macOS eklenir.

## 1. Platform kabuğu

- [x] Windows 11, Ubuntu GNOME Wayland ve macOS için mevcut Tauri yapılandırmasını, paketleme bağımlılıklarını ve CI adımlarını incele.
- [ ] Her hedefte paneli kur, tepsiden aç, gizle, ikinci çalıştırmayla geri çağır ve çık. Tepsi yokken başlatıcı yolunu dene.
- [ ] Ölçek, kısa ekran ve monitör çıkarma senaryolarında panel erişilebilirliğini doğrula. İşletim sisteminin pencere konumu üzerindeki kısıtlarını kaydet.
- [ ] İşletim sistemi başına paket üretimini ve gerçek masaüstü kabulünü ayrı kaydet.

## 2. Salt okunur canlı Codex verisi

- [x] Kurulu Codex sürümünde `account/rateLimits/read` yanıtını ve oturum kayıtlarındaki kullanım şemasını doğrula. Yalnız anonim örneklerle çalış.
- [x] Kotayı sağlayıcının pencere süresi ve kullanılan yüzdesiyle göster. Eksik pencereyi ve geçerli sıfır değerini ayırt et.
- [x] Saatlik geçmişi zaman damgalı kullanım kayıtlarından üret. Kümülatif sayaçları iki kez toplama. Eksik geçmişi sıfır kullanım olarak çizme.
- [x] Aynı veri okumasını ilk açılış, manuel yenileme ve 60 saniyelik otomatik yenilemeye bağla. Erişim hatasını ve son geçerli okuma zamanını göster.
- [x] Kayıt kesintisi, yeniden okuma, gün sınırı ve sağlayıcı yokluğu için testler ekle. Oturum metinlerini ve kimlik bilgilerini Docket verisine alma.

## 3. Panel

- [x] OpenWidget’in kompakt bölüm düzenini referans alarak mevcut Docket kartlarını düzenle. Kota ve saatlik grafik öncelikli olsun.
- [x] Canlı, veri yok ve eski veri durumlarını panelde ayırt et. Yerel ekran görüntülerini kısa pencere, klavye ve görünüm tercihleriyle birlikte doğrula.
- [x] Mevcut arayüz değişiklikleriyle entegrasyonu yönet. İşletim sistemine özgü kabuk değişikliklerini ortak veri kodundan ayrı tut.

## Görev dağılımı

İlk turda platform ve veri kaynakları bağımsız incelenir. Ardından platform/CI, Rust veri okuması ve panel işleri farklı dosya sahipleriyle yürütülür. Ana ajan veri arayüzünü ve entegrasyonu yönetir, test sonuçlarını kontrol eder ve gerçek masaüstü kabulü eksik olan platformları işaretler.

## OpenWidget referansından uygulanacak davranışlar

- Pencereyi bulunduğu monitörün çalışma alanına göre boyutlandır. Görev çubuğu ve Dock için ayrılan alanı hesaba kat. Geometriyi DPI ölçeğine göre hesapla ve kısa pencerede dikey kaydırmayı koru.
- Gizlenen pencereyi tepsi menüsünden ve uygulamayı tekrar açarak geri getir. macOS Dock geri çağırma olayını destekle. Tepsi kullanılamadığında başlatıcı erişimini koru.
- Kota, token geçmişi, oturumlar ve kararları kompakt bölümler halinde tut. İlk canlı dilimde Codex kota pencereleri ve 24 saatlik kullanım panelin üstünde görünür.
- macOS ilk paketi opak pencere kullanır. Windows ve Linux mevcut Tauri pencere yapılandırmasını temel alır.

## Doğrulama durumu

Chromium testinde gerçek veri sözleşmesi örnek yanıtla doğrulanır. macOS DMG, Windows NSIS ve Ubuntu DEB işleri CI matrisine tanımlanmıştır. Platform başına gerçek paket çıktısı ve kurulu masaüstü testi ayrı kanıt ister. Beş izole Rust veri testi ve on bir pencere durum/geometri testi geçti. Linux Tauri derlemesi eksik sistem geliştirme kütüphanelerinde durdu. Codex CLI protokol başlangıcı doğrulandı. Oturum açılmış hesabın kota yanıtı bu oturumda doğrulanmadı.

## Yerel Codex oturumları ve onaylar

- Yerel oturumları Codex app-server `thread/list` üzerinden salt okunur göster. Oturum metinlerini panel veri sözleşmesine alma.
- Web önizlemesinde örnek akışı koru. Masaüstünde örnek kararlar yerine onay bağlantısının durumunu göster.
- Canlı karar için istek ve cevap aynı app-server bağlantısına ait olmalı. Bağlantı kurulmadan karar düğmesi gösterme. Mevcut oturumun kontrolünü otomatik devralma.
- Oturum listesi ve boş/hata durumlarını Chromium'da, yerel CLI okumasını Fedora üzerinde doğrula.
