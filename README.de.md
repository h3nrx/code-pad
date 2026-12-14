# Code Pad

Ein kleiner Windows-Editor mit Dateibaum, Tabs und Syntaxhervorhebung.

[Code-Pad.exe herunterladen](https://github.com/h3nrx/code-pad/releases/latest/download/Code-Pad.exe) · [English](README.md)

![Code Pad mit Dateibaum, drei offenen Tabs und einer TypeScript-Datei im hellen Design](.github/assets/light.jpg)

## Erste Schritte

Starte die portable `Code-Pad.exe` unter Windows 10 oder 11 (64 Bit) und öffne mit `Strg+O` einen Ordner. Die EXE ist unsigniert, deshalb kann Windows SmartScreen einen Hinweis anzeigen. Code Pad öffnet UTF-8-Textdateien. Die App-Oberfläche ist Englisch.

- `Strg+P` öffnet Dateien nach Namen.
- `Strg+F` sucht nach Text. Mit `Strg+H` kannst du ihn ersetzen.
- `Strg+Umschalt+P` öffnet die Befehlspalette.

Beim nächsten Start stellt Code Pad Tabs, Cursor- und Scrollposition wieder her. Cursor- und Tippanimationen kannst du in den Einstellungen abschalten.

<details>
<summary>Selbst bauen</summary>

Installiere [Rust](https://rustup.rs) mit der MSVC-Toolchain und die Visual Studio Build Tools mit der C++-Arbeitslast.

```powershell
cargo run --release
```

Mit `cargo test` führst du die Tests aus. Mit `.\release.ps1 -Version 1.0.0 -BuildOnly` erstellst du die portable EXE.

</details>

[Versionshinweise](https://github.com/h3nrx/code-pad/releases/latest) · [Changelog](CHANGELOG.md) · [GPL-3.0](LICENSE)
