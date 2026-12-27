<p align="center"><img src="docs/explorer/tour.webp" width="100%" alt="A tour: a picture in the details, a new folder, the filter, the list, a note with tasks and links"></p>

# Isles

A file explorer for Windows 11 made of floating glass islands, with Markdown notes on top.
I liked [Smooth](https://github.com/fursonek/smooth) and wanted a file explorer that looks and feels like it, for daily use.

## Tracker

| | Feature | State |
|---|---|---|
| 1 | **Glass window**: tabs, path, sidebar, details, dark and light | ✅ Done |
| 2 | **Browse**: icons and list, sort, filter, thumbnails, live updates | ✅ Done |
| 3 | **File actions**: copy, move, rename, new folder, Recycle Bin, undo | ✅ Done |
| 4 | **Drag and drop**: folders, tabs, sidebar, other programs | ✅ Done |
| 5 | **Default explorer**: the File Explorer icon, Smooth's search, Win+E and other programs open here | ✅ Done |
| 6 | **Markdown editor**: live formatting, tasks, pictures, autosave | ✅ Done |
| 7 | **Linked notes**: `[[links]]`, backlinks, outline | ✅ Done |
| 8 | **Workspaces and pins**: keep files and folders from anywhere together at the side | ✅ Done |
| 9 | **Read a note with one click**: it shows in the details, tasks can be ticked there | ✅ Done |
| 10 | **Search**: whole folders, Ctrl+P to jump to any file | ✅ Done |
| 11 | **Previews**: images, text, code, PDF, video, sound in the details pane | ✅ Done |
| 12 | **Tags and graph** of all notes | ⬜ Planned |
| 13 | **The rest of Explorer**: ZIP, open with, network drives, Recycle Bin view | ⬜ Planned |

Every detail, including what is still missing in the finished parts: [FEATURES.md](docs/explorer/FEATURES.md).

## Pictures

<p align="center"><img src="docs/explorer/files.webp" width="100%" alt="Files: thumbnails, details and what can be done with a selection"></p>

<p align="center"><img src="docs/explorer/spaces.webp" width="100%" alt="A workspace: files from several places together, and a note read in the details"></p>

<p align="center"><img src="docs/explorer/find.webp" width="100%" alt="Going to a file by a few letters, and code read in the details"></p>

<p align="center"><img src="docs/explorer/notes.webp" width="100%" alt="A note: live formatting, tasks, pictures, links and what links back"></p>

<p align="center"><img src="docs/explorer/light.webp" width="100%" alt="Light theme: the list and its menu"></p>

The program is real; the files, drives and wallpapers are made up. The wallpapers are drawn with the silk from Smooth's [film](film).

## The plan

1. Do what Windows Explorer does every day, in this look.
2. Become the explorer that opens everywhere Windows lets one, and be easy to switch off again.
3. Put notes on top: plain `.md` files in normal folders, which Obsidian can open at the same time.
4. Fill in what is left of Explorer.

## Run it

Download `isles.exe` from the [releases](https://github.com/meghjagad007/Isles/releases) and start it. It needs Windows 11.
It is not signed, so Windows may warn the first time; `SHA256SUMS.txt` has its checksum. What is new: [CHANGELOG.md](docs/explorer/CHANGELOG.md).

To build it yourself you need [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```
cargo build -p isles --profile fast
target\fast\isles.exe [folder or note]
```

To open folders here from everywhere, right-click the empty space in a folder and choose **Open all folders here**.
The same again gives them back to Windows Explorer. From a terminal: `isles.exe --default` and `--no-default`.
This also copies the program to `%LOCALAPPDATA%\Programs\Isles` and adds it to Start.
To remove it, switch that off, then delete that folder and the Start entry. Pins and settings are in `%LOCALAPPDATA%\Smooth`.
It is set for your user only. Open and save dialogs, programs that start `explorer.exe` with a folder or "Show in folder", the Recycle Bin and the Control Panel stay with Windows.

## Credit

This is a changed version of **[Smooth](https://github.com/fursonek/smooth)** by [fursonek](https://github.com/fursonek)
and [its contributors](https://github.com/fursonek/smooth/graphs/contributors), taken at version 0.6.0 in December 2026.
The glass, the movement, the drawing and the Windows groundwork are theirs, and their whole history is kept here.
What I added is the explorer in [`crates/explorer`](crates/explorer), with small additions in `crates/compose` and `crates/platform`.
Smooth's own introduction is in [SMOOTH.md](SMOOTH.md). If you like the look, get Smooth and star it.

This project is not affiliated with Smooth. Please do not take problems with it to them.

## License

[GPL-3.0](LICENSE), like Smooth.

## Contributions

This is a personal project, so I do not take issues or pull requests. You are free to fork it under the license.
