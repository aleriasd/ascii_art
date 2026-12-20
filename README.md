# AsciiLab

Desktop application built with **Rust** and **eframe (`glow`)** to convert images and videos into customizable ASCII art with real-time preview, split-view comparison, and direct media export.

Designed with a flat, dark studio interface (*Segoe UI* + *Consolas*, hairline borders, single amber accent) and a custom `fontdue` glyph rasterizer so the live viewport matches exported `.PNG`, `.MP4`, and `.GIF` output pixel-for-pixel.

## Features

- **Image & Video Conversion**
  - **Images (standalone, no external tools needed):** `PNG`, `JPG`, `JPEG`, `WebP`, `BMP`, `GIF`, `TIFF`, `ICO`
  - **Videos (requires FFmpeg):** `MP4`, `MKV`, `MOV`, `AVI`, `WebM`, `M4V` (drag-and-drop also accepts `FLV`, `WMV`)
- **Interactive Viewport**
  - **Drag & Drop** files directly onto the canvas or use **Open File...**
  - **Compare Modes:** `Source`, `Split` (draggable divider handle), and `ASCII`
  - **Navigation:** Scroll wheel zoom (`25%`–`500%`), drag to pan, double-click to reset view
- **Customizable Conversion Engine**
  - **Grid & Geometry:** Columns (`24`–`260 ch`), Char Aspect (`0.35`–`0.85`), Glyph Size (`7`–`24 px`), Line Height (`0.90x`–`1.40x`)
  - **Character Sets:** `Classic`, `Detailed`, `Blocks` (gapless solid/alpha-blended cells), `Minimal`, `Binary`, `Custom` ramp, plus luminance inversion
  - **Tone & Detail:** Brightness, Contrast, Gamma, **Sobel Edge Boost** (directional `/ \ | -` edges), and **Bayer 4×4** dithering
  - **Color & Canvas:** `Mono`, `Color` (original RGB), `Amber`, `Green` (phosphor), `Tint` (custom color), and custom background RGB
- **Video Playback & Timeline**
  - Background-threaded streaming preview with Play/Pause (`Space`), Loop, timeline scrubber, and Target FPS (`5`–`30 fps`)
- **Direct Exports (saved to `Downloads`)**
  - **Clipboard:** `Copy TXT`
  - **Files:** `.PNG`, `.TXT`, `.HTML` (styled monospace output)
  - **Video:** `.MP4` (H.264 `yuv420p`, CRF 20, optional original audio at 160k AAC) and `.GIF` (128-color palette with Bayer dithering), with live progress bar and cancel support
  - One-click **Show in folder** notification after saving

## Requirements

- **OS:** Windows (uses system fonts such as *Segoe UI* / *Consolas* and Explorer for folder reveal)
- **Rust:** `1.95.0` or newer (required by `eframe 0.38.1`, Rust Edition `2024`)
- **FFmpeg & ffprobe (optional):** Required only for video preview and `.MP4`/`.GIF` export. Install via:

  ```powershell
  winget install Gyan.FFmpeg
  ```

  AsciiLab checks for `ffmpeg.exe` and `ffprobe.exe` in the same directory as `ascii_lab.exe` first, then falls back to system `PATH`.

## Project Structure

```text
ASCII_Art/
├── .gitignore
├── Cargo.toml
├── LICENSE
├── README.md
└── src/
    ├── main.rs       # Entrypoint and native window configuration
    ├── theme.rs      # Industrial Dark Studio palette, fonts, and widgets
    ├── ascii.rs      # Luminance pipeline, Sobel edges, Bayer 4x4, TXT/HTML export
    ├── renderer.rs   # fontdue glyph cache and RGB24 rasterizer
    ├── video.rs      # FFmpeg / ffprobe streaming decoder and encoder wrapper
    └── app.rs        # Studio UI, split compare, zoom/pan, background workers
```

## Build from Source

```powershell
# Run in debug mode
cargo run

# Build standalone release executable
cargo build --release
```

The compiled executable will be generated at:

```text
target\release\ascii_lab.exe
```

To distribute a portable copy with video support, place `ffmpeg.exe` and `ffprobe.exe` alongside `ascii_lab.exe`.

## Tech Stack

- [`eframe`](https://crates.io/crates/eframe) `0.38.1` (`glow` backend)
- [`image`](https://crates.io/crates/image) `0.25.10`
- [`fontdue`](https://crates.io/crates/fontdue) `0.9.5`
- [`rfd`](https://crates.io/crates/rfd) `0.17.2`
- **FFmpeg / ffprobe** (external subprocess for video I/O)

## License

MIT License — Copyright (c) 2026 Vincentius Aleria. See [`LICENSE`](LICENSE) for details.
