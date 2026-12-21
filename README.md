# Velox

A cross-platform (Windows, macOS, Linux) download manager built with **Rust + Tauri v2 + React/TypeScript**.

Multi-segment HTTP downloads, media downloads via yt-dlp, BitTorrent support, debrid integration (AllDebrid, Real-Debrid, Premiumize), a browser extension and an 8-language UI.

## Architecture

- `crates/velox-core/`: the pure Rust download engine (`tokio`, `reqwest`, bundled `rusqlite`).
  - HTTP `HEAD` probe with a `Range: bytes=0-0` fallback
  - Parallel multi-segment downloads (1-32 connections) merged into a `.velox.part` file
  - Pause / resume with crash recovery backed by SQLite
  - Exponential backoff retries, token-bucket speed limiting (global and per download)
  - Queue management, per-category folders, scheduling, SHA-256 verification
  - Media downloads (yt-dlp), torrents (librqbit) and debrid services
- `src-tauri/`: Tauri v2 desktop shell, IPC commands, tray icon, notifications and the local HTTP bridge.
- `crates/velox-native-host/`: native messaging host used by the browser extension.
- `src/`: React 19 + TypeScript + Tailwind CSS v4 UI (segment visualizer, live speed graph, light/dark theme, clipboard watching, 8 languages).
- `extension/`: Chrome and Firefox (MV3) extension that forwards browser downloads to Velox.

## Requirements

- Node.js 20+
- Rust stable toolchain (`rustup`)
- Windows: Visual Studio Build Tools (C++ workload) + WebView2
- Linux: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`
- macOS: Xcode Command Line Tools

## Development

```bash
npm install
npm run tauri dev
```

## Tests

```bash
cargo test -p velox-core        # engine unit + integration tests
cargo test -p velox-native-host # native messaging host
npm test                       # frontend unit tests (Vitest)
```

## Frontend preview only

```bash
npm run dev
```

## Building

```bash
npm run tauri build
```

Releases are produced automatically by GitHub Actions on `v*` tags; see [docs/RELEASE.md](docs/RELEASE.md).

## License

MIT - see [LICENSE](LICENSE).
