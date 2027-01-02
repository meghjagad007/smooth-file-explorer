# Smooth File Explorer: features

What Windows Explorer does, and notes.

`[x]` works, `[~]` works in part (what is missing is named). Windows itself does everything that changes a file.
Run it: `cargo build -p smooth-file-explorer --profile fast`, then `target\fast\smooth-file-explorer.exe [folder]`. How it looks: [tour.webp](tour.webp).

## 1. Browse
- [x] Resizable window: maximise, several windows, remembers size and place
- [x] Tabs: new, close, drag to reorder, reopen closed (Ctrl+Shift+T)
- [x] Back, forward, up, refresh; breadcrumb that turns into an editable path
- [~] Sidebar: Home, Gallery, pins, workspaces, This PC, drives with free space. Missing: network, Recycle Bin
- [x] Pins: pin and unpin files and folders, drag to reorder; they follow what is renamed or moved here
- [x] Workspaces: files and folders from anywhere, kept together. Nothing is moved or copied, and taking something out never deletes it
- [x] Both sides can be made wider, narrower or hidden (Ctrl+B, Alt+P)
- [x] Settings in Smooth: top bar, rows, endings, folders first, start folder, new tabs, one click, previews, deep search
- [~] Views: details, small to extra-large icons. Missing: list, tiles
- [~] Sort, filter. The next window sorts the same way. Missing: groups, choosing and resizing columns, remembering per folder
- [x] Live updates when files change on disk
- [~] Hidden files, name endings on or off. Missing: check boxes
- [x] Search: names in the folder and in all below it, and words inside of notes. Home and This PC ask the index of Windows
- [x] Ctrl+P goes to a file by a few letters: recent ones, pins, workspaces, all below this folder, and the index of Windows

## 2. Look at files
- [~] Icons and thumbnails. Missing: OneDrive status marks
- [x] A note selected with one click reads in the details: tick its tasks, follow its links, and click its words (or press Ctrl+E) to write there
- [~] Preview with one click: images, text and code in colour, the first pages of a PDF, video and sound that play in the details. Missing: Office files, zooming into images
- [x] Files that are only online are not fetched for a preview
- [x] Details pane and Properties

## 3. Act on files
- [x] Multi-select: Ctrl, Shift, drag a box, select all, invert (Ctrl+Shift+A)
- [~] Cut, copy, paste, inline rename, new folder, new text file; duplicate by pasting into the same folder. Missing: batch rename
- [~] Delete to Recycle Bin; undo for all of these, never touching what was there before. Missing: permanent delete, redo
- [~] Copy progress, pause, cancel, name conflicts, administrator prompts: the dialogs Windows has. Missing: our own look, and trying each of them
- [~] Drag and drop between folders, tabs, the sidebar, the path and other programs; Ctrl copies, Shift moves. Missing: the menu of the right button, links, things that are no files yet (mail attachments)
- [~] Right-click menu, also by keyboard. Missing: entries other programs add
- [x] Pack into a ZIP file; unpack ZIP, 7z, RAR and TAR into a new folder. What came from the internet still says so afterwards
- [~] Copy as path, open with, open in Terminal. Missing: share, shortcuts
- [ ] Map network drives, eject, format; restore and empty Recycle Bin

## 4. Belong to the system
- [~] The File Explorer icon, folders from Smooth's search, Win+E and other programs open here; optional, reversible, for one user. Missing: "Show in folder" of programs that ask Windows Explorer by name
- [ ] Every Explorer keyboard shortcut; screen readers; light, dark, contrast themes
- [ ] Long paths, Unicode names, folders of 100,000 files

## 5. Notes
- [~] Markdown editor with live formatting, Edit and Read, find, autosave; a note that another program changed meanwhile is never overwritten. Missing: tables as tables, folding, spelling, replace, typing helpers for Asian languages
- [~] `[[links]]` that open or make a note, backlinks, outline. Missing: links that follow a renamed note, suggestions while typing, going to a heading, a list of tags, graph
- [x] Plain `.md` files on disk, usable in Obsidian at the same time

## Out of scope
- Replacing the desktop, or the open and save dialogs of other programs
- Removing Windows Explorer
