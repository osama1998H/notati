<p align="center">
  <img src="docs/icon.png" width="128" alt="Notati icon">
</p>

<h1 align="center">Notati</h1>

<p align="center">A fast, native markdown notes app for macOS, built with <a href="https://github.com/anomalyco/rune">Rune</a>.</p>

<p align="center">
  <img src="docs/screenshots/read-light.png" alt="Notati reading a note" width="100%">
</p>

Every note is a plain `.md` (or `.txt`) file in a folder you choose, so your notes stay yours: Finder, git, Obsidian or any editor can open them.

## Features

- **A real reading view.** Tables, task lists, syntax-highlighted code, math and Mermaid diagrams and charts, drawn on the GPU.
- **Edit where you read.** Double-click a paragraph to edit it in place, with bold, italic, underline, strikethrough and highlight. Or write plain markdown, or both side by side.
- **Folders.** Real folders on disk, nested as deep as you like, with drag and drop.
- **Outline.** Long notes get a slim table of contents in the margin; hover it and click to jump.
- **Sticky notes.** Pin any note so it floats above every app.
- **Search** across every note, including Arabic, regardless of harakat or alef forms.
- **Right-to-left** text works everywhere, and each note can be forced to either direction.
- **Settings** for appearance, reading font, text size and the notes folder.

## Screenshots

| | |
|---|---|
| ![Dark mode](docs/screenshots/read-dark.png) | ![Editing in place](docs/screenshots/edit-in-place.png) |
| ![Side by side](docs/screenshots/split.png) | ![Outline](docs/screenshots/outline.png) |
| ![Sticky note](docs/screenshots/sticky.png) | ![Settings](docs/screenshots/settings.png) |
| ![Diagrams and charts](docs/screenshots/diagrams.png) | ![Arabic](docs/screenshots/arabic.png) |

## Install

You need macOS and [Rust](https://rustup.rs) (the right version is picked up from `rust-toolchain.toml`).

```sh
git clone https://github.com/osama1998H/notati.git
cd notati
./scripts/bundle.sh --install   # builds Notati.app into ~/Applications and opens it
```

Or run it straight from the source with `cargo run --release`.

Notes live in `~/Documents/Notati` until you pick another folder in Settings.

## Shortcuts

| Keys | Action |
|---|---|
| ⌘N / ⌘⇧N | New note / new folder |
| ⌘E | Switch between Write and Read |
| ⌘\ | Write and Read side by side |
| ⌘F | Search |
| ⌘⇧P | Pin as a sticky note |
| ⌘R | Rename the note |
| ⌘O / ⌘⇧S | Import / export |
| ⌘, | Settings |

## Development

```sh
cargo test                  # unit tests
./tests/run-scripts.sh      # drives the app headless and checks what lands on disk
```

## License

[MIT](LICENSE)
