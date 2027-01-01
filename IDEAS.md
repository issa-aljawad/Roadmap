# Improvements and future features

Review of the code and README, 2026-11-30, updated 2027-01-02 for the themes (0.3.0). Tick items off as they're done.

## Fix first

- [x] **Start using git.** On GitHub since 0.3.0.
- [x] **Size cards from the real text.** Card height is guessed from character counts (`src/space.rs`, `est_lines` / `text_lines` / `auto_h`, e.g. "a title character is about 12.6 px wide"). Works for Latin text, goes wrong for Arabic, right-to-left text, emoji, Chinese/Japanese, or another font: text gets cut off or leaves gaps. Measured with DirectWrite now.
- [ ] **Clean up the images folder.** Every picture is copied into `%APPDATA%\Roadmap\images`, but nothing deletes them. Deleted cards, replaced images and deleted roadmaps leave files behind. On startup, remove any image no roadmap uses.
- [x] **Add tests for the canvas.** The logic now lives in `src/app.rs`, apart from the window, with tests that drag, wire, resize, copy and undo.
- [ ] **Don't lose a damaged file.** A roadmap file cut short opens as a blank roadmap without a word. Say so, and keep the file.
- [ ] **Two windows at once.** Opening Roadmap twice lets one window save over the other.
- [x] **Decide about the hidden timeline.** Its leftovers are gone from the code. Dates and lanes already in a file stay there, untouched.

## Features that fit what it already is

- [ ] **Obsidian Canvas export and import (top pick).** Export is done; import is still to do. Obsidian's `.canvas` files use JSON Canvas, an open format of cards and connections. Its connections record which side they leave from and arrive at, so cards and four-sided wires map onto it almost one-to-one. A real two-way bridge with Obsidian, beyond the Markdown + Mermaid export.
- [x] **Groups / frames.** Named boxes around a set of cards ("Phase 1", "Research") that move together and can be folded up. The most useful thing missing for big maps.
- [ ] **Labels on connections.** "blocks", "then", "if yes". Right now a wire can't say what it means.
- [x] **Progress that adds up.** A card shows "3 of 7 done" for the cards below it. Turns the done checkbox into roadmap tracking without bringing dates back.
- [x] **Themes.** Studio dark, Node studio, Sketchbook and Bold blocks, each with its own colours, letters, cards and layout.
- [ ] **Search and jump.** Spotlight already finds cards. Add match highlighting, step through results with the camera gliding along, filter by colour or done/not done.
- [ ] **More card types, one at a time:**
  - [ ] **Checklist**: ticks inside one card.
  - [ ] **Link**: a URL with its page title, or an Obsidian note link (`obsidian://` or `[[Note]]`) that opens the note.
  - [ ] **Sticky note**: on the "not copied yet" list from Spaces.
- [x] **Basic formatting in descriptions.** Bold, bullet lists, inline code and links, shown on the card. Matches how Obsidian users write.
- [ ] **Lining up while dragging.** Snap-to guides when a card lines up with its neighbours, and even spacing.
- [ ] **Presentation mode.** Step through the cards following the wires top to bottom, the camera gliding from one to the next.
- [ ] **More export formats.** SVG or PDF so pictures stay sharp at any size, and exporting just the selected cards.

## Later

- [ ] **macOS and Linux.** The window, the drawing and the text measuring use Windows' own parts (WinUI, Direct2D, DirectWrite), so those would have to be written again with something that runs everywhere.
- [ ] **Folder sync with an Obsidian vault.** Watch a vault folder and keep a `.canvas` or `.md` file there up to date while editing.
- [ ] **Several pages per roadmap.** Also from Spaces.
- [ ] **Cheaper undo.** Each undo step stores a full copy of the roadmap (`src/app.rs`). Fine now, slow with large maps. Store only what changed.

## Suggested order

1. Don't lose a damaged file
2. Two windows at once
3. Clean up the images folder
4. Obsidian Canvas import

The first three make it safe; the last makes it a real partner to Obsidian.
