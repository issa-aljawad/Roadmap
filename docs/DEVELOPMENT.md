# Development

## Build

Rust 1.95 or newer (MSVC), and the Windows App Runtime 2.x to run. `pack` also needs the Windows SDK.

WinUI comes from Microsoft's [windows-reactor](https://github.com/microsoft/windows-rs) and its sister crates. They're previews that still change between versions, so `Cargo.toml` pins them.

```
cargo build            # target\debug\roadmap.exe
cargo test             # the model, layout, text, export, and using the canvas
cargo run --release
cargo run -p pack      # release build + app package: dist\Roadmap-<version>.msix
```

## The installer

```
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

makes `dist\Roadmap-<version>-windows-x64-setup.exe`, the one in the releases. It needs [Inno Setup 7](https://jrsoftware.org/isinfo.php).

It builds with the `self-contained` feature, which puts WinUI beside the exe, so the app doesn't need the Windows App Runtime. It installs for the current user in `%LOCALAPPDATA%\Programs\Roadmap`, with a Start menu entry and an entry in *Settings → Apps*. Uninstalling leaves the roadmaps in `%APPDATA%\Roadmap`.

To release a version: raise `version` in `Cargo.toml` (and the version in the README), run the script, then

```
gh release create v<version> dist\Roadmap-<version>-windows-x64-setup.exe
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
| `src/ui.rs` | The window in WinUI, laid out for each theme: title bar or tabs, list of roadmaps, themes, tools, editing on the card, menus, dialogs |
| `src/theme.rs` | The four themes: colours, letters, sizes, and how each kind of card looks. Its tests check that text can be read on every colour |
| `src/skin.rs`, `src/xaml.rs` | Restyling WinUI's buttons, text boxes, menus and dialogs to match the theme |
| `src/model.rs` | Roadmaps, cards, connections, groups |
| `src/space.rs` | The space's geometry: camera, cards, ports, wires, tidying, overview map |
| `src/space_draw.rs` | Painting the space, in each theme |
| `src/gfx.rs` | Colours and drawing with Direct2D |
| `src/text.rs` | Cards' text: measuring and wrapping it with DirectWrite, Markdown, drawing it |
| `src/progress.rs` | What's done, what's up next, and each heading's own steps |
| `src/images.rs`, `src/clip.rs` | Pictures for image cards; the clipboard |
| `src/export.rs` | Obsidian canvas, Markdown + Mermaid, PNG |
| `src/store.rs` | Files and settings |
| `src/win.rs`, `src/wheel.rs`, `src/island.rs` | Bits of Windows that windows-reactor doesn't cover: caret, closing, mouse wheel |
| `data/fonts/` | The themes' fonts: Inter, IBM Plex Sans, Caveat and Archivo, renamed "Roadmap …" and with their own line heights. All under the SIL Open Font License; the licences are beside them |
| `docs/` | This page, and the README's pictures |
| `data/icons/` | An icon for each theme. Sketchbook's is the app's (`data/icon.svg`); `old.svg` is the one before |
| `installer/` | The Windows installer: an Inno Setup script, and the script that builds it |
| `build.rs` | The exe's icon (`data/icon.ico`, which is `data/icon.svg` at each size Windows uses), and the `fonts` folder beside the exe, which has to stay there |
| `pack/` | Builds the app package: draws the Start menu and taskbar icons, writes the manifest, packs and signs |

## Trying it in a test profile

```
set ROADMAP_DATA_DIR=C:\temp\roadmap-test   &:: separate, empty profile
set ROADMAP_THEME=studio                    &:: or nodes, sketch, bold
set ROADMAP_FAKE_CLIPBOARD=1                &:: leave the real clipboard alone
set ROADMAP_SCRIPT=select:1;do:edit         &:: do things without the mouse: see script_step in src/ui.rs
set ROADMAP_EXPORT=C:\temp\out.md           &:: or .png or .canvas: export, then quit
roadmap.exe
```
