# PadMouse

Xbox kontrolcüsünü fareye, ses kumandasına ve ekran klavyesine çeviren küçük, hızlı bir Windows uygulaması.
Rust ile yazıldı; ~470 KB, yaklaşık 15 MB RAM. Görev çubuğunda simgesi olur, oyunlara karışmaz.

*English: PadMouse turns an Xbox controller into a mouse, volume remote and on-screen keyboard for Windows. See [English](#english) below.*

## Kurulum

```powershell
winget install sedatates.PadMouse
```

ya da [Releases](https://github.com/sedatates/padmouse/releases) sayfasından `PadMouse-Setup-x.y.z.exe` dosyasını indirip çalıştır.
Yönetici izni gerekmez; kullanıcı klasörüne kurulur, Başlat menüsüne eklenir. Kurulumda "Windows açılınca başlat" seçilebilir.

> Kurulum dosyası dijital olarak imzalı olmadığı için Windows SmartScreen "Bilinmeyen yayımcı" uyarısı gösterebilir: **Ek bilgi → Yine de çalıştır**.

## Açma / kapama

| Kombinasyon | İşlev |
|---|---|
| **X + Menü (☰)** | Fare modunu açar/kapatır (titreşim + ekranda bildirim) |
| L3 + R3 (iki çubuğa birden bas) | Aynısı, yedek kombinasyon |
| Görev çubuğundaki simgeye tıkla | Aynısı |
| **Back basılı tut** | Tuş rehberini aç / kapat |
| **Menü basılı tut** | Ayarları aç / kapat |
| **Back + Menü, 1.5 sn basılı** | Programı kapatır |

## Fare modunda tuşlar

| Tuş | İşlev |
|---|---|
| Sol çubuk | İmleç |
| Sağ çubuk | Kaydırma (dikey + yatay, pürüzsüz) |
| A | Sol tık (basılı tutunca sürükler) |
| B | Sağ tık |
| Y | Orta tık |
| **RT** | **Sesi aç**: ne kadar bastırırsan o kadar hızlı |
| **LT** | **Sesi kıs** |
| RB (basılı) | Hızlı imleç |
| LB (basılı) | Hassas imleç |
| Back | Sesi kapat / aç |
| Menü | Oynat / duraklat |
| X | Ekran klavyesini aç / kapat |
| D-pad | Yön tuşları |

Fare modu kapalıyken kontrolcü oyunlarda normal çalışır, PadMouse hiçbir şeye karışmaz.

## Ekran klavyesi

X ile açılır. Odağı çalmaz, yazdığın harfler o an açık olan pencereye gider. Türkçe Q düzeni, semboller için ayrı sayfa. Fareyle tuşlara tıklanarak da kullanılabilir.

| Tuş | İşlev |
|---|---|
| D-pad | Tuş seç |
| A | Seçili tuşu yaz |
| B | Sil (basılı tutunca sürekli) |
| Y | Boşluk |
| Menü | Enter |
| LB | Büyük harf (iki kez: hepsi büyük) |
| RB | Semboller / harfler |
| X | Klavyeyi kapat |

## Ses göstergesi

Ses doğrudan Windows'un ses sistemi üzerinden (varsayılan hoparlör/kulaklık) ayarlanır; ekranın sağında PadMouse'un kendi dikey göstergesi çıkar. Sessizdeyken gri olur. Ayarlardan Windows'un kendi göstergesine dönülebilir.

## Kontrolcü pili

Pil durumu tuş rehberinin ve ayarların sağ üstünde, fare modu açılıp kapanınca bildirimde ve görev çubuğu simgesinin ipucunda görünür.
Bluetooth ile bağlı kontrolcülerde gerçek yüzde (Windows'un Bluetooth ayarlarında gösterdiği değer), USB ya da Xbox kablosuz adaptörde Boş / Az / Orta / Dolu ya da Kablolu yazar.
Pil %20'nin, sonra %7'nin altına inince bir kez uyarı çıkar.

## Ayarlar

**Menü'yü basılı tut** ya da görev çubuğu simgesine sağ tıkla → **Ayarlar**. D-pad ile seç ve değiştir, A ile aç/kapat, B ile kapat; fareyle de kullanılır. Değişiklikler anında kaydedilir ve uygulanır:

- İmleç hızı, ivme, ölü bölge · kaydırma hızı, pürüzsüz kaydırma
- Ses adımı, PadMouse ses göstergesi, ses titreşimi
- Tema (otomatik / koyu / açık), arayüz boyutu, bildirimler
- Titreşim, açılışta fare modu açık, Windows açılınca başlat

Daha ince ayarlar (tetik eşiği, turbo/hassas çarpanları, kaydırma ölü bölgesi) `padmouse.ini` dosyasında: sağ tık → **Ayar dosyasını aç**. Dosya kaydedildiği anda uygulanır.

## Görev çubuğu simgesi

- Yeşil: fare modu açık. Gri: beklemede. Soluk: kontrolcü bağlı değil.
- **Sol tık:** fare modunu aç/kapat.
- **Sağ tık:** Fare modu · Ayarlar · Tuş rehberi · Ayar dosyasını aç · Windows açılınca başlat · Çıkış.

## Tasarım

Arayüz, en çok kazanan kumanda ve ses uygulamaları incelenerek şu kurallarla yapıldı:

- **Tek vurgu rengi:** Xbox yeşili; yalnızca "açık" durumu, seçili öğe ve ses dolgusu. A/B/X/Y renkleri kontrolcünün kendi renkleri.
- **Tema:** varsayılan koyu; otomatik seçilirse Windows temasına uyar.
- **Şekil:** kartlar 20, tuşlar 10 köşeli; bildirim ve ses göstergesi hap, Xbox tuşları daire. Boşluklar 4'ün katı.
- **Yazı:** Segoe UI Variable, 12 / 14 / 16 / 20 / 28 ölçeği.
- **Sade:** renk geçişi ve parlama yok; gölge yalnızca kartın yüksekliği için.
- **Hareket:** pencereler kısa bir yükselişle belirir, daha hızlı iner; ses göstergesi yalnızca solar. Windows'ta animasyonlar kapalıysa yalnızca solma kalır.
- **Titreşim:** ses değişirken yalnızca %10 eşiklerinde ve 0 / 100'e varınca tık.

## Derleme

Gerekenler: [Rust](https://rustup.rs) ve kurulum dosyası için [Inno Setup 6](https://jrsoftware.org/isinfo.php) (`winget install JRSoftware.InnoSetup`).

```powershell
.\build.ps1 -Version 1.0.0
```

Çıktılar `dist\` klasörüne gelir: `PadMouse.exe` (tek dosya, kurulumsuz da çalışır) ve `PadMouse-Setup-1.0.0.exe`.

## English

PadMouse is a tiny (~470 KB) Windows tray app written in Rust that turns an Xbox controller into:

- **a mouse** — left stick moves the cursor, right stick scrolls, A/B/Y click; RB/LB for fast/precise cursor;
- **a volume remote** — RT/LT raise/lower volume (pressure-sensitive) with its own on-screen indicator, Back mutes, Menu plays/pauses;
- **an on-screen keyboard** that works with the D-pad (Turkish Q layout);
- **a battery indicator** for the controller (exact percentage over Bluetooth), with a low-battery warning.

Toggle mouse mode with **X + Menu**. Hold **Back** for the button guide, hold **Menu** for settings. When mouse mode is off, the controller works normally in games. The UI is in Turkish.

Install: `winget install sedatates.PadMouse` or grab the installer from Releases. No admin rights needed.

## Lisans

[MIT](LICENSE)
