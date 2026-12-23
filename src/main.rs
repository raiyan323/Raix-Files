slint::include_modules!();

use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};
use std::{cell::RefCell, collections::HashMap, fs, io, path::{Path, PathBuf}, rc::Rc};
use trash::{os_limited, TrashItem};

#[derive(Clone)]
struct Entry { name: String, path: PathBuf, dir: bool, trash: Option<TrashItem> }

#[derive(Default)]
struct State {
    path: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    all: Vec<Entry>,
    shown: Vec<usize>,
    clip: Option<(Vec<PathBuf>, bool)>, // (sources, cut?)
    anchor: usize,
    generation: u64,
}

thread_local!(static STATE: RefCell<State> = Default::default());

fn home() -> PathBuf { dirs::home_dir().unwrap_or_else(|| "/".into()) }

fn resolve(s: &str) -> PathBuf {
    match s {
        "Home" | "~" => home(),
        "Desktop" | "Documents" | "Downloads" | "Pictures" | "Music" | "Videos" => home().join(s),
        _ => s.strip_prefix("~/").map(|r| home().join(r)).unwrap_or_else(|| s.into()),
    }
}

const DOC: &str = "M6 3 H14 L19 8 V21 H6 Z M9 12 H16 M9 16 H16";
const HOME: &str = "M3 11 L12 3 L21 11 M6 9 V21 H18 V9";
const TRASH: &str = "M4 7 H20 M9 7 V4 H15 V7 M6 7 L7 21 H17 L18 7";
const DISK: &str = "M3 7 H21 V17 H3 Z M16 12 H18";

fn glyph(name: &str) -> &'static str {
    match name {
        "Desktop" => "M3 4 H21 V16 H3 Z M8 21 H16 M12 16 V21",
        "Documents" => DOC,
        "Downloads" => "M12 3 V15 M7 10 L12 15 L17 10 M5 20 H19",
        "Music" => "M9 18 V5 L19 3 V16 M5 18 H9 M15 16 H19",
        "Pictures" => "M3 5 H21 V19 H3 Z M5 17 L10 11 L14 15 L16 13 L19 17",
        "Videos" => "M7 5 L19 12 L7 19 Z",
        ".config" => "M4 7 H20 M4 12 H20 M4 17 H20",
        _ => "",
    }
}

// Index ~/.local/share/icons/Raix-Icons once, whatever its folder layout.
fn scan(dir: &Path, depth: u8, map: &mut HashMap<String, (u32, PathBuf)>) {
    for p in fs::read_dir(dir).into_iter().flatten().flatten().map(|d| d.path()) {
        if p.is_dir() { if depth < 5 { scan(&p, depth + 1, map) } continue; }
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        let Some(name) = p.file_stem().and_then(|n| n.to_str()) else { continue };
        let score = match ext {
            "svg" => 10000,
            "png" => p.components().filter_map(|c| c.as_os_str().to_str()?.split('x').next()?.parse().ok()).max().unwrap_or(1),
            _ => continue,
        };
        if map.get(name).map_or(true, |old| score > old.0) { map.insert(name.into(), (score, p.clone())); }
    }
}

thread_local!(static ICONS: HashMap<String, (u32, PathBuf)> = {
    let mut map = HashMap::new();
    scan(&home().join(".local/share/icons/Raix-Icons"), 0, &mut map);
    eprintln!("Raix-Icons: {} icons found", map.len());
    map
});
thread_local!(static CACHE: RefCell<HashMap<PathBuf, Image>> = Default::default());

fn themed(names: &[&str]) -> Option<Image> {
    let path = ICONS.with(|i| names.iter().find_map(|n| i.get(*n).map(|x| x.1.clone())))?;
    CACHE.with_borrow_mut(|c| {
        if !c.contains_key(&path) { c.insert(path.clone(), Image::load_from_path(&path).ok()?); }
        c.get(&path).cloned()
    })
}

fn folder_icon(name: &str) -> Option<Image> {
    let special = match name {
        "Home" => "user-home", "Desktop" => "user-desktop", "Documents" => "folder-documents",
        "Downloads" => "folder-download", "Music" => "folder-music", "Pictures" => "folder-pictures",
        "Videos" => "folder-videos", "Trash" => "user-trash", "Disk" => "drive-harddisk", _ => "folder",
    };
    themed(&[special, "folder"])
}

fn file_icon(ext: &str) -> Option<Image> {
    let kind = match ext {
        "pdf" => "application-pdf",
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" => "package-x-generic",
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => "image-x-generic",
        "mp3" | "wav" | "flac" | "ogg" => "audio-x-generic",
        "mp4" | "mkv" | "webm" | "mov" => "video-x-generic",
        "rs" => "text-rust",
        "c" | "cpp" | "py" | "js" | "ts" | "sh" | "nix" => "text-x-script",
        _ => "text-x-generic",
    };
    themed(&[kind, "text-x-generic", "unknown"])
}

fn item(e: &Entry) -> FileItem {
    let ext = e.path.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    let (r, g, b) = match ext.as_str() {
        "pdf" => (214, 69, 90),
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" => (188, 128, 82),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" => (52, 140, 160),
        "mp3" | "wav" | "flac" | "mp4" | "mkv" | "webm" => (150, 80, 180),
        "rs" | "c" | "cpp" | "py" | "js" | "ts" | "sh" => (62, 60, 130),
        _ => (110, 116, 140),
    };
    let meta = fs::metadata(&e.path).ok();
    let info = if e.trash.is_some() { e.path.to_string_lossy().into_owned() }
        else if e.dir { "Folder".into() }
        else { meta.map(|m| size(m.len())).unwrap_or_default() };
    let icon = if e.dir { folder_icon(&e.name) } else { file_icon(&ext) };
    FileItem {
        sel: false,
        themed: icon.is_some(),
        icon: icon.unwrap_or_default(),
        name: e.name.as_str().into(),
        info: info.into(),
        dir: e.dir,
        glyph: glyph(&e.name).into(),
        badge: ext.chars().take(4).collect::<String>().to_uppercase().into(),
        tint: slint::Color::from_rgb_u8(r, g, b),
    }
}

fn details(app: &App, s: &State, e: Option<&Entry>) {
    let path = e.map_or(s.path.as_path(), |e| e.path.as_path());
    let meta = fs::metadata(path).ok();
    let title = if app.get_trash() && e.is_none() { "Trash".into() }
        else { path.file_name().map_or("Local Disk".into(), |n| n.to_string_lossy().into_owned()) };
    app.set_info_name(title.into());
    app.set_info_path(path.to_string_lossy().as_ref().into());
    app.set_info_size(match &meta {
        Some(m) if m.is_file() => size(m.len()),
        _ if e.is_none() => format!("{} items", s.all.len()),
        _ => "Folder".into(),
    }.into());
    app.set_info_modified(meta.and_then(|m| m.modified().ok())
        .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%d %b %Y, %I:%M %p").to_string())
        .unwrap_or_default().into());
    app.set_free(fs2::available_space(&s.path).map(size).unwrap_or_default().into());
}

fn places() -> ModelRc<Place> {
    let place = |label: &str, path: String, glyph: &str| {
        let icon = folder_icon(if glyph == DISK { "Disk" } else { label });
        Place { label: label.into(), path: path.into(), glyph: glyph.into(), themed: icon.is_some(), icon: icon.unwrap_or_default() }
    };
    let text = |p: PathBuf| p.to_string_lossy().into_owned();
    let mut list = vec![place("Home", text(home()), HOME)];
    for n in ["Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos"] {
        list.push(place(n, text(home().join(n)), glyph(n)));
    }
    list.push(place("Trash", "trash".into(), TRASH));
    list.push(place("Local Disk (/)", "/".into(), DISK));
    let user = std::env::var("USER").unwrap_or_default();
    for base in [format!("/run/media/{user}"), format!("/media/{user}"), "/mnt".into()] {
        for d in fs::read_dir(base).into_iter().flatten().flatten().filter(|d| d.path().is_dir()) {
            list.push(place(&d.file_name().to_string_lossy(), text(d.path()), DISK));
        }
    }
    ModelRc::from(Rc::new(VecModel::from(list)))
}

// Runs on a worker thread, so the window never freezes.
fn read(path: &Path, hidden: bool, in_trash: bool) -> Result<Vec<Entry>, String> {
    let mut list: Vec<Entry> = if in_trash {
        os_limited::list().map_err(|e| e.to_string())?.into_iter().map(|t| {
            let path = t.original_path();
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Entry { name, path, dir: false, trash: Some(t) }
        }).collect()
    } else {
        fs::read_dir(path).map_err(|e| e.to_string())?.flatten().filter_map(|d| {
            let name = d.file_name().to_string_lossy().into_owned();
            if !hidden && name.starts_with('.') { return None; }
            let path = d.path();
            Some(Entry { dir: path.is_dir(), name, path, trash: None })
        }).collect()
    };
    list.sort_by_cached_key(|e| (!e.dir, e.name.to_lowercase()));
    Ok(list)
}

fn render(app: &App, s: &mut State) {
    let q = app.get_query().to_lowercase();
    s.shown = (0..s.all.len()).filter(|&i| s.all[i].name.to_lowercase().contains(&q)).collect();
    match app.get_sort() {
        1 => s.shown.sort_by_cached_key(|&i| (!s.all[i].dir, std::cmp::Reverse(fs::metadata(&s.all[i].path).and_then(|m| m.modified()).ok()))),
        2 => s.shown.sort_by_cached_key(|&i| (!s.all[i].dir, std::cmp::Reverse(fs::metadata(&s.all[i].path).map(|m| m.len()).ok()))),
        _ => {}
    }
    let items: Vec<FileItem> = s.shown.iter().map(|&i| item(&s.all[i])).collect();
    app.set_files(ModelRc::from(Rc::new(VecModel::from(items))));
    app.set_selected(-1);
    s.anchor = 0;
    details(app, s, None);
}

fn size(n: u64) -> String {
    let (mut v, mut u) = (n as f64, 0);
    while v >= 1024.0 && u < 4 { v /= 1024.0; u += 1; }
    format!("{v:.*} {}", usize::from(u > 0), ["B", "KB", "MB", "GB", "TB"][u])
}

fn load(app: &App, s: &mut State, message: Option<String>) {
    s.generation += 1;
    let (generation, path) = (s.generation, s.path.clone());
    let (hidden, in_trash) = (app.get_hidden(), app.get_trash());
    s.all.clear();
    render(app, s);
    app.set_path(path.to_string_lossy().as_ref().into());
    app.set_status("Loading…".into());
    let weak = app.as_weak();
    std::thread::spawn(move || {
        let result = read(&path, hidden, in_trash);
        let _ = weak.upgrade_in_event_loop(move |app| STATE.with_borrow_mut(|s| {
            if generation != s.generation { return; } // user already moved on
            match result {
                Ok(list) => {
                    s.all = list;
                    render(&app, s);
                    app.set_status(message.unwrap_or(format!("{} items", s.all.len())).into());
                }
                Err(e) => app.set_status(e.into()),
            }
        }));
    });
}

fn go(app: &App, s: &mut State, path: PathBuf) {
    if !path.is_dir() { return app.set_status("That folder can’t be opened".into()); }
    if path != s.path { s.back.push(std::mem::replace(&mut s.path, path)); s.forward.clear(); }
    app.set_trash(false);
    app.set_query("".into());
    load(app, s, None);
}

fn exists(p: &Path) -> bool { fs::symlink_metadata(p).is_ok() }

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let kind = fs::symlink_metadata(from)?.file_type();
    if kind.is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(from)?, to)?;
    } else if kind.is_dir() {
        fs::create_dir(to)?;
        for d in fs::read_dir(from)? {
            let d = d?;
            copy(&d.path(), &to.join(d.file_name()))?;
        }
    } else {
        fs::copy(from, to)?;
    }
    Ok(())
}

fn remove(p: &Path) -> io::Result<()> {
    if fs::symlink_metadata(p)?.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) }
}

fn paste(from: &Path, dir: &Path, cut: bool) -> Result<(), String> {
    if dir.starts_with(from) { return Err("Can’t paste a folder into itself".into()); }
    if cut && from.parent() == Some(dir) { return Ok(()); }
    let name = from.file_name().ok_or("Invalid file name")?.to_string_lossy().into_owned();
    let mut to = dir.join(&name);
    let mut n = 1;
    while exists(&to) { to = dir.join(format!("{n}-{name}")); n += 1; }
    if cut && fs::rename(from, &to).is_ok() { return Ok(()); }
    copy(from, &to).map_err(|e| e.to_string())?;
    if cut { remove(from).map_err(|e| e.to_string())?; }
    Ok(())
}

// File operations also run in the background, then the folder reloads.
fn job(app: &App, done: &'static str, work: impl FnOnce() -> Result<(), String> + Send + 'static) {
    app.set_status("Working…".into());
    let weak = app.as_weak();
    std::thread::spawn(move || {
        let msg = match work() { Ok(()) => done.to_string(), Err(e) => format!("Failed: {e}") };
        let _ = weak.upgrade_in_event_loop(move |app| STATE.with_borrow_mut(|s| load(&app, s, Some(msg))));
    });
}

// Changes which rows are selected.
fn mark(app: &App, want: impl Fn(usize, bool) -> bool) {
    let model = app.get_files();
    let mut first = -1;
    for i in 0..model.row_count() {
        let Some(mut f) = model.row_data(i) else { continue };
        let v = want(i, f.sel);
        if v && first < 0 { first = i as i32; }
        if f.sel != v { f.sel = v; model.set_row_data(i, f); }
    }
    app.set_selected(first);
}

fn picked(app: &App, s: &State) -> Vec<Entry> {
    let model = app.get_files();
    s.shown.iter().enumerate()
        .filter(|(row, _)| model.row_data(*row).map_or(false, |f| f.sel))
        .map(|(_, &i)| s.all[i].clone())
        .collect()
}

fn action(app: &App, s: &mut State, name: &str, arg: &str) {
    let i: usize = arg.parse().unwrap_or(0);
    let selecting = match name {
        "pick" => { s.anchor = i; mark(app, |r, _| r == i); true }
        "toggle" => { s.anchor = i; mark(app, |r, old| if r == i { !old } else { old }); true }
        "range" => { let a = s.anchor; mark(app, |r, _| r >= a.min(i) && r <= a.max(i)); true }
        "all" => { mark(app, |_, _| true); true }
        "none" => { mark(app, |_, _| false); true }
        "band" => {
            let n: Vec<i32> = arg.split(' ').filter_map(|x| x.parse().ok()).collect();
            if let [r0, r1, c0, c1, cols] = n[..] {
                mark(app, |r, _| {
                    let (row, col) = (r as i32 / cols, r as i32 % cols);
                    row >= r0 && row <= r1 && col >= c0 && col <= c1
                });
            }
            true
        }
        _ => false,
    };

    let chosen = picked(app, s);
    if selecting {
        details(app, s, chosen.first());
        if chosen.len() > 1 { app.set_info_name(format!("{} selected", chosen.len()).into()); }
        return;
    }

    let in_trash = app.get_trash();
    let files: Vec<PathBuf> = if in_trash { Vec::new() } else { chosen.iter().map(|e| e.path.clone()).collect() };
    let trashed: Vec<TrashItem> = chosen.iter().filter_map(|e| e.trash.clone()).collect();
    let first = files.first().cloned();
    let dir = s.path.clone();
    let valid = !arg.is_empty() && !arg.contains('/') && arg != "." && arg != "..";

    match name {
        "go" => go(app, s, resolve(arg)),
        "back" => if let Some(p) = s.back.pop() {
            s.forward.push(std::mem::replace(&mut s.path, p));
            app.set_trash(false);
            load(app, s, None);
        },
        "forward" => if let Some(p) = s.forward.pop() {
            s.back.push(std::mem::replace(&mut s.path, p));
            app.set_trash(false);
            load(app, s, None);
        },
        "up" => if let Some(p) = dir.parent() { go(app, s, p.into()) },
        "refresh" => load(app, s, None),
        "search" => render(app, s),
        "open-trash" => { app.set_trash(true); app.set_query("".into()); load(app, s, None); }
        "open" => if let Some(p) = first {
            if p.is_dir() { go(app, s, p) }
            else if let Err(e) = open::that_detached(p) { app.set_status(e.to_string().into()) }
        },
        "terminal" => {
            let found = ["kitty", "foot", "alacritty", "ptyxis", "gnome-terminal", "konsole", "xterm"]
                .iter().any(|t| std::process::Command::new(t).current_dir(&dir).spawn().is_ok());
            if !found { app.set_status("No terminal found".into()) }
        }
        "copy" | "cut" if !files.is_empty() => {
            app.set_status(format!("{} item(s) ready to paste", files.len()).into());
            s.clip = Some((files, name == "cut"));
        }
        "paste" if !in_trash => if let Some((from, cut)) = s.clip.clone() {
            if cut { s.clip = None; }
            job(app, "Pasted", move || from.iter().try_for_each(|f| paste(f, &dir, cut)));
        },
        // Dropped on an item in the file view
        "drop" => if let Some(&row) = s.shown.get(i) {
            let target = s.all[row].path.clone();
            if target.is_dir() && !files.is_empty() && !files.contains(&target) {
                job(app, "Moved", move || files.iter().try_for_each(|f| paste(f, &target, true)));
            }
        },
        // Dropped on the sidebar
        "dropto" if !files.is_empty() => {
            if arg == "trash" {
                job(app, "Moved to Trash", move || trash::delete_all(&files).map_err(|e| e.to_string()));
            } else {
                let target = PathBuf::from(arg);
                if target != dir && !files.contains(&target) {
                    job(app, "Moved", move || files.iter().try_for_each(|f| paste(f, &target, true)));
                }
            }
        }
        "duplicate" if !files.is_empty() => job(app, "Duplicated", move || files.iter().try_for_each(|f| paste(f, &dir, false))),
        "new" if valid => {
            let p = dir.join(arg);
            job(app, "Folder created", move || fs::create_dir(p).map_err(|e| e.to_string()));
        }
        "rename" if valid => if let Some(from) = first {
            let to = from.with_file_name(arg);
            job(app, "Renamed", move || {
                if exists(&to) { return Err("That name is already used".into()); }
                fs::rename(from, to).map_err(|e| e.to_string())
            });
        },
        "new" | "rename" => app.set_status("Enter a valid name, without /".into()),
        "trash" if !files.is_empty() => job(app, "Moved to Trash", move || trash::delete_all(&files).map_err(|e| e.to_string())),
        "delete" if !files.is_empty() => job(app, "Deleted", move || files.iter().try_for_each(|p| remove(p).map_err(|e| e.to_string()))),
        "delete" if !trashed.is_empty() => job(app, "Deleted", move || os_limited::purge_all(trashed).map_err(|e| e.to_string())),
        "restore" if !trashed.is_empty() => job(app, "Restored", move || os_limited::restore_all(trashed).map_err(|e| e.to_string())),
        "empty" if in_trash => job(app, "Trash emptied", || {
            os_limited::list().and_then(os_limited::purge_all).map_err(|e| e.to_string())
        }),
        _ => {}
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let app = App::new()?;
    let config = home().join(".config/raix-files/settings.conf");
    let saved = fs::read_to_string(&config).unwrap_or_default();
    let num = |k: &str| saved.lines().find_map(|l| l.strip_prefix(k)?.parse::<i32>().ok());
    app.set_dark(!saved.contains("dark=false"));
    app.set_accent(num("accent=").unwrap_or(0));
    app.set_zoom(num("zoom=").unwrap_or(1));
    app.set_oled(saved.contains("oled=true"));
    app.set_icons(!saved.contains("icons=false"));
    app.set_details(!saved.contains("details=false"));
    app.set_places(places());

    let weak = app.as_weak();
    app.on_save_settings(move || {
        let Some(app) = weak.upgrade() else { return };
        if let Some(d) = config.parent() { let _ = fs::create_dir_all(d); }
        let _ = fs::write(&config, format!("dark={}\naccent={}\nzoom={}\noled={}\nicons={}\ndetails={}\n",
            app.get_dark(), app.get_accent(), app.get_zoom(), app.get_oled(), app.get_icons(), app.get_details()));
    });

    let weak = app.as_weak();
    app.on_action(move |name, arg| {
        let Some(app) = weak.upgrade() else { return };
        STATE.with_borrow_mut(|s| action(&app, s, &name, &arg));
    });

    STATE.with_borrow_mut(|s| { s.path = home(); load(&app, s, None); });
    app.run()
}