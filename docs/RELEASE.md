# Velox Release Süreci

## Gereksinimler (bir kez)

1. **İmzalama anahtarı** (varsa `~/.tauri/velox.key`):
   ```bash
   npm run tauri signer generate -- -w $HOME/.tauri/velox.key
   ```
   Public anahtar `src-tauri/tauri.conf.json` → `plugins.updater.pubkey` alanına yazılır.

2. **GitHub Secrets** (repo → Settings → Secrets and variables → Actions):
   | Secret | Değer |
   |---|---|
   | `TAURI_SIGNING_PRIVATE_KEY` | `~/.tauri/velox.key` dosyasının içeriği |
   | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Anahtarın şifresi |

## Release

1. Sürümü artır: `src-tauri/tauri.conf.json` içindeki `version` (ve istersen `package.json`).
2. Commit'le ve tag at:
   ```bash
   git add -A && git commit -m "Release v0.1.1"
   git tag v0.1.1
   git push origin main --tags
   ```
3. GitHub Actions'taki **Build Velox** iş akışı üç platformda imzalı kurulumları ve `latest.json` dosyasını üretir.
4. Oluşan **draft release'i publish et** - draft veya prerelease ise updater göremez.
5. Uygulama içindeki güncelleme kontrolü şu adresten okur:
   `https://github.com/Kocacigimm/Velox/releases/latest/download/latest.json`

## Yerel imzalı build

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$env:USERPROFILE\.tauri\velox.key" -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "anahtar-şifren"
npm run tauri build
```

İmzalama olmadan yalnızca derlemeyi doğrulamak için:

```powershell
npm.cmd run tauri build -- --config '{\"bundle\":{\"createUpdaterArtifacts\":false}}'
```
