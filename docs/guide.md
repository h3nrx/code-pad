# Code Pad · Guide

[Project overview](../README.md) · [Deutsch](guide.de.md) · [Changelog](../CHANGELOG.md)

## Features

### Editor

- Syntax highlighting for many languages
- Minimap, line numbers, undo and redo
- Smart line breaks and indenting with `Tab`
- Keeps the line endings of your files (LF or CRLF)

### Files

- Open a folder and browse it in the sidebar
- Tabs you can drag into a new order
- Notices when a file changes on disk and reloads it
- Asks before unsaved changes get lost

### Find

- Find and replace in the file, with match case and whole word
- Jump to any file by typing parts of its name (`Ctrl + P`)
- Go to a line (`Ctrl + G`)

### Themes

- Dark Modern, Light Modern, One Dark, GitHub Dark, Dracula and Monokai
- Make your own: one small `.toml` file with colors
- Pick from the coding fonts installed on your PC

### Animations

- Gliding cursor, soft scrolling and tabs that stretch to their new place
- New characters light up for a moment, optional sparks
- Every effect can be switched off, or all at once

### Everywhere

- Command palette for everything (`Ctrl + Shift + P`)
- Comes back with the files, cursor and scroll position from last time
- Zoom with `Ctrl` + mouse wheel

## Install

**You need:** Windows 10 or 11 (64-bit).

1. Download **`Code-Pad.exe`** from the [latest release](https://github.com/h3nrx/code-pad/releases/latest).
2. Put it in a folder of its own and start it.
3. The `.exe` isn't signed, so Windows SmartScreen may warn on the first start: **More info → Run anyway**.
4. Press `Ctrl + O` and open a folder.

> [!TIP]
> Code Pad opens UTF-8 text files. Binary files and other encodings are refused instead of being damaged.

## Shortcuts

| Keys | What it does |
|---|---|
| `Ctrl + P` | Go to file |
| `Ctrl + Shift + P` | All commands |
| `Ctrl + G` | Go to line |
| `Ctrl + F` / `Ctrl + H` | Find / replace |
| `F3` / `Shift + F3` | Next / previous match |
| `Ctrl + O` | Open folder |
| `Ctrl + N` | New file |
| `Ctrl + S` / `Ctrl + Shift + S` | Save / save as |
| `Ctrl + W` | Close tab |
| `Ctrl + Tab`, `Ctrl + 1–9` | Switch tabs |
| `Ctrl + B` | Sidebar on and off |
| `Ctrl + +` / `-` / `0` | Zoom |
| `Ctrl + ,` | Settings |

## How it works

- **Native.** Written in Rust with [egui](https://github.com/emilk/egui). No browser engine inside, the window is drawn on the graphics card.
- **Own editor widget.** Text lives in a [rope](https://github.com/cessen/ropey), so typing doesn't copy the whole file. Highlighting uses [syntect](https://github.com/trishume/syntect) with the grammars from [two-face](https://github.com/CosmicHorrorDev/two-face).
- **Skipped folders.** `.git`, `target` and `node_modules` are left out of the file tree and the search.
- **Your own themes.** **Settings → Appearance → Create my own theme** writes a copy of the current theme to `%APPDATA%\Code Pad\themes`. Change the colors, press **Reload themes**, done.

## Privacy

- No account, no telemetry. Code Pad never goes online.
- Settings, themes and the list of open files are stored only on this PC, in `%APPDATA%\Code Pad`.

## Build from source

You need [Rust](https://rustup.rs) with the MSVC toolchain and the Visual Studio Build Tools (C++).

```powershell
cargo run --release
```

Release build: `.\release.ps1 -Version 1.0.0 -BuildOnly` (writes `release\Code-Pad.exe`).

Checks: `cargo test`. The icon is drawn by `assets/make_icon.py` (Python with Pillow).

## License

[GPL-3.0](../LICENSE)

## Screenshots

- [The editor with file tree, tabs and minimap](../.github/assets/editor.jpg)
- [Command palette](../.github/assets/palette.jpg)
- [Find in file](../.github/assets/find.jpg)
- [Settings with themes](../.github/assets/settings.jpg)
- [The Light Modern theme](../.github/assets/light.jpg)
