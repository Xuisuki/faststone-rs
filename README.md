# FastStoneRS

<p align="center">
  <img src="assets/icons/fsresizer.png" width="96" alt="FastStone Photo Resizer RS" />
  &nbsp;&nbsp;&nbsp;&nbsp;
  <img src="assets/icons/fsviewer.png" width="96" alt="FastStone Image Viewer RS" />
  &nbsp;&nbsp;&nbsp;&nbsp;
  <img src="assets/icons/fscapture.png" width="96" alt="FastStone Capture RS" />
</p>

Cross-platform (**Windows x64 + macOS arm64/x64**) clean-room Rust suite recreating the classic **FastStone Photo Resizer**, **FastStone Image Viewer**, and **FastStone Capture** workflows in 64-bit native Rust — eliminating 32-bit RAM ceilings, UI freezes on huge queues, and Windows-only lock-in.

## Applications

| App | Binary | Role |
|---|---|---|
| **FastStone Photo Resizer RS** | `FSResizer.exe` / `fsresizer` | 1-to-1 two-pane batch converter & lossless renamer (`Batch Convert` / `Batch Rename`), SIMD resizing (`fast_image_resize`), MozJPEG / ZenWebP / OxiPNG / AVIF, hard RAM budget semaphore, crash-safe `redb` resume, Before/After preview, TOML presets |
| **FastStone Image Viewer RS** | `FSViewer.exe` / `fsviewer` | Default OS image viewer (direct file launch, mouse-wheel folder navigation, `Ctrl+Wheel` zoom, click-and-hold 1:1 magnifier, 4 edge-triggered fullscreen panels, 2-tier Folder Tree + Preview, virtualized gallery with `redb` thumbnail cache, EXIF + RGB histogram, Compare `F3`) |
| **FastStone Capture RS** | `FSCapture.exe` / `fscapture` | Borderless always-on-top floating widget strip, live fullscreen Crosshair + 4× Pixel Loupe region & freehand capture, scrolling vertical frame stitcher, pop-up Draw annotation editor (Arrow, Rect, Pixelate, Blur, Step Badges, Text, Crop, Undo/Redo, Clipboard) |
| **FastStone CLI** | `faststone-cli` | Headless streaming compressor, screen capture, scrolling stitcher & throughput benchmark sharing the exact same engine |

## Installation

* **Windows x64:** Download `FastStoneRS-Setup-x64-0.1.0.exe` (Inno Setup installer with RU/EN wizard, Desktop/Start Menu icons, optional Default Photo Viewer registration, and optional FSCapture autostart) or `FastStoneRS-Portable-x64.zip` from [GitHub Releases](https://github.com/Xuisuki/faststone-rs/releases).
* **macOS (Apple Silicon & Intel):** Download `faststone-rs-macos-arm64.tar.gz` or `faststone-rs-macos-x64.tar.gz` containing all 3 signed-structure `.app` bundles (`FastStone Photo Resizer RS.app`, `FastStone Image Viewer RS.app`, `FastStone Capture RS.app`) and `faststone-cli`.

## Build & Test from Source

```bash
# Run unit, FastStone parity, and UI usability tests
cargo test --workspace

# Build all 4 release binaries (LTO + SIMD)
cargo build --release --bins

# Run standalone apps
./target/release/fsresizer
./target/release/fsviewer /path/to/photo.jpg
./target/release/fscapture
./target/release/faststone-cli bench --count 60 --width 1920 --height 1080 --format webp
```

## Workspace Crates

* `crates/core-codecs` — `mozjpeg-rs`, `zenwebp`, `oxipng`, `ravif`, `jxl-oxide`, `image`, `img-parts`, `kamadak-exif`
* `crates/core-pipeline` — streaming `jwalk` discovery, bounded channels, `MemoryBudget` semaphore, `fast_image_resize` SIMD transforms, `redb` crash-safe checkpointing, lossless `Batch Rename`
* `crates/core-capture` — `xcap` display/window capture, vertical scrolling frame stitcher, `arboard` clipboard, `global-hotkey`
* `crates/core-editor` — non-destructive annotation canvas, pixelate/blur redaction, crop/rotate/flip, Undo/Redo
* `crates/app-gui` — Win32-faithful `egui/eframe` UI kit (`ClassicLight`, `SilverBlue`, `Dark`, RU/EN) + 3 standalone binaries (`fsresizer`, `fsviewer`, `fscapture`)
* `crates/app-cli` — headless CLI (`compress`, `capture`, `stitch`, `bench`)

## License

Dual-licensed under MIT or Apache-2.0.
