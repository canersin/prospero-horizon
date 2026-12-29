# Prospero Horizon

[English](README.md) · **Türkçe**

Rust ile yazılmış açık kaynaklı Minecraft: Java Edition 26.4.1 istemcisi [Horizon](https://github.com/horizon-rust/horizon)'un,
homebrew çalıştıran PlayStation 5 konsolları için resmi olmayan ve ticari amaç gütmeyen portu. Doğrudan konsolda çalışır: Linux ya da
Java gerekmez.

![Prospero Horizon PlayStation 5'te, Hypixel'in SkyWars lobisinde](docs/media/ps5-hypixel.jpg)

*PS5'te, Hypixel'in SkyWars lobisinde.* `v0.1.0-alpha.2` ile **Microsoft girişi ve çok oyunculu oyun çalışıyor**.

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
- Microsoft ile giriş
- Online moddaki sunucularda çok oyunculu oyun; hypixel.net'te denendi. Bu resmi istemci değildir ve bir sunucu buna izin vermeyebilir:
  sunucunun kurallarına uyun, sorumluluk size aittir

## Henüz çalışmayanlar

- **Bölünmüş ekran** yazıldı, konsolda çalıştığı doğrulanmadı. Her oyuncuya ayrı bir konsol kullanıcısı gerekir.
- Native ve Java modları, uyarlanabilir tetikler, kablosuz Xbox kolları.

## Microsoft ile giriş

Launcher bir kod gösterir. Telefonda ya da bilgisayarda [microsoft.com/link](https://www.microsoft.com/link) adresini açın (QR kod da
oraya götürür), kodu yazın ve Minecraft: Java Edition'a sahip hesapla giriş yapın. Şifreniz yalnızca Microsoft'un sitesine yazılır.

Sayfa *"We're unable to complete your request … first party application"* derse `v0.1.0-alpha.1` sürümünün QR kodunu taratmışsınızdır.
Adresi elle açın ya da yeni sürüme geçin.

Kaynak kodu, derleme, lisanslar ve teşekkürler [İngilizce sayfada](README.md#source-and-building).

Minecraft, Microsoft Corporation'ın; PlayStation, Sony Interactive Entertainment Inc.'in ticari markasıdır.
