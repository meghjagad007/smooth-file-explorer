<p align="center"><img src="docs/explorer/tour.webp" width="100%" alt="A tour: a picture in the details, a new folder, the filter, the list, a note written in the details"></p>

# Smooth File Explorer

My own version of [Smooth](https://github.com/fursonek/smooth) with a file explorer for Windows 11 in it, set up the way I like it.
Smooth is a taskbar, launcher and Alt+Tab made of glass. I liked it so much that I wanted my files to look and feel the same, with Markdown notes on top.

**Up to date with Smooth 0.7.2**, its latest version, as of January 2027. What that brought is in [Smooth's changelog](CHANGELOG.md), and what is new in the explorer in [its own](docs/explorer/CHANGELOG.md).

It is small and quick, like Smooth: one file of 2.1 MB, a window in about an eighth of a second, 30 to 70 MB of memory, and no work for the processor while nothing happens.
Measured on my PC, from starting the program until its window shows.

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
| 9 | **Read and write a note with one click**: it shows in the details, and a click on its words starts writing there | ✅ Done |
| 10 | **Search**: whole folders, Ctrl+P to jump to any file | ✅ Done |
| 11 | **Previews**: images, text, code, PDF, video, sound in the details pane | ✅ Done |
| 12 | **Settings** in Smooth's own settings window: top bar as islands or a plain bar, rows, one click, start folder and more | ✅ Done |
| 13 | **ZIP files, Open with, Terminal**, new text files | ✅ Done |
| 14 | **Tags and graph** of all notes | ⬜ Planned |
| 15 | **The rest of Explorer**: network drives, Recycle Bin view | ⬜ Planned |

Every detail, including what is still missing in the finished parts: [FEATURES.md](docs/explorer/FEATURES.md).

## Pictures

<p align="center"><img src="docs/explorer/files.webp" width="100%" alt="Files: thumbnails, details and what can be done with a selection"></p>

Select a note and click its words to write in it, right there. It is saved as you type, and the arrows at the top open it in full:

<p align="center"><img src="docs/explorer/beside.webp" width="100%" alt="Writing a note in the details: a sentence, a ticked task and a new one, then the next note"></p>

A workspace keeps files and folders from different places together. Drag them in and open it; nothing is moved or copied:

<p align="center"><img src="docs/explorer/workspace.webp" width="100%" alt="Making a workspace: dragging a note, a picture and a folder in, one more from another folder, then opening it"></p>

<p align="center"><img src="docs/explorer/spaces.webp" width="100%" alt="A workspace: files from several places together, and a note read in the details"></p>

<p align="center"><img src="docs/explorer/find.webp" width="100%" alt="Going to a file by a few letters, and code read in the details"></p>

<p align="center"><img src="docs/explorer/notes.webp" width="100%" alt="A note: live formatting, tasks, pictures, links and what links back"></p>

<p align="center"><img src="docs/explorer/light.webp" width="100%" alt="Light theme: the list and its menu"></p>

The top can be islands, one piece of glass, or a plain bar along the window:

<p align="center"><img src="docs/explorer/bars.webp" width="100%" alt="The top bar as islands, as one piece, and as a plain bar"></p>

This and the rest is chosen on a page of its own in Smooth's settings window, and open windows follow at once:

<p align="center"><img src="docs/explorer/settings.webp" width="80%" alt="The page of the file explorer in the settings of Smooth"></p>

The program is real; the files, drives and wallpapers are made up. The wallpapers are drawn with the silk from Smooth's [film](film).

## The plan

1. Do what Windows Explorer does every day, in this look.
2. Become the explorer that opens everywhere Windows lets one, and be easy to switch off again.
3. Put notes on top: plain `.md` files in normal folders, which Obsidian can open at the same time.
4. Fill in what is left of Explorer.

## Run it

Download `smooth-file-explorer.exe` from the [releases](https://github.com/meghjagad007/smooth-file-explorer/releases) and start it. It needs Windows 11 and works on its own.
The `smooth.exe` next to it is the Smooth it was built with, with the page for the file explorer in its settings. Smooth from its own releases works too, without that page.
It is not signed, so Windows may warn the first time; `SHA256SUMS.txt` has its checksum. What is new: [CHANGELOG.md](docs/explorer/CHANGELOG.md).

To build it yourself you need [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```
cargo build -p smooth-file-explorer -p smooth-shell --profile fast
target\fast\smooth-file-explorer.exe [folder or note]
```

To open folders here from everywhere, right-click the empty space in a folder and choose **Open all folders here**.
The same again gives them back to Windows Explorer. From a terminal: `smooth-file-explorer.exe --default` and `--no-default`.
This also copies the program to `%LOCALAPPDATA%\Programs\Smooth File Explorer` and adds it to Start.
To remove it, switch that off, then delete that folder and the Start entry. Pins and settings are in `%LOCALAPPDATA%\Smooth`.
It is set for your user only. Open and save dialogs, programs that start `explorer.exe` with a folder or "Show in folder", the Recycle Bin and the Control Panel stay with Windows.

## Credit

This is a changed version of **[Smooth](https://github.com/fursonek/smooth)** by [fursonek](https://github.com/fursonek)
and [its contributors](https://github.com/fursonek/smooth/graphs/contributors), first taken at version 0.6.0 in December 2026 and now at **version 0.7.2**.
The glass, the movement, the drawing and the Windows groundwork are theirs, and their whole history is kept here.
What I added is the explorer in [`crates/explorer`](crates/explorer), its page in Smooth's settings, and small additions in `crates/compose`, `crates/core` and `crates/platform`.
Smooth's own introduction is in [SMOOTH.md](SMOOTH.md). If you like the look, get Smooth and star it.

This is a personal version and not affiliated with Smooth or Microsoft. Please do not take problems with it to them.

## License

[GPL-3.0](LICENSE), like Smooth.

## Contributions

Found a problem or have an idea? [Open an issue](https://github.com/meghjagad007/smooth-file-explorer/issues). Please say which version of the explorer and of Windows you have, and what you did before it happened.

This is a personal project, so answers can take a while and I do not take pull requests. You are free to fork it under the license.
