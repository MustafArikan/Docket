# Docket

## Platform ve yığın

Windows 11 x64 ve Linux masaüstü için Tauri 2 + Rust + mevcut HTML/CSS/JavaScript. Başlangıç paneli 416 CSS px. Kaynak mockup'ın Türkçe etiketleri, renkleri ve kota → token etkinliği → oturumlar → kararlar sırası korunur.

## Kullanıcı ve amaç

Birden fazla kodlama ajanıyla çalışan geliştirici; kalan abonelik kotasını, dolan bağlamları ve karar bekleyen oturumları tek panelde görmek ister.

## Kapsam (2026-12-04)

Masaüstü uygulaması canlı veri okur: kurulu ajanların kalan limitleri, saatlik token kullanımı, canlı oturumlar, bağlam yüzdesi, izin istekleri ve compact. Ajan başına veri adaptörü mimarisi kullanılır; resmi olmayan API kazıma ve kimlik bilgisi saklama yoktur. Bilinmeyen değer tahmin edilmez. Tarayıcıdan açılan tanıtım görünümü örnek veri kullanmaya devam eder. Ajan başına neyin desteklendiği README'deki tabloda.

## Pencere davranışı

- Serbest panel gerçek odak kaybında gizlenir; sabit panel açık kalır ve konumu/boyutu kilitlenir. Üstte göster ayrı bir Windows seçeneğidir; açıkken topmost olur ve odak kaybında gizlenmez.
- Pencere kapatma isteği (Alt+F4) ve Gizle paneli saklar; yalnız Çıkış uygulamayı sonlandırır.
- Windows tepsi sol tıklaması paneli açar. Tepsi menüsünde tüm hedeflerde “Widget’ı aç”, “Gizle”, “Çıkış” bulunur.
- Tepsi görünmezse uygulama başlatıcıdan tekrar açılır; tek örnek eklentisi mevcut pencereyi gösterir.
- Native pin/topmost/konum kalıcılığı henüz yok.

## Karar kartları

Her karar kartı üç soruyu yanıtlar: ne isteniyor (komut veya özet isteği), neden isteniyor (`amaç` satırı) ve onaylanırsa ne olacak (alt bağlam satırı). Amaç satırı gizlenmez, kısaltılmaz; eylem düğmeleri başlık satırında durur ve gerekçe metnine yer açar.

## Kullanıcının 14 Kasım ek istekleri

Çerçevesiz saydam pencere; gizli kaydırma çubuğu ile tekerlek/klavye desteği; opak panel ve aydınlık tema seçenekleri; 60 saniyede bir sessiz yenileme ve manuel yenileme düğmesi. Opak/aydınlık görünüm tercihleri WebView verisinde saklanır. Native pin/topmost/konum kalıcılığı sonraki iştir.

## Erişilebilirlik ve doğrulama

400–420 px genişlikte yatay taşma olmamalı; kısa ekranda dikey kaydırma, görünür klavye odağı, Tab/Enter/Escape ve azaltılmış hareket korunmalı. Windows 11, GNOME Wayland, KDE Wayland ve Linux X11 gerçek masaüstü kabulü ayrı ayrı kaydedilir; bir platformun derlenmesi diğerinde çalıştığına kanıt değildir.
