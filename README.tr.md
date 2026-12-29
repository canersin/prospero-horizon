# Prospero Horizon

[English](README.md) · **Türkçe**

Rust ile yazılmış açık kaynaklı Minecraft: Java Edition 26.4.1 istemcisi [Horizon](https://github.com/horizon-rust/horizon)'un,
homebrew çalıştıran PlayStation 5 konsolları için resmi olmayan ve ticari amaç gütmeyen portu. Doğrudan konsolda çalışır: Linux ya da
Java gerekmez.

![Prospero Horizon PlayStation 5'te, Hypixel'in SkyWars lobisinde](docs/media/ps5-hypixel.jpg)

*PS5'te, Hypixel'in SkyWars lobisinde.* `v0.1.0-alpha.3` ile **oyunu konsol kendisi indiriyor**: bilgisayarda dosya hazırlamak yok.

> **Resmi bir Minecraft ürünü değildir. Mojang ya da Microsoft tarafından onaylanmamıştır, onlarla bağlantısı yoktur.** Sony
> Interactive Entertainment ve Horizon projesiyle de bağlantısı yoktur. Bu portla ilgili sorunları Horizon'a değil,
> [buraya](https://github.com/canersin/prospero-horizon/issues) yazın.

**Minecraft tek tuşla kurulur.** Minecraft: Java Edition'a sahip Microsoft hesabınızla giriş yapın, *Oyunu indir*'e basın; konsol
dosyaları doğrudan Mojang'ın sunucularından alır. Bu portun paketinde oyunun kodu, görselleri ya da sesleri yoktur, yalnızca oyundan
hesaplanmış sayı ve isim tabloları vardır.

## Gerekenler

- Homebrew çalıştıran bir PS5 ve `/data/homebrew` içindeki oyunları kuran, onlara `/data` erişimi veren bir yükleyici. Port **tek bir
  konsolda, 14.23 sistem yazılımında**, kstuff, ShadowMountPlus ve nexHEN ile denendi. Başkaları da çalışabilir ama henüz deneyen olmadı.
- Konsola dosya kopyalamanın bir yolu: FTP payload'ı ya da web dosya yöneticisi.
- **Minecraft: Java Edition**'a sahip bir Microsoft hesabı ve giriş yapmak için bir telefon ya da bilgisayar.
- Yaklaşık 530 MB indirecek internet bağlantısı ve konsolda yaklaşık 1,5 GB boş yer.

## Kurulum

1. **[`PPSA99364.zip`](https://github.com/canersin/prospero-horizon/releases/download/v0.1.0-alpha.4/PPSA99364.zip) dosyasını indirin** ve açın.
2. İçindeki `PPSA99364` klasörünü konsolda `/data/homebrew/` içine **kopyalayın**: `/data/homebrew/PPSA99364/eboot.bin` yerinde olmalı.
3. Ana ekrandan **Prospero Horizon'u açın** ve **Oyunu indir**'e basın. İlk seferde [giriş yapmanızı](#microsoft-ile-giriş) ister, sonra
   kendiliğinden devam eder.
4. **Oynayın.** Denenen konsolda indirme yaklaşık 3 dakika, dosyaları hazırlama yaklaşık 10 saniye sürdü. Bu yalnızca bir kez yapılır.

Oyunu kapattığınız ya da bağlantı koptuğu için yarım kalan indirme, bir dahaki sefere kaldığı yerden devam eder.

**Güncellemek için** oyunu kapatıp yalnızca `/data/homebrew/PPSA99364` klasörünü değiştirin. Dünyalar, ayarlar ve oyun dosyaları
`/data/horizon` içindedir, yerinde kalır.

**`v0.1.0-alpha.3` ya da daha eski sürümden geçiyorsanız**: oyunun kimliği değişti, bu yüzden yeni sürüm eskisinin yanına kurulur.
Dünyalarınızı, hesaplarınızı ve oyun dosyalarınızı kendisi bulur. Çalıştığını görünce eski `PPSA99264` klasörünü silin; oyun dosyalarını
onun `resources` klasöründe tutuyorsanız önce o klasörü `/data/horizon/resources` olarak taşıyın.

<details>
<summary>Konsolda internet yoksa ya da oyun dosyalarını zaten kopyaladıysanız</summary>

Bilgisayarda hazırlanmış dosyalar çalışmaya devam eder; dosyaları `/data/horizon/resources` içinde duranların yeniden indirmesi gerekmez.
Hazırlamak için:

1. [playhorizon.dev](https://playhorizon.dev) adresinden Horizon launcher'ı kurun, giriş yapın ve Minecraft **26.4.1** için en yeni
   sürümünü bir kez başlatın.
2. Launcher'ın `versions` klasörünü açın: Windows'ta `%APPDATA%\horizon-launcher\versions`, macOS'ta
   `~/Library/Application Support/horizon-launcher/versions`, Linux'ta `~/.local/share/horizon-launcher/versions`. En yeni sürümün
   klasöründe önce `.local`, sonra `horizon-client` klasörüne girin.
3. Oradaki `26.4.1` klasörünü konsolda `/data/horizon/` içine kopyalayın ve **adını `resources` yapın**:
   `/data/horizon/resources/horizon-resources.json` yerinde olmalı. İçindeki `horizon-prepare.json` dosyasında `"output_version": 6` yazmalı.

Yaklaşık 29.000 küçük dosya olduğu için bu, indirmekten çok daha uzun sürer. Dosyaları kimseyle paylaşmayın, onlar Mojang'ındır.

</details>

## Açılmıyorsa

- **İndirme durursa**: nedenini launcher yazar. Bağlantıyı ve boş yeri kontrol edip yeniden *Oyunu indir*'e basın.
- **Kapanıyorsa**: nedeni `/data/horizon/title.log` dosyasının sonundadır. Oyunun kendi kaydı `/data/horizon/logs/latest.log`.
- **Başlatılamıyor diyorsa**: homebrew yükleyicinizi yeniden çalıştırıp tekrar açın.

Sorun bildirmek için sistem yazılımı sürümünüz, yükleyiciniz ve `title.log` ile bir
[issue](https://github.com/canersin/prospero-horizon/issues) açın. **`/data/horizon/accounts` içindeki hiçbir şeyi paylaşmayın**: orada
hesabınıza giriş anahtarları durur.

## Çalışanlar

- Oyunu konsolda indirip hazırlama
- Tek oyunculu dünyalar, konsolun ekran kartında Vulkan ile 4K
- Ses: televizyonda ve kola takılan kulaklıkta
- DualSense, USB kablosuyla Xbox kolu, USB klavye ve fare
- Bölünmüş ekran: dünyaya girin, ikinci kolda bir tuşa basın. Her oyuncuya ayrı bir konsol kullanıcısı gerekir
- Kolla kullanılan animasyonlu launcher: oyuncu profilleri, dünyalar ve skinler
- Hareketli ve hafif titreşimli ekran klavyesi; ikisi de kol ayarlarından kapatılabilir
- Launcher'dan bulunup açılan kaynak paketleri, shader paketleri ve Horizon'un WebAssembly modları
- Microsoft ile giriş
- Online moddaki sunucularda çok oyunculu oyun; hypixel.net'te denendi. Bu resmi istemci değildir ve bir sunucu buna izin vermeyebilir:
  sunucunun kurallarına uyun, sorumluluk size aittir

## Henüz çalışmayanlar

- Native ve Java modları, uyarlanabilir tetikler, kablosuz Xbox kolları.

## Microsoft ile giriş

Launcher bir kod gösterir. Telefonda ya da bilgisayarda [microsoft.com/link](https://www.microsoft.com/link) adresini açın (QR kod da
oraya götürür), kodu yazın ve Minecraft: Java Edition'a sahip hesapla giriş yapın. Şifreniz yalnızca Microsoft'un sitesine yazılır.

Sayfa *"We're unable to complete your request … first party application"* derse `v0.1.0-alpha.1` sürümünün QR kodunu taratmışsınızdır.
Adresi elle açın ya da yeni sürüme geçin.

Kaynak kodu, derleme, lisanslar ve teşekkürler [İngilizce sayfada](README.md#source-and-building).

Minecraft, Microsoft Corporation'ın; PlayStation, Sony Interactive Entertainment Inc.'in ticari markasıdır.
