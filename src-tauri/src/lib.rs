mod plugin;

use lofty::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;
use tauri::State;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: u32,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub genre: Option<String>,
}

struct LibraryState {
    tracks: Mutex<Vec<Track>>,
}

fn clean_title(raw: &str) -> String {
    let mut s = raw.to_string();
    for pattern in [
        "[Official Video]",
        "[Official Audio]",
        "[Official Music Video]",
        "(Official Video)",
        "(Official Audio)",
        "(Official Music Video)",
        "[HQ]",
        "[HD]",
        "[Lyrics]",
        "(Lyrics)",
        "[Lyric Video]",
        "(Lyric Video)",
        "[Audio]",
        "(Audio)",
        "[Music Video]",
        "(Music Video)",
    ] {
        s = s.replace(pattern, "");
    }
    while s.contains("  ") {
        s = s.replace("  ", " ");
    }
    s.trim().to_string()
}

fn scan_dir(dir: &Path, tracks: &mut Vec<Track>, next_id: &mut u32) {
    use walkdir::WalkDir;
    for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !matches!(
            ext.as_str(),
            "mp3" | "flac" | "ogg" | "m4a" | "wav" | "aac" | "opus" | "wma"
        ) {
            continue;
        }
        let tagged = match lofty::read_from_path(path) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let primary = tagged.primary_tag().or_else(|| tagged.first_tag());
        let (title, artist, album, year, track_number, genre) = match primary {
            Some(tag) => {
                let t = tag.title().map(|s| s.to_string()).unwrap_or_default();
                let a = tag.artist().map(|s| s.to_string()).unwrap_or_default();
                let al = tag.album().map(|s| s.to_string()).unwrap_or_default();
                let y = tag.year();
                let tn = tag.track();
                let g = tag.get_string(&ItemKey::Genre).map(|s| s.to_string());
                (t, a, al, y, tn, g)
            }
            None => (String::new(), String::new(), String::new(), None, None, None),
        };
        let fallback_name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Unknown")
            .to_string();
        let title = if title.is_empty() {
            clean_title(&fallback_name)
        } else {
            clean_title(&title)
        };
        let artist = if artist.is_empty() {
            "Unknown Artist".into()
        } else {
            artist
        };
        let album = if album.is_empty() {
            "Unknown Album".into()
        } else {
            album
        };
        let duration = tagged.properties().duration().as_secs_f64();
        tracks.push(Track {
            id: *next_id,
            path: path.to_string_lossy().to_string(),
            title,
            artist,
            album,
            duration,
            year,
            track_number,
            genre,
        });
        *next_id += 1;
    }
}

#[tauri::command]
fn scan_folders(folders: Vec<String>, state: State<'_, LibraryState>) -> Result<Vec<Track>, String> {
    let mut new_tracks = Vec::new();
    let mut next_id = {
        let tracks = state.tracks.lock().map_err(|e| e.to_string())?;
        tracks.len() as u32 + 1
    };
    for folder in folders {
        let p = Path::new(&folder);
        if p.is_dir() {
            scan_dir(p, &mut new_tracks, &mut next_id);
        }
    }
    let mut all = state.tracks.lock().map_err(|e| e.to_string())?;
    all.extend(new_tracks.clone());
    Ok(new_tracks)
}

#[tauri::command]
fn get_library(state: State<'_, LibraryState>) -> Result<Vec<Track>, String> {
    let tracks = state.tracks.lock().map_err(|e| e.to_string())?;
    Ok(tracks.clone())
}

#[tauri::command]
fn clear_library(state: State<'_, LibraryState>) -> Result<(), String> {
    let mut tracks = state.tracks.lock().map_err(|e| e.to_string())?;
    tracks.clear();
    Ok(())
}

#[tauri::command]
fn resize_window(width: f64, height: f64, window: tauri::Window) -> Result<(), String> {
    let _ = window.set_min_size::<tauri::Size>(None);
    window
        .set_size(tauri::Size::Logical(tauri::LogicalSize::new(width, height)))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn minimize_window(window: tauri::Window) -> Result<(), String> {
    window.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
fn close_window(window: tauri::Window) -> Result<(), String> {
    window.close().map_err(|e| e.to_string())
}

#[tauri::command]
fn toggle_maximize_window(window: tauri::Window) -> Result<(), String> {
    if window.is_maximized().unwrap_or(false) {
        window.unmaximize().map_err(|e| e.to_string())
    } else {
        window.maximize().map_err(|e| e.to_string())
    }
}

#[tauri::command]
fn set_always_on_top(always_on_top: bool, window: tauri::Window) -> Result<bool, String> {
    window.set_always_on_top(always_on_top).map_err(|e| e.to_string())?;
    Ok(always_on_top)
}

#[tauri::command]
fn is_always_on_top(window: tauri::Window) -> Result<bool, String> {
    window.is_always_on_top().map_err(|e| e.to_string())
}


#[tauri::command]
fn start_dragging(window: tauri::Window) -> Result<(), String> {
    window.start_dragging().map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_track_cover(path: String) -> Result<Option<String>, String> {
    use base64::prelude::*;
    let p = Path::new(&path);
    if !p.exists() {
        return Ok(None);
    }

    // 1. Embedded tags in the audio file FIRST (The song's own exact artwork!)
    if let Ok(tagged) = lofty::read_from_path(p) {
        for tag in tagged.tags() {
            if let Some(pic) = tag.pictures().first() {
                let mime_str = match pic.mime_type() {
                    Some(m) => m.as_str(),
                    None => "image/jpeg",
                };
                let b64 = BASE64_STANDARD.encode(pic.data());
                return Ok(Some(format!("data:{};base64,{}", mime_str, b64)));
            }
        }
    }

    // 2. FALLBACK ONLY: Check companion image files in the same folder if track has no embedded art
    if let Some(parent) = p.parent() {
        for name in &[
            "cover.jpg", "cover.png", "folder.jpg", "folder.png",
            "front.jpg", "front.png", "artwork.jpg", "cover.jpeg"
        ] {
            let img_p = parent.join(name);
            if img_p.is_file() {
                if let Ok(data) = std::fs::read(&img_p) {
                    let mime = if name.ends_with(".png") { "image/png" } else { "image/jpeg" };
                    let b64 = BASE64_STANDARD.encode(&data);
                    return Ok(Some(format!("data:{};base64,{}", mime, b64)));
                }
            }
        }
    }

    Ok(None)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackLyrics {
    pub synced: Option<String>,
    pub plain: Option<String>,
    pub source: String,
}

#[tauri::command]
async fn get_track_lyrics(path: String) -> Result<Option<TrackLyrics>, String> {
    let p = Path::new(&path);

    // 1. Check companion .lrc file (e.g. /path/to/song.lrc)
    let lrc_path = p.with_extension("lrc");
    if lrc_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&lrc_path) {
            let is_synced = content.contains('[') && content.contains(']');
            return Ok(Some(TrackLyrics {
                synced: if is_synced { Some(content.clone()) } else { None },
                plain: Some(content),
                source: "lrc_file".into(),
            }));
        }
    }

    // 2. Check embedded tag with lofty across ALL tags (ID3v2, Vorbis, FLAC, MP4)
    if p.is_file() {
        if let Ok(tagged) = lofty::read_from_path(p) {
            for tag in tagged.tags() {
                if let Some(lyrics) = tag.get_string(&ItemKey::Lyrics) {
                    let trimmed = lyrics.trim();
                    if !trimmed.is_empty() {
                        let is_synced = trimmed.contains('[') && trimmed.contains(']');
                        return Ok(Some(TrackLyrics {
                            synced: if is_synced { Some(trimmed.to_string()) } else { None },
                            plain: Some(trimmed.to_string()),
                            source: "embedded".into(),
                        }));
                    }
                }
            }
        }
    }

    Ok(None)
}

#[tauri::command]
async fn delete_track_lyrics(path: String) -> Result<(), String> {
    use lofty::config::WriteOptions;
    let p = Path::new(&path);

    // 1. Remove companion .lrc file if present
    let lrc_path = p.with_extension("lrc");
    if lrc_path.is_file() {
        let _ = std::fs::remove_file(&lrc_path);
    }

    // 2. Strip embedded Lyrics tag if present
    if p.is_file() {
        if let Ok(mut tagged) = lofty::read_from_path(p) {
            let tag_types: Vec<_> = tagged.tags().iter().map(|t| t.tag_type()).collect();
            let mut modified = false;
            for tt in tag_types {
                if let Some(tag) = tagged.tag_mut(tt) {
                    if tag.get_string(&ItemKey::Lyrics).is_some() {
                        tag.remove_key(&ItemKey::Lyrics);
                        modified = true;
                    }
                }
            }
            if modified {
                let _ = tagged.save_to_path(p, WriteOptions::default());
            }
        }
    }

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(LibraryState {
            tracks: Mutex::new(Vec::new()),
        })
        .invoke_handler(tauri::generate_handler![
            scan_folders,
            get_library,
            clear_library,
            resize_window,
            minimize_window,
            toggle_maximize_window,
            close_window,
            set_always_on_top,
            is_always_on_top,
            start_dragging,
            get_track_cover,
            get_track_lyrics,
            delete_track_lyrics,
            plugin::check_chavosh_khan_plugin,
            plugin::install_chavosh_khan_from_path,
            plugin::download_chavosh_khan_plugin,
            plugin::generate_lyrics_with_chavosh_khan
        ])
        .run(tauri::generate_context!())
        .expect("error while running chavosh");
}

