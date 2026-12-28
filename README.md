# Mapo — Photo Viewer

A lightweight photo viewer for **Windows 10/11**, written in **Rust** (egui/eframe).

- Auto-scans «Pictures» and «Desktop» on first launch; remembers folders
- «Scan all drives» scans every drive, skipping system folders
- **HEIC/HEIF supported** (iPhone photos) via the pure-Rust `heifer` crate, with sRGB colour conversion
- Thumbnail grid (4 background threads), search by filename, sort by name/date/size
- Viewer: ←/→ navigation, wheel zoom, drag to pan, slideshow (4 s), borderless fullscreen
- Floating icon panel in the viewer: previous / next / **rotate 90° clockwise** / **flip horizontally** (works in fullscreen too)
- Show in Explorer, copy image to clipboard
- **«Info» button** in the top bar opens a photo-info panel: file size, resolution, format, creation date (local timezone) — with a close button
- UI languages: **Русский / English / 中文** (switch with the «Язык / Language» button; choice is saved)

## Download

Grab `PhotoViewer-Setup-1.0.0.exe` from the repository root (or from Releases, if published).
The installer needs **no admin rights**; it installs to `%LOCALAPPDATA%\PhotoViewer`,
adds a Start Menu shortcut and an uninstall entry.

## Build from source

```bat
cd photoviewer
cargo build --release        ->  photoviewer/target/release/photoviewer.exe

cd ..\photoviewer-setup
cargo build --release        ->  embeds the exe above into PhotoViewer-Setup-1.0.0.exe
```

Build the app **before** the installer: the installer embeds `photoviewer.exe` via `include_bytes!`.

## Project layout

| Path | What it is |
|---|---|
| `photoviewer/` | the application (all UI logic in `src/main.rs`) |
| `photoviewer-setup/` | the pure-Rust installer (registry + shortcuts via `reg.exe`/VBS) |
| `instructionPV.md` | detailed project instructions (in Russian) |
| `photoviewer.exe`, `PhotoViewer-Setup-1.0.0.exe` | prebuilt binaries |

## Known limitations

- GIF shows only the first frame
- No EXIF auto-rotation for JPEG/PNG (HEIC rotation is applied by the decoder)

## License

Use it however you want. «Mapotofu crazy night!»