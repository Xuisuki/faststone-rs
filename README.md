<p align="center">
  <img src="assets/readme/hero.png" width="100%" alt="FastStoneRS — Photo Resizer, Image Viewer &amp; Capture">
</p>

<h1 align="center">FastStone, rebuilt in 64-bit Rust</h1>

<p align="center">
  FastStoneRS brings the classic Photo Resizer, Image Viewer and Capture workflow to modern Windows and macOS.<br>
  Process hundreds of thousands of images without RAM spikes, view photos instantly and capture regions with a 4× pixel loupe.
</p>

<p align="center">
  <a href="https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.1/FastStoneRS-Setup-x64-0.1.1.exe"><img src="assets/readme/download-windows.svg" width="248" alt="Download FastStoneRS 0.1.1 for Windows (Setup EXE)"></a>
  &nbsp;
  <a href="https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.1/faststone-rs-macos-arm64.tar.gz"><img src="assets/readme/download-macos.svg" width="248" alt="Download FastStoneRS 0.1.1 for macOS"></a><br>
  <sub>v0.1.1 · Windows 10/11 x64 &amp; macOS (Apple Silicon &amp; Intel)</sub>
</p>

<p align="center">
  <a href="README.ru.md">Русский</a> · <a href="https://github.com/Xuisuki/faststone-rs/releases">Releases</a> · <a href="https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.1/FastStoneRS-Portable-x64.zip">Portable ZIP</a> · <a href="https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.1/SHA256SUMS">SHA-256</a>
</p>

## Install

Choose your platform. All three desktop apps (`FSResizer`, `FSViewer`, `FSCapture`) and the headless CLI (`faststone-cli`) share one compiled Rust engine with zero external runtimes.

### Windows (x64)

Run the [Windows Setup Installer](https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.1/FastStoneRS-Setup-x64-0.1.1.exe) (Russian and English wizard). During setup you can choose which apps to install, create Desktop shortcuts, register **FSViewer** as your default image viewer (per-user `HKCU`, no administrator rights required) and optionally start the **FSCapture** widget on login.

Prefer no installation? Extract the [Portable ZIP](https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.1/FastStoneRS-Portable-x64.zip) anywhere and run `FSResizer.exe`, `FSViewer.exe` or `FSCapture.exe` directly.

### macOS (Apple Silicon &amp; Intel)

Download [faststone-rs-macos-arm64.tar.gz](https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.1/faststone-rs-macos-arm64.tar.gz) (Apple Silicon M1–M4) or [faststone-rs-macos-x64.tar.gz](https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.1/faststone-rs-macos-x64.tar.gz) (Intel), unpack it and drag the `.app` bundles into `/Applications`.

> [!IMPORTANT]
> Release binaries are unsigned (no Windows Authenticode certificate and no Apple Developer ID notarization). Windows SmartScreen or macOS Gatekeeper may warn on first launch. Verify the download checksum or build from source below before opening.

<details>
<summary>Verify downloaded installers (SHA-256)</summary>

On **Windows (PowerShell)**:

```powershell
Get-FileHash FastStoneRS-Setup-x64-0.1.1.exe -Algorithm SHA256
```

On **macOS (Terminal)**:

```sh
shasum -a 256 faststone-rs-macos-arm64.tar.gz
```

Compare the output with [SHA256SUMS](https://github.com/Xuisuki/faststone-rs/releases/download/v0.1.1/SHA256SUMS) in the same release. If the hashes differ, discard the file.

</details>

<details>
<summary>macOS Screen Recording permission for FSCapture</summary>

Capturing displays and windows on macOS requires granting **Screen Recording** access in **System Settings → Privacy &amp; Security → Screen Recording**. If permission has not been granted yet, `FSCapture` shows a prompt with a button that opens that exact Settings pane.

</details>

## Get started

1. **Compress and resize folders (`FSResizer`).** Open `FSResizer`, browse or drop folders onto the Input List, pick an output format (**JPEG MozJPEG**, **WebP SIMD**, **PNG OxiPNG**, **AVIF**, TIFF, BMP, GIF), check **Use Advanced Options** if you need resizing, cropping, watermarks or color adjustments, click **Preview** to check the size drop and press **Convert**.
2. **View photos natively (`FSViewer`).** Double-click any photo associated with `FSViewer` to open it immediately. Scroll the mouse wheel to step through the folder, hold the left mouse button anywhere on the photo for an instant **1:1 (100%) magnifier**, touch any of the four screen edges to reveal the filmstrip, tools, EXIF/histogram or navigation bar, press **Enter** for the folder browser or **Esc** to close.
3. **Capture and annotate (`FSCapture`).** Launch `FSCapture` to open the compact floating capture widget. Pick **Active Window**, **Rectangular Region** (live fullscreen crosshair + 4× pixel loupe), **Freehand Lasso**, **Full Screen** or **Scrolling Capture**, then annotate with arrows, step badges, blur or mosaic pixelation and copy to clipboard or save.

## What you can do

- **Compress huge batches without freezing the PC.** Streaming directory traversal (`jwalk`), bounded channels, a hard uncompressed-RAM budget semaphore and a configurable worker count (`cores - 1` by default) keep Windows and macOS responsive even on 50,000+ images.
- **Keep modern compression quality.** Built-in pure-Rust **MozJPEG** (trellis quantization, progressive, Huffman optimization, 4:4:4/4:2:2/4:2:0 subsampling), **ZenWebP** (SIMD lossy/lossless and target-KB mode), **OxiPNG** (with optional Zopfli), **ravif** (AVIF) and **jxl-oxide** (JPEG XL decoding).
- **Rename without re-encoding.** The **Batch Rename** tab copies and renames files byte-for-byte losslessly with template tokens (`{name}`, `{num:04}`, `{date}`, `{w}`, `{h}`) and search/replace.
- **Resume interrupted jobs safely.** An embedded crash-safe `redb` journal tracks completed files by path, size, mtime and preset fingerprint, and every file is written atomically (`temp → rename`).
- **Preserve color accuracy.** Default `KeepIccOnly` strips EXIF and GPS tags while keeping Display P3 / AdobeRGB ICC profiles intact.
- **Switch skins and languages live.** Toggle **Classic Light**, **Silver Blue** or **Dark** and switch between **Russian** and **English** without restarting.

## Architecture &amp; safety

FastStoneRS never modifies original source files during batch conversion. Every output is written to a sibling temporary file first and moved into place atomically, so a crash or power cut never leaves half-written images behind.

> [!WARNING]
> Enabling **Overwrite** with the Output Folder set to the same directory as your source folder will replace existing files of the same format. Keep a separate output folder for batch jobs.

**Memory control.** Instead of decoding every image unconstrained across all threads, every worker acquires a permit from `MemoryBudget` before decoding pixels. If an image queue contains huge 50-megapixel TIFFs or PNGs, concurrency automatically throttles to stay inside the configured RAM ceiling (default 2,048 MB).

**Thumbnail caching.** `FSViewer` decodes gallery thumbnails on a background worker pool and stores compressed previews in a local `redb` cache under your OS cache directory so large photo folders scroll at 60–120 FPS.

## Common questions

<details>
<summary>How is this different from original FastStone?</summary>

Original FastStone is a closed-source 32-bit Win32 Delphi suite available only on Windows. FastStoneRS is a clean-room 64-bit Rust rewrite that reproduces the familiar layouts and shortcuts while adding native macOS support, modern encoders (MozJPEG, WebP, OxiPNG, AVIF, JXL input), SIMD resizing (`fast_image_resize`), a strict RAM budget and crash-safe batch resumption.

</details>

<details>
<summary>What happens if a 100,000-image batch is interrupted?</summary>

Leave **Resume Journal (redb)** enabled under **Advanced Options → Engine**. Re-running the same batch with the same output folder skips every already-completed file and continues directly from where it stopped.

</details>

<details>
<summary>How do I make FSViewer my default photo viewer on Windows?</summary>

Either check **Register FSViewer as Windows Default Image Viewer** in the Windows installer, or open **Settings → Set as Default Image Viewer…** inside `FSViewer`. It writes per-user keys under `HKCU\Software\Classes` (no admin rights needed) and opens Windows Default Apps.

</details>

<details>
<summary>Can I run batch compression from scripts or servers without a GUI?</summary>

Yes. `faststone-cli` uses the exact same `core-pipeline` engine and TOML preset files:

```sh
faststone-cli compress ./photos -o ./compressed --format webp --quality 80 --resize-long 1920 --checkpoint ./resume.redb
faststone-cli bench --count 60 --width 1920 --height 1080 --format jpeg
```

</details>

## How FastStoneRS is built

**Rust** powers every layer: codecs (`mozjpeg-rs`, `zenwebp`, `oxipng`, `ravif`, `jxl-oxide`, `image`), SIMD resampling (`fast_image_resize`), streaming concurrency (`jwalk`, `crossbeam-channel`, `rayon`), embedded ACID storage (`redb`), screen capture (`xcap`, `arboard`, `global-hotkey`) and the GPU-accelerated classic desktop UI (`eframe` / `egui`). **Inno Setup 6** packages the Windows installer.

## Build from source

Install stable Rust via [rustup](https://rustup.rs/), then run from the repository root:

```sh
cargo test --workspace
cargo build --release --bins
```

Binaries are written to `target/release/`: `fsresizer`, `fsviewer`, `fscapture` and `faststone-cli`.

<details>
<summary>Project layout and release packaging</summary>

| Path | Purpose |
| --- | --- |
| [crates/core-codecs](crates/core-codecs) | JPEG (MozJPEG), WebP (ZenWebP), PNG (OxiPNG), AVIF, JXL decode, EXIF/ICC metadata |
| [crates/core-pipeline](crates/core-pipeline) | Streaming batch engine, `MemoryBudget`, SIMD transforms, `redb` resume, lossless rename |
| [crates/core-capture](crates/core-capture) | Screen/window capture, vertical scrolling stitcher, clipboard, global hotkeys |
| [crates/core-editor](crates/core-editor) | Annotation canvas (arrows, shapes, mosaic pixelate, blur, step badges, text, undo/redo) |
| [crates/app-gui](crates/app-gui) | Win32-classic `egui` UI kit and standalone `fsresizer`, `fsviewer`, `fscapture` binaries |
| [crates/app-cli](crates/app-cli) | Headless CLI (`compress`, `capture`, `stitch`, `bench`) |
| [installer/windows/FastStoneRS.iss](installer/windows/FastStoneRS.iss) | Inno Setup 6 Windows x64 installer script (RU/EN, HKCU file associations, shortcuts) |
| [.github/workflows/release.yml](.github/workflows/release.yml) | Automated tests, icon stamping (`rcedit`), Windows installer &amp; macOS `.app` release CI |

</details>

## Contributors

[**@Xuisuki**](https://github.com/Xuisuki) is the creator and maintainer of FastStoneRS.

## License

FastStoneRS is available under the [MIT License](LICENSE).
