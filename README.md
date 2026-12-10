<div align="center">

**English** · [Deutsch](README.de.md)

<img src="assets/icon.png" width="88" alt="Code Pad logo">

# Code Pad

**A code editor between Notepad and VS Code.**<br>
Open a folder, write code, done: tabs, syntax highlighting, find and replace, a command palette and smooth little animations in one small app.

[![Release](https://img.shields.io/github/v/release/h3nrx/code-pad?style=flat-square&color=111&label=release)](https://github.com/h3nrx/code-pad/releases/latest)
[![License](https://img.shields.io/badge/license-GPL--3.0-111?style=flat-square)](LICENSE)
[![Windows](https://img.shields.io/badge/Windows_10_·_11-111?style=flat-square&logo=windows&logoColor=white)](#install)
[![egui](https://img.shields.io/badge/egui-111?style=flat-square)](https://github.com/emilk/egui)
[![Rust](https://img.shields.io/badge/Rust-111?style=flat-square&logo=rust&logoColor=white)](#how-it-works)

[Features](#features) · [Install](#install) · [Shortcuts](#shortcuts) · [How it works](#how-it-works) · [Privacy](#privacy) · [Build](#build-from-source) · [License](#license) · [Changelog](CHANGELOG.md)

<br>

<img src=".github/assets/editor.jpg" alt="The editor with file tree, tabs and minimap" width="100%">

</div>

<br>

## Why

Notepad is too plain for code, and VS Code is a lot of program when you only want to change a few files. Code Pad sits **in between**: a file tree, tabs, colors and quick search, without extensions, accounts or setup. A single `.exe`, no installer.

<br>

## Features

<table>
<tr>
<td width="50%" valign="top">

**📝 Editor**
- Syntax highlighting for many languages
- Minimap, line numbers, undo and redo
- Smart line breaks and indenting with `Tab`
- Keeps the line endings of your files (LF or CRLF)

**📁 Files**
- Open a folder and browse it in the sidebar
- Tabs you can drag into a new order
- Notices when a file changes on disk and reloads it
- Asks before unsaved changes get lost

**🔎 Find**
- Find and replace in the file, with match case and whole word
- Jump to any file by typing parts of its name (`Ctrl + P`)
- Go to a line (`Ctrl + G`)

</td>
<td width="50%" valign="top">

**🎨 Themes**
- Dark Modern, Light Modern, One Dark, GitHub Dark, Dracula and Monokai
- Make your own: one small `.toml` file with colors
- Pick from the coding fonts installed on your PC

**✨ Animations**
- Gliding cursor, soft scrolling and tabs that stretch to their new place
- New characters light up for a moment, optional sparks
- Every effect can be switched off, or all at once

**⌨️ Everywhere**
- Command palette for everything (`Ctrl + Shift + P`)
- Comes back with the files, cursor and scroll position from last time
- Zoom with `Ctrl` + mouse wheel

</td>
</tr>
</table>

<br>

<div align="center">
<img src=".github/assets/palette.jpg" alt="Command palette" width="49%">
<img src=".github/assets/find.jpg" alt="Find in file" width="49%">
</div>

<br>

## Install

**You need:** Windows 10 or 11 (64-bit).

1. Download **`Code-Pad.exe`** from the [latest release](https://github.com/h3nrx/code-pad/releases/latest).
2. Put it in a folder of its own and start it.
3. The `.exe` isn't signed, so Windows SmartScreen may warn on the first start: **More info → Run anyway**.
4. Press `Ctrl + O` and open a folder.

> [!TIP]
> Code Pad opens UTF-8 text files. Binary files and other encodings are refused instead of being damaged.

<br>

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

<br>

<div align="center">
<img src=".github/assets/settings.jpg" alt="Settings with themes" width="49%">
<img src=".github/assets/light.jpg" alt="The Light Modern theme" width="49%">
</div>

<br>

## How it works

- **Native.** Written in Rust with [egui](https://github.com/emilk/egui). No browser engine inside, the window is drawn on the graphics card.
- **Own editor widget.** Text lives in a [rope](https://github.com/cessen/ropey), so typing doesn't copy the whole file. Highlighting uses [syntect](https://github.com/trishume/syntect) with the grammars from [two-face](https://github.com/CosmicHorrorDev/two-face).
- **Skipped folders.** `.git`, `target` and `node_modules` are left out of the file tree and the search.
- **Your own themes.** **Settings → Appearance → Create my own theme** writes a copy of the current theme to `%APPDATA%\Code Pad\themes`. Change the colors, press **Reload themes**, done.

<br>

## Privacy

- No account, no telemetry. Code Pad never goes online.
- Settings, themes and the list of open files are stored only on this PC, in `%APPDATA%\Code Pad`.

<br>

## Build from source

You need [Rust](https://rustup.rs) with the MSVC toolchain and the Visual Studio Build Tools (C++).

```powershell
cargo run --release
```

Release build: `.\release.ps1 -Version 1.0.0 -BuildOnly` (writes `release\Code-Pad.exe`).

Checks: `cargo test`. The icon is drawn by `assets/make_icon.py` (Python with Pillow).

<br>

## License

[GPL-3.0](LICENSE)
