# Code Pad · Handbuch

[Projektübersicht](../README.de.md) · [English](guide.md) · [Changelog](../CHANGELOG.md)

## Funktionen

### Editor

- Syntax-Farben für viele Sprachen
- Minimap, Zeilennummern, Rückgängig und Wiederholen
- Schlaue Zeilenumbrüche und Einrücken mit `Tab`
- Behält die Zeilenenden deiner Dateien (LF oder CRLF)

### Dateien

- Ordner öffnen und in der Seitenleiste durchsehen
- Tabs, die du per Ziehen umsortierst
- Merkt, wenn sich eine Datei auf der Festplatte ändert, und lädt sie neu
- Fragt nach, bevor ungespeicherte Änderungen verloren gehen

### Suchen

- Suchen und Ersetzen in der Datei, mit Groß-/Kleinschreibung und ganzen Wörtern
- Zu jeder Datei springen, indem du Teile des Namens tippst (`Strg + P`)
- Zu einer Zeile springen (`Strg + G`)

### Themes

- Dark Modern, Light Modern, One Dark, GitHub Dark, Dracula und Monokai
- Eigene Themes: eine kleine `.toml`-Datei mit Farben
- Auswahl aus den Programmierschriften, die auf deinem PC installiert sind

### Animationen

- Gleitender Cursor, weiches Scrollen und Tabs, die sich an ihren neuen Platz strecken
- Neue Zeichen leuchten kurz auf, auf Wunsch mit Funken
- Jeder Effekt lässt sich abschalten, oder alle auf einmal

### Überall

- Befehlspalette für alles (`Strg + Umschalt + P`)
- Startet mit den Dateien, der Cursor- und der Scrollposition vom letzten Mal
- Zoom mit `Strg` + Mausrad

## Installation

**Du brauchst:** Windows 10 oder 11 (64-Bit).

1. Lade **`Code-Pad.exe`** aus dem [neuesten Release](https://github.com/h3nrx/code-pad/releases/latest) herunter.
2. Leg sie in einen eigenen Ordner und starte sie.
3. Die `.exe` ist nicht signiert, deshalb warnt Windows SmartScreen beim ersten Start eventuell: **Weitere Informationen → Trotzdem ausführen**.
4. Drück `Strg + O` und öffne einen Ordner.

> [!TIP]
> Code Pad öffnet Textdateien in UTF-8. Binärdateien und andere Kodierungen werden abgelehnt, statt sie zu beschädigen.

Die Oberfläche der App ist Englisch.

## Tastenkürzel

| Tasten | Was passiert |
|---|---|
| `Strg + P` | Zu einer Datei springen |
| `Strg + Umschalt + P` | Alle Befehle |
| `Strg + G` | Zu einer Zeile springen |
| `Strg + F` / `Strg + H` | Suchen / Ersetzen |
| `F3` / `Umschalt + F3` | Nächster / vorheriger Treffer |
| `Strg + O` | Ordner öffnen |
| `Strg + N` | Neue Datei |
| `Strg + S` / `Strg + Umschalt + S` | Speichern / Speichern unter |
| `Strg + W` | Tab schließen |
| `Strg + Tab`, `Strg + 1–9` | Tab wechseln |
| `Strg + B` | Seitenleiste an und aus |
| `Strg + +` / `-` / `0` | Zoom |
| `Strg + ,` | Einstellungen |

## So funktioniert's

- **Nativ.** In Rust mit [egui](https://github.com/emilk/egui) geschrieben. Keine Browser-Engine, das Fenster zeichnet die Grafikkarte.
- **Eigenes Editor-Widget.** Der Text liegt in einem [Rope](https://github.com/cessen/ropey), dadurch wird beim Tippen nicht die ganze Datei kopiert. Die Farben kommen von [syntect](https://github.com/trishume/syntect) mit den Grammatiken aus [two-face](https://github.com/CosmicHorrorDev/two-face).
- **Ausgelassene Ordner.** `.git`, `target` und `node_modules` tauchen im Dateibaum und in der Suche nicht auf.
- **Eigene Themes.** **Settings → Appearance → Create my own theme** schreibt eine Kopie des aktuellen Themes nach `%APPDATA%\Code Pad\themes`. Farben ändern, **Reload themes** drücken, fertig.

## Datenschutz

- Kein Konto, keine Telemetrie. Code Pad geht nie ins Internet.
- Einstellungen, Themes und die Liste der offenen Dateien liegen nur auf diesem PC, in `%APPDATA%\Code Pad`.

## Selbst bauen

Du brauchst [Rust](https://rustup.rs) mit der MSVC-Toolchain und die Visual Studio Build Tools (C++).

```powershell
cargo run --release
```

Release-Version: `.\release.ps1 -Version 1.0.0 -BuildOnly` (schreibt `release\Code-Pad.exe`).

Prüfen: `cargo test`. Das Icon zeichnet `assets/make_icon.py` (Python mit Pillow).

## Lizenz

[GPL-3.0](../LICENSE)

## Screenshots

- [Der Editor mit Dateibaum, Tabs und Minimap](../.github/assets/editor.jpg)
- [Befehlspalette](../.github/assets/palette.jpg)
- [Suchen in der Datei](../.github/assets/find.jpg)
- [Einstellungen mit Themes](../.github/assets/settings.jpg)
- [Das Theme Light Modern](../.github/assets/light.jpg)
