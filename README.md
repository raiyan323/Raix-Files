# Raix Files
Rust + Slint Linux file manager starter. NixOS development shell included.

## Run
From the project directory:
```
git init # only if not already in a Git repository
 git add -N flake.nix
nix develop
cargo run --release
```
If the folder is already inside a Git repository, add all project files with `git add -N .` before `nix develop`. Alternatively `nix develop path:.` works without Git tracking.

## Features
Folder browsing, path entry (including ~/), history, sidebar, hidden files, refresh, double-click to open, create folder, rename, move to trash. Single selection. No copy/paste, tabs, live watcher or thumbnails yet.

## Icons
Reads ~/.local/share/icons/Raix-Icons/scalable/{places,mimetypes,apps,actions} first, then searches hicolor in XDG_DATA_DIRS and /run/current-system/sw/share/icons. Uses built-in simple fallback if missing. Refresh clears icon cache. Icon mapping is extension-based; special folders match English names. The app does not change your existing icon theme.

## Notes
Trash uses the OS trash implementation; errors are shown in the status bar. The app does not permanently delete files. This is a starter, not a full Dolphin replacement. Build has not been tested in this environment. If Slint reports a compiler error, share the full output.
