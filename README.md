<div align="center">

<img src="data/icons/sketch.png" width="112" alt="Roadmap's icon">

# Roadmap

**Plan any project as a map: cards, arrows, and what to do next.**

![Version 0.4.0](https://img.shields.io/badge/version-0.4.0-6c9eff)
![Windows 11, macOS and Linux](https://img.shields.io/badge/Windows%2011-macOS%20%C2%B7%20Linux-0078d4)
![Made with Rust](https://img.shields.io/badge/made%20with-Rust-c96a3c)

[**Download**](../../releases/latest) · [Features](#features) · [Themes](#four-themes) · [Using it](#using-it) · [Development](docs/DEVELOPMENT.md)

<img src="docs/images/hero.png" width="900" alt="A website project as a map of connected cards, in the Studio dark theme">

</div>

Put the steps of a project on an endless canvas, connect them in the order they happen, and Roadmap shows how far along you are and what you can start now. Your roadmaps stay on your computer as readable files, and export to Obsidian when you want them there.

## Features

- **An endless canvas.** Headings, steps and pictures, connected by drawing from one card to the next.
- **Up next.** Steps whose earlier steps are all done are pointed out, and headings count their own progress.
- **Quick to write.** Press Space, type a name, press Enter. Edit right on the card, with Markdown for lists, links and emphasis.
- **Groups.** Put cards in a named frame, move them together, fold them away.
- **Made for Obsidian.** Export to [JSON Canvas](https://jsoncanvas.org), to Markdown with a Mermaid flowchart, or to a picture.
- **Right-to-left text.** Arabic and other right-to-left cards are laid out the right way round.
- **Yours.** No account and no cloud: one JSON file per roadmap, on your own disk.

## Four themes

Each changes the whole look: colours, letters, cards, arrows and where the tools are. Switch any time with **Ctrl+Shift+K**.

| Studio dark | Node studio |
| :---: | :---: |
| <img src="docs/images/studio.png" alt="Studio dark: a near-black canvas with quiet cards and floating tools"> | <img src="docs/images/nodes.png" alt="Node studio: cards with coloured headers, sockets and coloured wires"> |
| **Sketchbook** | **Bold blocks** |
| <img src="docs/images/sketch.png" alt="Sketchbook: white paper, handwriting and sticky notes"> | <img src="docs/images/bold.png" alt="Bold blocks: a yellow canvas, thick outlines and hard shadows"> |

## Download

Everything is in the [latest release](../../releases/latest).

| | Get | Install it |
| --- | --- | --- |
| **Windows** 11, x64 | `Roadmap-0.4.0-windows-x64-setup.exe` | Open it. It installs for you only, without admin rights |
| **macOS** 11 or newer, Apple silicon and Intel | `Roadmap-0.4.0-macos.dmg` | Open it and drag Roadmap into Applications |
| **Linux**, x86-64 | `Roadmap-0.4.0-linux-x64.tar.gz` | Unpack it and run `./install.sh`. It adds Roadmap to your apps menu, without a password |

To update, install the newer version the same way. To remove it: *Settings → Apps → Installed apps* on Windows, the Bin on a Mac, `./install.sh --uninstall` on Linux. Your roadmaps always stay.

> [!NOTE]
> Roadmap isn't signed with a paid certificate yet, so your system may warn you the first time.
> - **Windows**: choose **More info › Run anyway**.
> - **macOS**: try to open it once, then go to *System Settings → Privacy & Security* and choose **Open Anyway**.

Linux needs glibc 2.35 or newer, such as Ubuntu 22.04, Debian 12 or Fedora 36. If a library is missing, `install.sh` says which one.

## Using it

On a Mac, **⌘** takes the place of Ctrl.

| Do | How |
| --- | --- |
| Add a card | **Space**, `/`, **N**, double-click or right-click the canvas, or the **Add card** button: Spotlight opens. Type a name and press Enter |
| Edit a card | Double-click it (or select it and press Enter): type right on the card. Enter goes from the title to the text; Esc or clicking away finishes. F2 renames |
| Connect cards | Drag from any of a card's four dots onto another card. Cards above and below each other are wired top to bottom, cards side by side across |
| Add the next card | Click a card's dot (it turns into a **+**), drag from it into empty space, or Shift+N: Spotlight adds a card out that side, already connected |
| Add a picture | Spotlight's **Image…** row (pick one or more files), paste a picture or a copied picture file (Ctrl+V), or drop picture files onto the canvas. PNG, JPEG, TIFF, GIF, WebP and BMP; each is copied into Roadmap's own folder, so moving the original doesn't break the card |
| Mark a step done | Click the ring at its top right (top left when it's written right to left); done cards get a green tick and are struck through |
| See what's next | Steps whose earlier steps are all done say **Up next**. Turn it off in the zoom menu |
| Group cards | Select them and press Ctrl+G (or the toolbar's button). Drag the group's name to move it all, double-click it to rename, click its arrow to fold it. Drag a card into or out of the frame to add or remove it; Ctrl+Shift+G takes the selected cards out |
| Resize a card | Select it, then drag any corner or edge. The text reflows as you go: a card keeps fitting its text until you set its height, and a short card cuts its text off. The size shows under it. Double-click a handle (or **Options › Fit to text**) to go back |
| Select several | Drag a box on empty canvas, Shift- or Ctrl-click cards, or Ctrl+A. Dragging one moves them all |
| Move around | The Hand tool (H), the middle button, the arrow keys with nothing selected, or the overview map; scroll zooms around the pointer; a touchpad pans and pinches |
| Remove connections | The Cut tool (C): draw a line across them |
| Do without the mouse | Tab goes round the buttons and Enter uses them, on every system. On macOS and Linux, Alt (**⌥** on a Mac) with the arrows goes from card to card, and Shift+F10 opens the card's menu |
| Arrange everything | **Tidy up** (Ctrl+Shift+T) puts cards in rows, top to bottom, by how they connect |

<details>
<summary><b>More: what's where, copying, progress, exporting</b></summary>

What's where:

- **The top**: the open roadmap's name (click it, or press F9, for the list of roadmaps), or a tab for each roadmap in Node studio and Bold blocks; its progress; the theme button; and **⋯** for the main menu.
- **The tools**: Add card, Select (V), Hand (H), Cut (C), Add pictures, Undo and Redo. They're at the left in Studio dark, at the top in Sketchbook and at the bottom in the other two.
- **The toolbar** above the selected cards: done, colour, line up and group (when several are selected), duplicate, delete, and **⋯** for the full menu, with Title or Description and lock. Colours and the ways to line up open as a second row. Giving a card a colour colours the card in the theme's own shade of it.
- **Above a card**: its kind, when it's selected or under the pointer (then it's a handle for dragging too); a padlock when it's locked; a heading's progress; a picture's name.
- **The zoom controls** at the bottom right, under the overview map (hidden while everything is in view). Click the percentage for the zoom menu, which also shows or hides the overview map, the connections and what's up next.

**Right-click** a card, a connection or a group's name for its menu. Right-click empty canvas for Spotlight: add a card there, find one, or paste, select all, tidy up, zoom to fit. Dragging an image card's corners keeps the picture's shape.

Copied cards paste into any roadmap with the wires between them; pasting plain text makes a card of it (first line the title, the rest its text). Locked cards stay put when dragged, nudged or lined up. **Keyboard shortcuts** in the main menu (Ctrl+/) lists them all. Roadmaps from older versions open as they are, and the dates and lanes stored in them stay in their files.

**Progress** counts description cards, and title cards with no steps of their own ("Launch"). A title card with steps after it is a heading: it's done when they are, so it can't be ticked itself. Pictures don't count.

**Export:** *Export to Obsidian Canvas* writes a `.canvas` file ([JSON Canvas](https://jsoncanvas.org)) with the cards, wires, colours and groups where they are, and copies the pictures into a folder beside it. Save it inside your vault, so Obsidian can find the pictures. *Export as Markdown* writes the cards as headings and text, plus a top-to-bottom Mermaid flowchart of how they connect, which Obsidian draws as-is. *Export as picture* writes a PNG of the whole space.

**Roadmaps** are in the list (F9). Its **⋯** renames, duplicates or deletes one; the main menu does the same for the open one. Deleting asks first. Deleting the last one leaves a new, empty roadmap.

Roadmaps are kept in one readable JSON file each, in `roadmaps` under `%APPDATA%\Roadmap` (Windows), `~/Library/Application Support/Roadmap` (macOS) or `~/.local/share/roadmap` (Linux).

Changing the theme only changes how things look. Each theme has its own letters, so a card can be a little taller in one than in another; **Tidy up** (Ctrl+Shift+T) makes room if cards end up touching.

</details>

## Development

Written in Rust: WinUI 3 and Direct2D on Windows, Skia on macOS and Linux. [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) has how to build it, how the code is laid out, and how to make the installer. Plans are in [IDEAS.md](IDEAS.md).

The themes' fonts (Inter, IBM Plex Sans, Caveat and Archivo) are under the SIL Open Font License; the licences are in [data/fonts](data/fonts). On macOS and Linux the icons are from [Lucide](https://lucide.dev) ([licence](data/lucide-LICENSE.txt)).
