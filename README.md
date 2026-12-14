# Code Pad

A small Windows editor with a folder sidebar, tabs and syntax highlighting.

[Download Code-Pad.exe](https://github.com/h3nrx/code-pad/releases/latest/download/Code-Pad.exe) · [Deutsch](README.de.md)

![Code Pad showing a folder, three open tabs and a TypeScript file in the light theme](.github/assets/light.jpg)

## Getting started

Run the portable `Code-Pad.exe` on Windows 10 or 11 (64-bit) and press `Ctrl+O` to open a folder. The executable is unsigned, so Windows SmartScreen may show a prompt. Code Pad opens UTF-8 text files.

- `Ctrl+P` opens a file by name.
- `Ctrl+F` finds text. `Ctrl+H` replaces it.
- `Ctrl+Shift+P` opens the command palette.

Code Pad restores your tabs, cursor and scroll position when you come back. You can turn off the cursor and typing animations in Settings.

<details>
<summary>Build from source</summary>

Install [Rust](https://rustup.rs) with the MSVC toolchain and Visual Studio Build Tools with the C++ workload.

```powershell
cargo run --release
```

Run `cargo test` to run the tests. To package the portable executable, run `.\release.ps1 -Version 1.0.0 -BuildOnly`.

</details>

[Release notes](https://github.com/h3nrx/code-pad/releases/latest) · [Changelog](CHANGELOG.md) · [GPL-3.0](LICENSE)
