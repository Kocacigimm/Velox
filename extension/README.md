# Velox Tarayıcı Eklentisi

Velox masaüstü uygulaması açıkken tarayıcı indirmelerini yakalar ve doğrudan Velox motoruna aktarır. Velox kapalıysa indirmeler normal şekilde tarayıcıda devam eder.

Uygulamayla iki yoldan haberleşir:

1. **Native messaging** (önerilen): `velox-native-host` yürütülebilir dosyası tarayıcı tarafından başlatılır ve `com.velox.downloadmanager` adıyla kayıtlıdır. CORS/port sorunlarından etkilenmez.
2. **Yerel HTTP köprüsü** (`127.0.0.1:41920`): native host kurulu değilse otomatik olarak bu yol kullanılır.

## Release paketi ile kurulum

Her sürümün GitHub release sayfasında iki paket bulunur:

- `velox-extension-chrome.zip` (Chrome / Edge / Brave / Opera)
- `velox-extension-firefox.zip` (Firefox)

Paketi indir, bir klasöre çıkar ve aşağıdaki gibi yükle. Uygulama içinden **Ayarlar → Tarayıcı Eklentisi → Eklenti klasörünü aç** düğmesi de kurulum klasöründeki eklenti dosyalarını açar.

## Kurulum (Chrome / Edge / Brave)

1. `chrome://extensions` (Edge'de `edge://extensions`) adresini aç.
2. Sağ üstten **Geliştirici modu**nu aç.
3. **Paketlenmemiş öğe yükle**ye tıklayıp bu `extension/` klasörünü seç.
4. Uzantının kimliği sabittir (manifestteki `key` alanı sayesinde): `lmgihhhpbbkhhclpifbknbddjjeagbfg`

## Kurulum (Firefox)

1. `about:debugging#/runtime/this-firefox` adresini aç.
2. **Geçici Eklenti Yükle** → bu klasördeki `manifest.firefox.json` dosyasını seç.
   (Kalıcı kurulum için `web-ext` ile paketleyip imzalatmak gerekir; uzantı id'si sabittir: `velox@velox.local`.)

## Native host kurulumu

Önce derle:

```bash
cargo build -p velox-native-host --release
```

**Windows (PowerShell):**

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install-native-host.ps1 -ChromeExtensionId <CHROME_UZANTI_ID>
```

**Linux / macOS:**

```bash
./scripts/install-native-host.sh <chrome-extension-id>
```

Betik, tarayıcıların beklediği manifest dosyalarını ve kayıt girdilerini (Windows'ta `HKCU` registry anahtarları, Linux/macOS'ta `NativeMessagingHosts` klasörleri) oluşturur. Firefox manifesti sabit `velox@velox.local` id'siyle, Chrome manifesti sabit `lmgihhhpbbkhhclpifbknbddjjeagbfg` uzantı id'siyle hazırdır.

Alternatif olarak uygulama içinden aynı kayıt yapılabilir: `velox-app.exe --register-native-host` (kaldırmak için `--unregister-native-host`). Windows kurulumcusu bunu otomatik yapar.

## Özellikler
- İndirmeleri otomatik yakalama (popup üzerinden açıp kapatılabilir)
- Bağlantıya/videoya/resme sağ tık → **Velox ile İndir**
- Manuel URL gönderme ve canlı **Bağlı / Velox Kapalı** durumu
