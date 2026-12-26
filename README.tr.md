# Prospero Horizon

[English](README.md) · **Türkçe**

Rust ile yazılmış açık kaynaklı Minecraft: Java Edition 26.4.1 istemcisi [Horizon](https://github.com/horizon-rust/horizon)'un,
homebrew çalıştıran PlayStation 5 konsolları için resmi olmayan ve ticari amaç gütmeyen portu. Doğrudan konsolda çalışır: Linux ya da
Java gerekmez.

> **Resmi bir Minecraft ürünü değildir. Mojang ya da Microsoft tarafından onaylanmamıştır, onlarla bağlantısı yoktur.** Sony
> Interactive Entertainment ve Horizon projesiyle de bağlantısı yoktur. Bu portla ilgili sorunları Horizon'a değil,
> [buraya](https://github.com/canersin/prospero-horizon/issues) yazın.

**İndirilen pakette Minecraft dosyası yoktur.** Bu dosyaları bilgisayarınızda, kendi oyununuzdan bir kez hazırlayıp konsola
kopyalarsınız. Adımlar aşağıda.

## Gerekenler

- Homebrew çalıştıran bir PS5 ve `/data/homebrew` içindeki oyunları kuran, onlara `/data` erişimi veren bir yükleyici. Port **tek bir
  konsolda, 14.23 sistem yazılımında**, kstuff, ShadowMountPlus ve nexHEN ile denendi. Başkaları da çalışabilir ama henüz deneyen olmadı.
- Konsola dosya kopyalamanın bir yolu: FTP payload'ı ya da web dosya yöneticisi.
- Kendi **Minecraft: Java Edition** oyununuz ve Windows, macOS ya da Linux yüklü bir bilgisayar.
- Konsolda yaklaşık 1,5 GB boş yer.

## Kurulum

### 1. Oyun dosyalarını bilgisayarda hazırlayın

1. [playhorizon.dev](https://playhorizon.dev) adresinden Horizon launcher'ı kurun ve Minecraft: Java Edition'a sahip Microsoft
   hesabınızla giriş yapın.
2. Launcher, Minecraft **26.4.1** için en yeni sürümünü kursun. Oyunu bir kez başlatın: ilk açılıştan önce oyun dosyalarını hazırlar.
3. Launcher'ın klasörünü açın:

   | Bilgisayar | Klasör |
   |---|---|
   | Windows | `%APPDATA%\horizon-launcher\versions` (Dosya Gezgini'nin adres çubuğuna yapıştırın) |
   | macOS | `~/Library/Application Support/horizon-launcher/versions` (Finder: Git → Klasöre Git) |
   | Linux | `~/.local/share/horizon-launcher/versions` |

4. En yeni sürümün klasörüne, sonra `.local`, sonra `horizon-client` klasörüne girin. macOS ve Linux'ta `.local` gizlidir: Cmd+Shift+. ya
   da Ctrl+H ile gizli dosyaları gösterin. Size gereken, oradaki **`26.4.1`** klasörüdür.

**Kontrol edin:** `26.4.1` klasöründe `horizon-resources.json` olmalı, `horizon-prepare.json` içinde de `"output_version": 6` yazmalı.
Başka bir sayı yazıyorsa bu sürüm o dosyalarla açılmayabilir.

### 2. Oyunu konsola kopyalayın

1. [Releases](https://github.com/canersin/prospero-horizon/releases) sayfasından `PPSA99264.zip` dosyasını indirip açın.
2. İçindeki `PPSA99264` klasörünü `/data/homebrew/` içine kopyalayın.

### 3. Oyun dosyalarını konsola kopyalayın

`26.4.1` klasörünü `/data/horizon/` içine kopyalayın ve **adını `resources` yapın**. `/data/horizon` yoksa oluşturun.

Sonunda böyle görünmeli:

```text
/data
├── homebrew
│   └── PPSA99264                    ← indirdiğiniz klasör
│       ├── eboot.bin
│       ├── horizon-wasm-std.wasm
│       ├── sce_module
│       └── sce_sys
└── horizon
    └── resources                    ← adı değiştirilmiş "26.4.1" klasörünüz
        ├── horizon-resources.json   ← tam olarak burada olmalı
        ├── assets
        ├── data
        ├── worldgen
        └── …
```

En sık yapılabilecek iki hata: `/data/horizon/resources/26.4.1/…` (bir klasör fazla) ve yarım kalan kopyalama. Yaklaşık 29.000 küçük
dosya olduğu için FTP ile kopyalamak zaman alır.

FTP kullanmadan da olur: klasörü, oyunu konsola kopyalamadan önce `PPSA99264/resources` olarak oyunun içine koyun. Böyle bir kopyayı
kimseyle paylaşmayın, o dosyalar Mojang'ındır.

### 4. Oynayın

Ana ekrandan **Prospero Horizon**'u açın. Kendi launcher'ı bir oyuncu adı sorar ve dünyalarınızı açar. İlk açılış sonrakilerden uzun sürer.

**Güncellemek için** yalnızca `/data/homebrew/PPSA99264` klasörünü değiştirin. Dünyalar, ayarlar ve oyun dosyaları `/data/horizon`
içindedir, yerinde kalır.

## Açılmıyorsa

- **"No game files"**: `/data/horizon/resources/horizon-resources.json` yerinde değil. Yukarıdaki şemayla karşılaştırın.
- **Kapanıyorsa**: nedeni `/data/horizon/title.log` dosyasının sonundadır. Oyunun kendi kaydı `/data/horizon/logs/latest.log`.
- **Başlatılamıyor diyorsa**: homebrew yükleyicinizi yeniden çalıştırıp tekrar açın.

Sorun bildirmek için sistem yazılımı sürümünüz, yükleyiciniz ve `title.log` ile bir
[issue](https://github.com/canersin/prospero-horizon/issues) açın. **`/data/horizon/accounts` içindeki hiçbir şeyi paylaşmayın**: orada
hesabınıza giriş anahtarları durur.

## Çalışanlar

- Tek oyunculu dünyalar, konsolun ekran kartında Vulkan ile 4K
- Ses: televizyonda ve kola takılan kulaklıkta
- DualSense, USB kablosuyla Xbox kolu, USB klavye ve fare
- Kolla kullanılan launcher: oyuncu profilleri, dünyalar ve skinler
- Launcher'dan bulunup açılan kaynak paketleri, shader paketleri ve Horizon'un WebAssembly modları

## Henüz çalışmayanlar

- **Microsoft ile giriş.** Yazıldı ama önce Mojang'ın bu portun uygulamasını onaylaması gerekiyor. O zamana kadar son adımda reddedilir:
  oyun çevrimdışı oynanır, online moddaki sunuculara girilemez.
- **Offline moddaki sunuculara** adres yazılarak girilebilir, ama konsolda henüz deneyen olmadı.
- **Bölünmüş ekran** yazıldı, konsolda çalıştığı doğrulanmadı. Her oyuncuya ayrı bir konsol kullanıcısı gerekir.
- Native ve Java modları, uyarlanabilir tetikler, kablosuz Xbox kolları.

Kaynak kodu, derleme, lisanslar ve teşekkürler [İngilizce sayfada](README.md#source-and-building).

Minecraft, Microsoft Corporation'ın; PlayStation, Sony Interactive Entertainment Inc.'in ticari markasıdır.
