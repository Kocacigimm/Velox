# Velox

Çapraz platform (Windows, macOS, Linux) çok parçalı indirme yöneticisi. **Rust + Tauri v2 + React/TypeScript** ile geliştirilmiştir.

## Mimari

- `crates/velox-core/`: Saf Rust indirme motoru (`tokio`, `reqwest`, `rusqlite` bundled).
  - HTTP `HEAD` ve `Range: bytes=0-0` fallback ön kontrol (probe)
  - Çok parçalı paralel indirme (1–32 bağlantı) ve `.velox.part` dosya birleştirme
  - Duraklat / Devam et (SQLite ile çökme sonrası kurtarma)
  - Exponential backoff yeniden deneme ve token-bucket genel hız sınırlayıcı
  - Kuyruk yönetimi ve uzantıya göre otomatik kategori klasörleme
- `src-tauri/`: Tauri v2 masaüstü kabuğu, IPC komutları, sistem tepsisi ve olay köprüsü.
- `src/`: React 19 + TypeScript + Tailwind CSS v4 arayüzü (parça bazlı ilerleme görselleştirici, canlı hız grafiği, açık/koyu tema, pano izleme).

## Kurulum ve Çalıştırma

### Gereksinimler
- Node.js 20+
- Rust (`rustup` ile stable toolchain)
- Windows: Visual Studio Build Tools (C++ workload) + WebView2
- Linux: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`
- macOS: Xcode Command Line Tools

### Geliştirme
```bash
npm install
npm run tauri dev
```

### Sadece Motor Testleri
```bash
cargo test -p velox-core
```

### Sadece Arayüz Önizleme
```bash
npm run dev
```
