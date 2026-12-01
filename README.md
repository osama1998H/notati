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
- **Canvases.** Think in boxes, arrows, scribbles and words. A canvas opens in a large sheet with a pen, lines, arrows, rectangles, ellipses, diamonds and text; arrows attach to shapes and follow them, any line bends into a curve, and shapes take labels. Put one in a note with ⇧⌘D and it draws right on the page.
- **Tabs, when you want them.** A click opens a note as always; a double-click opens it in a tab, with the note you were on as the first. A click then shows notes in a preview tab, which a double-click or an edit keeps. Drag tabs to reorder them; they come back on the next launch.
- **Folders.** Real folders on disk, nested as deep as you like, with drag and drop. Notes and canvases live side by side.
- **Outline.** Long notes get a slim table of contents in the margin; hover it and click to jump.
- **Sticky notes.** Pin any note so it floats above every app, or jot a quick one with ⇧⌘Y and open more side by side with +. They save as you type into a Sticky Notes folder, so you can tidy them up later; one left empty just goes away.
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
| ![Drawing on a canvas](docs/screenshots/canvas-editor.png) | ![A canvas in a note](docs/screenshots/canvas-embed.png) |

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
| ⌥⌘N | New canvas |
| ⇧⌘D | Insert a canvas in the note |
| ⌘T / ⌘W | New tab / close tab |
| ⌃⇥ / ⌘1…⌘9 | Next tab / a tab by number |
| ⌘E | Switch between Write and Read |
| ⌘\ | Write and Read side by side |
| ⌘F | Search |
| ⌘⇧P | Pin as a sticky note |
| ⇧⌘Y | New sticky note (⌘N on a sticky opens another) |
| ⌘R | Rename the note |
| ⌘O / ⌘⇧S | Import / export |
| ⌘, | Settings |

## Canvases

A canvas is a file of its own beside your notes, `Name.canvas.svg`. It is a real SVG picture, so Finder, a browser, GitHub or any other markdown app shows it, light or dark; the drawing itself is kept inside the file as plain text that Notati reads back. A note shows a canvas when an image line on its own points at one:

```markdown
![Release flow](Release%20flow.canvas.svg)
```

Make one from the + button in the list (or ⌥⌘N), or with ⇧⌘D in a note, which makes it beside the note and puts it in. Double-click a canvas in a note, or press Edit Canvas, to draw. It saves as you go; Done or Esc closes it.

| Keys on a canvas | Action |
|---|---|
| V P L A | Select, pen, line, arrow |
| R O D T | Rectangle, ellipse, diamond, text |
| Double-click / Return | Write in a shape, or start text on the board |
| ⌫ / ⌘D / ⌘A | Delete / duplicate / select all |
| Arrows (⇧ for 10) | Nudge |
| ⌘Z / ⇧⌘Z | Undo / redo |
| Scroll / pinch, ⌘ scroll | Move around / zoom |
| ⌘0 | Show everything |

## Development

```sh
cargo test                  # unit tests
./tests/run-scripts.sh      # drives the app headless and checks what lands on disk
```

## License

[MIT](LICENSE)
