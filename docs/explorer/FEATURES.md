# Smooth Explorer: features

What Windows Explorer does, in the order it gets built. Notes come after all of it.

`[x]` works, `[~]` works in part (what is missing is named). Windows itself does everything that changes a file.
Run it: `cargo build -p smooth-explorer --profile fast`, then `target\fast\smooth-files.exe [folder]`. How it looks: [islands.png](islands.png).

## 1. Browse
- [x] Resizable window: maximise, several windows, remembers size and place
- [~] Tabs: new, close. Missing: reorder, reopen closed
- [x] Back, forward, up, refresh; breadcrumb that turns into an editable path
- [~] Sidebar: Home, Gallery, known folders, This PC, drives with free space. Missing: own pins, network, Recycle Bin
- [~] Views: details, small to extra-large icons. Missing: list, tiles
- [~] Sort, filter. Missing: groups, choosing and resizing columns, remembering per folder
- [x] Live updates when files change on disk
- [~] Hidden files. Extensions always show. Missing: check boxes
- [ ] Search in the folder and through the Windows index; Ctrl+P to jump to any file

## 2. Look at files
- [~] Icons and thumbnails. Missing: OneDrive status marks
- [~] Preview: whatever Windows has a thumbnail for. Missing: real previews of images, text, code, PDF, video, audio
- [x] Details pane and Properties

## 3. Act on files
- [~] Multi-select: Ctrl, Shift, drag a box, select all. Missing: invert
- [~] Cut, copy, paste, inline rename, new folder; duplicate by pasting into the same folder. Missing: batch rename, new file
- [~] Delete to Recycle Bin; undo for all of these, never touching what was there before. Missing: permanent delete, redo
- [~] Copy progress, pause, cancel, name conflicts, administrator prompts: the dialogs Windows has. Missing: our own look, and trying each of them
- [~] Drag and drop between folders, tabs, the sidebar, the path and other programs; Ctrl copies, Shift moves. Missing: the menu of the right button, links, things that are no files yet (mail attachments)
- [~] Right-click menu. Missing: entries other programs add
- [~] Copy as path. Missing: open with, share, shortcuts, ZIP and extract
- [ ] Map network drives, eject, format; restore and empty Recycle Bin

## 4. Belong to the system
- [ ] Win+E and "Open folder" from other programs, both optional and reversible
- [ ] Every Explorer keyboard shortcut; screen readers; light, dark, contrast themes
- [ ] Long paths, Unicode names, folders of 100,000 files

## 5. Notes, last
- [ ] Markdown editor with live formatting, Edit and Read
- [ ] `[[links]]`, backlinks, tags, graph
- [ ] Plain `.md` files on disk, usable in Obsidian at the same time

## Out of scope
- Replacing the desktop, or the open and save dialogs of other programs
- Removing Windows Explorer
