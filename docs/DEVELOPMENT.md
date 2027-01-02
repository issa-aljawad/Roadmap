# Development

## Build

What Roadmap does is the same code everywhere. What it's shown with isn't: WinUI 3 and Direct2D on Windows (`src/winui`), and a plain window drawn with [Skia](https://skia.org) on macOS and Linux (`src/skia`).

### Windows

Rust 1.95 or newer (MSVC), and the Windows App Runtime 2.x to run. `pack` also needs the Windows SDK.

WinUI comes from Microsoft's [windows-reactor](https://github.com/microsoft/windows-rs) and its sister crates. They're previews that still change between versions, so `Cargo.toml` pins them.

```
cargo build            # target\debug\roadmap.exe
cargo test             # the model, layout, text, export, and using the canvas
cargo run --release
cargo run -p pack      # release build + app package: dist\Roadmap-<version>.msix
```

### macOS and Linux

```
cargo run --release
cargo test
```

The first build downloads Skia, already built. On Ubuntu and Debian it needs `libfontconfig-dev` and `libfreetype-dev`.

On Windows, `cargo run --features portable` builds this version instead of the WinUI one, so most of it can be worked on there.

## The Linux and Mac packages

```
installer/linux/build.sh    # on Linux: dist/Roadmap-<version>-linux-x64.tar.gz
installer/mac/build.sh      # on a Mac: dist/Roadmap-<version>-macos.dmg
```

The `try.sh` beside each one installs the package it made, uses the app with real mouse and key events, reads it the way a screen reader does, and takes pictures. GitHub does all of that with *Actions → Packages → Run workflow*, and keeps the packages and pictures with the run.

Build on an old system: the app needs at least the glibc it was built with. Ubuntu 22.04 gives 2.35.

The Mac app is signed only for itself, so macOS asks before opening it the first time. Avoiding that takes a paid Apple developer account.

## The Windows installer

```
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

makes `dist\Roadmap-<version>-windows-x64-setup.exe`, the one in the releases. It needs [Inno Setup 7](https://jrsoftware.org/isinfo.php).

It builds with the `self-contained` feature, which puts WinUI beside the exe, so the app doesn't need the Windows App Runtime. It installs for the current user in `%LOCALAPPDATA%\Programs\Roadmap`, with a Start menu entry and an entry in *Settings → Apps*. Uninstalling leaves the roadmaps in `%APPDATA%\Roadmap`.

To release a version: raise `version` in `Cargo.toml` (and the version in the README), run the script, then

```
gh release create v<version> dist\Roadmap-<version>-windows-x64-setup.exe dist\Roadmap-<version>-macos.dmg dist\Roadmap-<version>-linux-x64.tar.gz
```

## The app package

The other way to install it, as a Windows app package (MSIX). It's smaller, but each PC has to trust its certificate and have the Windows App Runtime.

`cargo run -p pack` makes `dist\Roadmap-<version>.msix`, a Windows app package of the same kind as Microsoft Store apps. Double-click it and Windows' App Installer installs Roadmap for the current user: it gets a Start menu entry with its icon, an entry in *Settings → Apps* to uninstall it, and later packages update it in place.

The package is signed with a certificate of your own ("CN=JawadArts", made in your certificate store the first time `pack` runs), so each computer has to trust it once before it installs the package: run `dist\Trust-Certificate.cmd` (it asks for admin) or add `dist\Roadmap.cer` to *Local Machine → Trusted People* yourself.

The installed app keeps roadmaps in `%APPDATA%\Roadmap`, like a development build: the package turns off Windows' redirection of app data into the package's own folder, so both use the same roadmaps, and uninstalling leaves them in place.

The package doesn't include WinUI itself: it needs the [Windows App Runtime](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads) 2.x (2.6.4 or newer), which Windows shares between apps. Many PCs have it already; on one that doesn't, install it first.

To ship an update, raise `version` in `Cargo.toml` first: Windows only replaces an installed package with a newer version.

## Code

| File | What's in it |
| --- | --- |
| `src/app.rs` | The app without its window: selecting, dragging, wiring, Spotlight, menus, commands, undo, saving, animations. Its tests use the canvas the way a pointer would |
| `src/look.rs` | What both windows share: sizes, where the tools are in each theme, shortcuts |
| `src/winui/` | The window on Windows. `ui.rs` lays it out for each theme: title bar or tabs, list of roadmaps, themes, tools, editing on the card, menus, dialogs. `skin.rs` and `xaml.rs` restyle WinUI's controls to match the theme. `gfx.rs` and `layout.rs` draw with Direct2D and measure text with DirectWrite. `win.rs`, `wheel.rs` and `island.rs` are bits of Windows that windows-reactor doesn't cover |
| `src/skia/` | The window on macOS and Linux. `window.rs` is the window itself, `ui.rs` what the mouse and keys do, `draw.rs` and `pen.rs` the buttons, lists, menus and dialogs, `field.rs` typing, `tab.rs` using it with the keys alone, `access.rs` what screen readers are told (with [AccessKit](https://accesskit.dev)), `gfx.rs` and `layout.rs` drawing and text, `icons.rs` the icons, `mac.rs` a Mac's window buttons, `trial.rs` steps for tests |
| `src/theme.rs` | The four themes: colours, letters, sizes, and how each kind of card looks. Its tests check that text can be read on every colour |
| `src/model.rs` | Roadmaps, cards, connections, groups |
| `src/space.rs` | The space's geometry: camera, cards, ports, wires, tidying, overview map |
| `src/space_draw.rs` | Painting the space, in each theme |
| `src/gfx.rs` | Colours and shapes, and whichever drawing the window uses |
| `src/text.rs` | Cards' text: Markdown, measuring and wrapping it, drawing it |
| `src/progress.rs` | What's done, what's up next, and each heading's own steps |
| `src/images.rs`, `src/clip.rs` | Pictures for image cards; the clipboard |
| `src/export.rs` | Obsidian canvas, Markdown + Mermaid, PNG |
| `src/store.rs` | Files and settings |
| `src/script.rs` | Steps for `ROADMAP_SCRIPT` |
| `data/fonts/` | The themes' fonts: Inter, IBM Plex Sans, Caveat and Archivo, renamed "Roadmap …" and with their own line heights. All under the SIL Open Font License; the licences are beside them |
| `docs/` | This page, and the README's pictures |
| `data/icons/` | An icon for each theme. Sketchbook's is the app's (`data/icon.svg`); `old.svg` is the one before |
| `installer/` | The Windows installer (an Inno Setup script, and the script that builds it), and the Linux and Mac packages |
| `build.rs` | The exe's icon (`data/icon.ico`, which is `data/icon.svg` at each size Windows uses), and the `fonts` folder beside the exe, which has to stay there |
| `pack/` | Builds the app package: draws the Start menu and taskbar icons, writes the manifest, packs and signs |

## Trying it in a test profile

```
set ROADMAP_DATA_DIR=C:\temp\roadmap-test   &:: separate, empty profile
set ROADMAP_THEME=studio                    &:: or nodes, sketch, bold
set ROADMAP_FAKE_CLIPBOARD=1                &:: leave the real clipboard alone
set ROADMAP_SCRIPT=select:1;do:edit         &:: do things without the mouse: see src/script.rs
set ROADMAP_EXPORT=C:\temp\out.md           &:: or .png or .canvas: export, then quit
roadmap.exe
```

The macOS and Linux version has more steps (`src/skia/trial.rs`: clicks, keys, typing, pictures), and can do them without opening a window:

```
ROADMAP_UNSEEN=1440x900 ROADMAP_SCRIPT="press:32;type:Hello;shot:out.png" roadmap
```
