# Desktop Cards: Desktop Icon Organizer for Windows 11

Your Windows 11 desktop, in order. Desktop Cards groups the files on your desktop into neat glass cards. It is one small program written in Rust, works offline and has no AI features. Automatic update checks use GitHub and can be turned off.

Desktop Cards was called My Fences up to version 1.1.2. It is the same app: your setup is kept, and some folders and file names still say MyFences so that installed copies keep updating.

**[See it and try a small demo](https://ahsan.live/desktopcards/)** · **[Watch the 51-second story](https://ahsan.live/desktopcards/#story)**

![A Windows desktop with cards for files, a Downloads folder, tasks and a calendar](assets/desktop.webp)

## Install

Paste this line into Command Prompt (or PowerShell) and press Enter. It needs no administrator rights.

```bat
powershell -c "irm https://raw.githubusercontent.com/innoce9t/desktop-cards/main/install.ps1 | iex"
```

It downloads the [latest release](https://github.com/innoce9t/desktop-cards/releases/latest), checks it against its SHA-256, puts it in `%LOCALAPPDATA%\Programs\MyFences`, adds it to the Start menu and opens it. Run the line again to update; your cards are kept. You can read [what it does](install.ps1) first.

Or download `MyFences.exe` from the release page and open it. The app isn't code-signed, so Windows may then show a SmartScreen warning.

To remove it: `powershell -c "irm https://raw.githubusercontent.com/innoce9t/desktop-cards/main/uninstall.ps1 | iex"`. Your files are not touched.

![Files on a messy desktop sorting into cards](assets/tidy.webp)

*An animation of drawing a card and letting rules sort the rest.*

## Two-card starter

On a new installation, **Applications** and **Files and Folders** appear along the right side of the primary work area. Desktop Cards groups the visible items on your personal Desktop once and hides their originals while managed. Folder shortcuts go with files. New shared Public Desktop items stay outside the starter to avoid changing other accounts.

To try this with an existing layout, right-click a card and select **Workspace → New from two-card template**. This creates a separate workspace. Cards shown everywhere stay shared. The template includes previously managed Desktop shortcuts, including managed public ones. Use rules for ongoing automatic sorting.

## Chameleon and desktop anchoring

Right-click a card and select **Chameleon → Enable Chameleon**. Choose an opacity from 0% to 100% in 10% steps and apply it to cards, loose icons, or both. Hover and active desktop reveals work independently. **Exclude this card** keeps its regular look. Show on top temporarily restores full visibility. If you set 0% with both reveals disabled, use the tray menu to turn Chameleon off.

Cards use the local wallpaper color for icon tint and fade the entire panel. Loose icons blend through a click-through layer painted by Windows. Third-party live wallpaper or desktop replacements may look different. With multiple backgrounds the tint assumes the system wallpaper fills each monitor.

**Native desktop anchoring** is on by default. Desktop Cards uses the Explorer icon host as the Win32 owner of each popup and keeps the panel above the desktop. Turning it off uses window ordering alone.

## Updates

Desktop Cards checks GitHub for a new release when it starts and once a day while it runs. It downloads it in the background to `%LOCALAPPDATA%\MyFences\updates`, and installs it the next time Desktop Cards starts, for example after a restart of your PC. Your cards and settings stay as they are. Turn this off under **Updates → Automatically download updates**; **Check now** works either way.

An update is installed only if it is signed with the Desktop Cards release key, whose public half is built into the app, so a changed or damaged download is never run. A copy you keep outside the install folder is never replaced; it tells you where the new version is.

For maintainers: pushing a tag that matches Cargo.toml, such as `v1.1.0`, runs [the release workflow](.github/workflows/release.yml). A GitHub-hosted runner tests and builds the app, signs it with the `MF_SIGNING_KEY` repository secret, checks that signature with the app it just built, adds a GitHub provenance attestation, and publishes MyFences.exe with its `.sha256`, `.sig` and `.jsonl` files. These are not a Windows Authenticode certificate.

## Upgrading from 0.2

Settings live in `%LOCALAPPDATA%\MyFences\workspaces-v2.json`; every save keeps the previous file as `workspaces-v2.bak`. On first run it is made from `workspaces-v1.json` (1.0's four fixed workspaces, of which ones never used are left out) or from 0.2's `layout.json`. Older files are left unchanged.

## Hover

Cards can be made as small as one icon wide and one row high. Their scrollbar is a thin pill that brightens on hover; drag it, or click above or below it to page.

A card's **···** menu button shows only while the pointer is over the card. Under **Appearance → When not hovered** a card can fade to 90% … 0% when the pointer leaves it (0% means it shows only on hover), and comes back to full view when the pointer returns. **Use this for all cards** copies the setting to every card.

## Workspaces

A workspace is a set of cards. The chip at the top of the desktop names the one you are in; click it to switch, create, rename or delete workspaces, link one to an app ("open this workspace when Steam is in front"), and save or restore layouts. **Ctrl+Alt+Up** shows every workspace side by side with a small map of its cards (arrow keys or the mouse to pick, Enter or a click to switch, Esc to close); **Ctrl+Alt+1** to **9** jump to a workspace and **Ctrl+Alt+Left / Right** step through them; the name shows briefly in the middle of the screen. A card set to **Show this card in all workspaces** (card menu, Workspace) comes along on every switch. The chip can be hidden from its menu and brought back in Settings.

## Desktop

| Action | Result |
|---|---|
| Right-drag on empty desktop | Draw a new card |
| Drag a rectangle over cards | Select them; moving one moves all. Click the desktop to let go |
| Double-click empty desktop | Hide or show (cards, loose icons or both: see Hiding) |
| Ctrl+Alt+F | Dashboard |
| Ctrl+Alt+H | Hide or show |
| Ctrl+Alt+Down | Show on top: cards above your windows, until you open something, press Esc or go to another window |
| Ctrl+Alt+P | Privacy mode |
| Ctrl+Alt+D, then drag with the left button | Draw a card |
| Ctrl+Z / Ctrl+Y (card focused) | Undo / redo |
| Ctrl+F (folder card focused) | Search the folder |
| Ctrl+mouse wheel on a card | Icon size |

A right-click without dragging still opens the normal desktop menu. Gestures can be turned off under Settings.

## Cards

Add one from the tray menu or by right-dragging on the desktop. Drag the header to move: near a screen edge the card stops at the gap (16 px by default), and pushed further it sits flush against the edge; near another card it lines up beside it at the gap, or with its edges. Double-click the header to roll a card up to its title, or drop it flush on the top or bottom screen edge; it opens while you point at it (at once, after a pause, on a click or never: see Behavior), upwards from the bottom edge. Pull the edges to resize; the size goes in whole icon rows and columns. Drop files or folders from Explorer, and drag icons between cards. Removing an item never deletes the file.

Drop a card on another card's title to stack them as tabs; the title lights up when it will. Each tab is still its own card, with its own files or folder. Click a tab to bring it to the front, drag the front tab to move the stack, and drag any other tab off the title (or use **Take tab out** in the **...** menu) to separate it again.

A folder card opens subfolders inside itself: the arrow in its title or Backspace goes up, Shift with either goes all the way back, and the magnifier searches. Any card can show icons, a list, or details with date, type and size.

**Network folders** (a NAS, a share on another PC, a mapped drive) go in a card too: **...** > **Shows** > **Network folder...** and type an address such as `\\nas\media`, or pick one with **A folder's contents...**. They are read in the background, so a slow or switched-off server never holds the cards up. While it is away the card keeps showing the files it last saw, with "offline" in its title, and tries again every 30 seconds. If the server wants a password, click the card and sign in through File Explorer; Desktop Cards never sees or stores it. These cards show up to 1,000 items (search looks through all of them) and use the standard icon for each file type.

The **...** menu has sorting (name, type, date, size, most opened), **Shows** (the files you add, or one folder's contents, live), widgets (calendar, note, tasks, system resources, quick actions; click a note or task card to edit its text) and appearance (theme, color, glass brightness, glass frost, corners, outline, shadow, rows or columns, spacing, font, title icon, icon tint, title always, on hover or hidden). It can also copy and paste a style, reset it to the default look, lock the position and size, and keep a card visible when the rest hides. In the dark theme cards are glass that blurs whatever is behind them; the light theme is a solid surface.

## Dashboard

- **Rules** add new files from a folder to a card. Files are never moved. A rule can have one more condition (name starts with, ends with or is, what a shortcut opens, size, age). A file goes to the first rule it matches; change the order with Move up and Move down, and use **Run on existing files** for files that are already there.
- **Workspaces** lists your workspaces, with their app links and saved layouts.
- **Appearance** sets the look new cards get, and can apply it to all cards.
- **Behavior** has rolling up, single-click opening and browsing inside cards.
- **Hiding** chooses what hides, hides an unused desktop, and fades cards while another app is in front.
- **Privacy** covers names, icons and titles until you point at a card.
- **Backups** keeps a copy of everything for each of the last 7 days (in `%LOCALAPPDATA%\MyFences\backups`). Restoring one first saves what you have now. Cards also remember their places for each screen setup; on a new one they keep their positions or scale.
- **Settings** covers snapping (and the gap between cards), resizing in whole icons, animations, gestures, start with Windows and the desktop menu entry.

## Hidden Desktop originals

"Hide the Desktop originals of files on cards" sets the Windows Hidden attribute on items on your personal Desktop, which also affects File Explorer. Exit from the tray to restore them. If the app crashes, start it again and exit normally, and keep `hidden.json` for recovery.

## Desktop replacements

Apps such as rustyfiles keep a full-screen window just above the Windows desktop. Desktop Cards treats it as part of the desktop: cards stay above it, and the gestures work on it. The gestures can only see Explorer's icons, so dragging from an item that only the other app draws counts as empty desktop.

## Limits

- If the app crashes while loose icons are hidden, start it again to bring them back.
- Color and brightness have no effect on "Soft blur" glass while you point at it; Windows ignores them there.
- Draw and double-click gestures use a mouse hook, and may miss when an app running as administrator is in front.
- If Explorer is unavailable, native ownership waits for it to return. Click the tray icon to bring covered cards forward.
- A rule cannot check what a shortcut opens when the shortcut is on a network folder.
- Title emoji are drawn in one color.

## Development

Stable Rust, Windows x64 MSVC toolchain.

```powershell
cargo test --release
./tests/update.ps1
cargo build --release
```

`./store/build.ps1` makes the unsigned Microsoft Store package (it needs the Windows SDK). The Store version leaves updates to the Store and has no desktop menu entry.

One extra test needs visible desktop icons: `cargo test --release -- --ignored`.

## License

Desktop Cards is free and open source under the [MIT licence](LICENSE): use it, change it and share it, as long as you keep the copyright notice. Notices for the work it builds on are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
