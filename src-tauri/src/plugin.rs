use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::Tag;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

const PLUGIN_FOLDER: &str = "chavosh-khan";

#[cfg(target_os = "windows")]
const BINARY_NAME: &str = "chavosh-khan.exe";
#[cfg(not(target_os = "windows"))]
const BINARY_NAME: &str = "chavosh-khan";

#[cfg(target_os = "windows")]
const PLATFORM_SLUG: &str = "windows-x64";
#[cfg(target_os = "linux")]
const PLATFORM_SLUG: &str = "linux-x64";
#[cfg(target_os = "macos")]
const PLATFORM_SLUG: &str = "macos-arm64";

const DEFAULT_RELEASE_BASE: &str = "https://github.com/mjb4khshi/Chavosh/releases/latest/download";

pub fn default_download_url_lite() -> String {
    format!("{DEFAULT_RELEASE_BASE}/chavosh-khan-{PLATFORM_SLUG}-lite.zip")
}

pub fn default_download_url_pro() -> String {
    format!("{DEFAULT_RELEASE_BASE}/chavosh-khan-{PLATFORM_SLUG}-pro.zip")
}

pub fn default_download_url_ultra() -> String {
    format!("{DEFAULT_RELEASE_BASE}/chavosh-khan-{PLATFORM_SLUG}-ultra.zip")
}

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginStatus {
    pub installed: bool,
    pub model_installed: bool,
    pub model_edition: Option<String>,
    pub installed_editions: Vec<String>,
    pub path: Option<String>,
    pub default_url: String,
    pub default_url_lite: String,
    pub default_url_pro: String,
    pub default_url_ultra: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricsGenProgressPayload {
    pub percent: u8,
    pub stage: String,
}

fn get_plugin_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data dir: {e}"))?;
    Ok(data_dir.join("plugins").join(PLUGIN_FOLDER))
}

fn has_model_files(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    if dir.join("model.onnx").is_file() {
        return true;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("onnx"))
                    .unwrap_or(false)
            {
                return true;
            }
            if p.is_dir() && has_model_files(&p) {
                return true;
            }
        }
    }
    false
}

fn detect_model_edition(dir: &Path) -> Option<String> {
    if !dir.is_dir() {
        return None;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        let names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .map(|n| n.to_lowercase())
            .collect();
        if names.iter().any(|n| n.contains("turbo") && n.ends_with(".onnx")) {
            return Some("ultra".to_string());
        }
        if names.iter().any(|n| n == "encoder.onnx") {
            return Some("pro".to_string());
        }
        if names.iter().any(|n| n == "encoder.int8.onnx") {
            return Some("lite".to_string());
        }
        if names.iter().any(|n| n.ends_with(".onnx")) {
            return Some("custom".to_string());
        }
    }
    None
}

fn clean_old_model_files(dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            let p = entry.path();
            if p.is_file() {
                let lower = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if lower.ends_with(".onnx") || lower.ends_with("tokens.txt") {
                    let _ = fs::remove_file(&p);
                }
            }
        }
    }
}

fn list_installed_editions(dir: &Path) -> Vec<String> {
    let mut editions = Vec::new();
    let models_root = dir.join("models");
    for ed in ["lite", "pro", "ultra", "custom"] {
        let ed_dir = models_root.join(ed);
        if has_model_files(&ed_dir) {
            editions.push(ed.to_string());
        }
    }
    // Backward compatibility: detect legacy root-level model files
    if let Some(root_ed) = detect_model_edition(dir) {
        if !editions.contains(&root_ed) {
            editions.push(root_ed);
        }
    }
    editions
}

fn resolve_model_dir_for_edition(dir: &Path, requested: Option<&str>) -> Option<PathBuf> {
    let models_root = dir.join("models");
    if let Some(ed) = requested {
        let candidate = models_root.join(ed);
        if has_model_files(&candidate) {
            return Some(candidate);
        }
        if detect_model_edition(dir).as_deref() == Some(ed) {
            return Some(dir.to_path_buf());
        }
    }
    for ed in ["pro", "ultra", "lite", "custom"] {
        let candidate = models_root.join(ed);
        if has_model_files(&candidate) {
            return Some(candidate);
        }
    }
    if has_model_files(dir) {
        return Some(dir.to_path_buf());
    }
    None
}

fn organize_extracted_files(staging_dir: &Path, plugin_dir: &Path) -> Result<(), String> {
    flatten_single_nested_dir(staging_dir)?;
    fs::create_dir_all(plugin_dir)
        .map_err(|e| format!("Failed to create plugin directory: {e}"))?;

    // Copy binary into plugin_dir root
    let staged_bin = staging_dir.join(BINARY_NAME);
    if staged_bin.is_file() {
        let target_bin = plugin_dir.join(BINARY_NAME);
        fs::copy(&staged_bin, &target_bin)
            .map_err(|e| format!("Failed to install plugin binary: {e}"))?;
        ensure_executable(&target_bin)?;
    }

    // Detect model edition and store model files inside plugin_dir/models/<edition>/
    if let Some(edition) = detect_model_edition(staging_dir) {
        let edition_dir = plugin_dir.join("models").join(&edition);
        fs::create_dir_all(&edition_dir)
            .map_err(|e| format!("Failed to create model edition directory: {e}"))?;
        clean_old_model_files(&edition_dir);

        for entry in fs::read_dir(staging_dir)
            .map_err(|e| format!("Failed to read staged files: {e}"))?
            .filter_map(|e| e.ok())
        {
            let p = entry.path();
            if p.is_file() {
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if name.ends_with(".onnx") || name.ends_with("tokens.txt") {
                    let dst = edition_dir.join(entry.file_name());
                    fs::copy(&p, &dst)
                        .map_err(|e| format!("Failed to install model file: {e}"))?;
                }
            }
        }
    }

    Ok(())
}

fn inspect_plugin_dir(dir: &Path) -> PluginStatus {
    let bin_path = dir.join(BINARY_NAME);
    let installed = bin_path.is_file();
    let installed_editions = list_installed_editions(dir);
    let model_installed = !installed_editions.is_empty();
    let model_edition = installed_editions.first().cloned();
    let path = if dir.exists() {
        Some(dir.to_string_lossy().to_string())
    } else {
        None
    };

    let default_url_lite = default_download_url_lite();
    let default_url_pro = default_download_url_pro();
    let default_url_ultra = default_download_url_ultra();
    PluginStatus {
        installed,
        model_installed,
        model_edition,
        installed_editions,
        path,
        default_url: default_url_pro.clone(),
        default_url_lite,
        default_url_pro,
        default_url_ultra,
    }
}

fn ensure_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        let metadata =
            fs::metadata(path).map_err(|e| format!("Failed to read permissions: {e}"))?;
        let mut perms = metadata.permissions();
        perms.set_mode(perms.mode() | 0o111);
        fs::set_permissions(path, perms)
            .map_err(|e| format!("Failed to set executable permissions: {e}"))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Failed to create directory: {e}"))?;
    for entry in fs::read_dir(src).map_err(|e| format!("Failed to read source directory: {e}"))? {
        let entry = entry.map_err(|e| format!("Failed to read directory entry: {e}"))?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)
                .map_err(|e| format!("Failed to copy file {:?}: {e}", src_path))?;
        }
    }
    Ok(())
}

fn extract_zip_archive(archive_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let file = File::open(archive_path).map_err(|e| format!("Failed to open zip archive: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip archive: {e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed to read zip entry: {e}"))?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest_dir.join(rel_path);

        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed to create extracted dir: {e}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create parent dir: {e}"))?;
            }
            let mut out_file = File::create(&out_path)
                .map_err(|e| format!("Failed to create extracted file: {e}"))?;
            io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("Failed to write extracted file: {e}"))?;

            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                if let Ok(mut perms) = fs::metadata(&out_path).map(|m| m.permissions()) {
                    perms.set_mode(mode);
                    let _ = fs::set_permissions(&out_path, perms);
                }
            }
        }
    }
    Ok(())
}

fn extract_tar_gz_archive(archive_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let file =
        File::open(archive_path).map_err(|e| format!("Failed to open tar.gz archive: {e}"))?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);

    for entry in archive
        .entries()
        .map_err(|e| format!("Invalid tar.gz archive: {e}"))?
    {
        let mut entry = entry.map_err(|e| format!("Failed to read tar entry: {e}"))?;
        let path = entry
            .path()
            .map_err(|e| format!("Failed to resolve tar entry path: {e}"))?;
        // Reject path traversal
        if path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir))
        {
            continue;
        }
        entry
            .unpack_in(dest_dir)
            .map_err(|e| format!("Failed to unpack tar entry: {e}"))?;
    }
    Ok(())
}

fn flatten_single_nested_dir(dest_dir: &Path) -> Result<(), String> {
    if dest_dir.join(BINARY_NAME).is_file() {
        return Ok(());
    }
    let entries: Vec<_> = fs::read_dir(dest_dir)
        .map_err(|e| format!("Failed to inspect plugin dir: {e}"))?
        .filter_map(|e| e.ok())
        .collect();
    if entries.len() == 1 {
        let single = entries[0].path();
        if single.is_dir() && single.join(BINARY_NAME).is_file() {
            for inner in fs::read_dir(&single)
                .map_err(|e| format!("Failed to read nested plugin dir: {e}"))?
                .filter_map(|e| e.ok())
            {
                let target = dest_dir.join(inner.file_name());
                fs::rename(inner.path(), &target)
                    .map_err(|e| format!("Failed to move extracted file: {e}"))?;
            }
            let _ = fs::remove_dir(&single);
        }
    }
    Ok(())
}

fn finalize_install(dest_dir: &Path) -> Result<PluginStatus, String> {
    flatten_single_nested_dir(dest_dir)?;
    let bin_path = dest_dir.join(BINARY_NAME);
    if bin_path.is_file() {
        ensure_executable(&bin_path)?;
    }
    Ok(inspect_plugin_dir(dest_dir))
}

fn embed_lyrics_in_audio(track_path: &Path, lrc: &str) -> Result<(), String> {
    let mut tagged =
        lofty::read_from_path(track_path).map_err(|e| format!("Failed to read audio tags: {e}"))?;
    let tag_type = tagged.primary_tag_type();
    if tagged.primary_tag_mut().is_none() {
        tagged.insert_tag(Tag::new(tag_type));
    }
    let tag = tagged
        .primary_tag_mut()
        .ok_or_else(|| "No writable tag available for this audio file".to_string())?;
    tag.insert_text(ItemKey::Lyrics, lrc.to_string());
    tag.save_to_path(track_path, WriteOptions::default())
        .map_err(|e| format!("Failed to save embedded lyrics: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn check_chavosh_khan_plugin(app: AppHandle) -> Result<PluginStatus, String> {
    let dir = get_plugin_dir(&app)?;
    Ok(inspect_plugin_dir(&dir))
}

#[tauri::command]
pub async fn install_chavosh_khan_from_path(
    app: AppHandle,
    source_path: String,
) -> Result<PluginStatus, String> {
    let dest_dir = get_plugin_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let src = PathBuf::from(&source_path);
        if !src.exists() {
            return Err(format!("Source path does not exist: {source_path}"));
        }

        fs::create_dir_all(&dest_dir)
            .map_err(|e| format!("Failed to create plugin directory: {e}"))?;

        if src.is_dir() {
            copy_dir_recursive(&src, &dest_dir)?;
        } else {
            let file_name = src
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_lowercase();

            if file_name.ends_with(".zip") {
                let staging = dest_dir.join("_staging_import");
                let _ = fs::remove_dir_all(&staging);
                fs::create_dir_all(&staging)
                    .map_err(|e| format!("Failed to create staging dir: {e}"))?;
                extract_zip_archive(&src, &staging)?;
                let res = organize_extracted_files(&staging, &dest_dir);
                let _ = fs::remove_dir_all(&staging);
                res?;
            } else if file_name.ends_with(".tar.gz") || file_name.ends_with(".tgz") {
                let staging = dest_dir.join("_staging_import");
                let _ = fs::remove_dir_all(&staging);
                fs::create_dir_all(&staging)
                    .map_err(|e| format!("Failed to create staging dir: {e}"))?;
                extract_tar_gz_archive(&src, &staging)?;
                let res = organize_extracted_files(&staging, &dest_dir);
                let _ = fs::remove_dir_all(&staging);
                res?;
            } else {
                let target_name = src
                    .file_name()
                    .ok_or_else(|| "Invalid source file name".to_string())?;
                let target = dest_dir.join(target_name);
                fs::copy(&src, &target)
                    .map_err(|e| format!("Failed to copy plugin file: {e}"))?;
            }
        }

        finalize_install(&dest_dir)
    })
    .await
    .map_err(|e| format!("Install task failed: {e}"))?
}

#[tauri::command]
pub async fn download_chavosh_khan_plugin(
    app: AppHandle,
    url: String,
) -> Result<PluginStatus, String> {
    let dest_dir = get_plugin_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let trimmed_url = url.trim();
        let target_url = if trimmed_url.is_empty() {
            default_download_url_lite()
        } else {
            trimmed_url.to_string()
        };

        fs::create_dir_all(&dest_dir)
            .map_err(|e| format!("Failed to create plugin directory: {e}"))?;

        let client = reqwest::blocking::Client::builder()
            .user_agent("Chavosh/1.1.0")
            .build()
            .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

        let mut response = client
            .get(&target_url)
            .send()
            .map_err(|e| format!("Failed to download plugin archive: {e}"))?;

        if !response.status().is_success() {
            return Err(format!(
                "Download failed with HTTP status {}",
                response.status()
            ));
        }

        let lower_url = target_url.to_lowercase();
        let is_tar_gz = lower_url.ends_with(".tar.gz") || lower_url.ends_with(".tgz");
        let temp_name = if is_tar_gz {
            "chavosh-khan-download.tar.gz"
        } else {
            "chavosh-khan-download.zip"
        };
        let temp_path = dest_dir.join(temp_name);

        {
            let mut temp_file = File::create(&temp_path)
                .map_err(|e| format!("Failed to create temporary archive file: {e}"))?;
            io::copy(&mut response, &mut temp_file)
                .map_err(|e| format!("Failed to write downloaded archive: {e}"))?;
            temp_file
                .flush()
                .map_err(|e| format!("Failed to flush downloaded archive: {e}"))?;
        }

        let staging = dest_dir.join("_staging_download");
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging)
            .map_err(|e| format!("Failed to create staging directory: {e}"))?;

        let extract_result = if is_tar_gz {
            extract_tar_gz_archive(&temp_path, &staging)
        } else {
            extract_zip_archive(&temp_path, &staging)
        };

        let _ = fs::remove_file(&temp_path);
        if let Err(e) = extract_result {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }

        let organize_res = organize_extracted_files(&staging, &dest_dir);
        let _ = fs::remove_dir_all(&staging);
        organize_res?;

        Ok(inspect_plugin_dir(&dest_dir))
    })
    .await
    .map_err(|e| format!("Download task failed: {e}"))?
}

#[tauri::command]
pub async fn generate_lyrics_with_chavosh_khan(
    app: AppHandle,
    track_path: String,
    embed: bool,
    edition: Option<String>,
) -> Result<String, String> {
    let plugin_dir = get_plugin_dir(&app)?;
    let bin_path = plugin_dir.join(BINARY_NAME);

    tauri::async_runtime::spawn_blocking(move || {
        if !bin_path.is_file() {
            return Err("افزونه چاووش‌خوان نصب نشده است.".to_string());
        }
        let model_dir = resolve_model_dir_for_edition(&plugin_dir, edition.as_deref())
            .ok_or_else(|| "مدل انتخاب‌شده برای چاووش‌خوان نصب نشده است.".to_string())?;
        let track_p = PathBuf::from(&track_path);
        if !track_p.is_file() {
            return Err(format!("فایل صوتی یافت نشد: {track_path}"));
        }

        let mut cmd = Command::new(&bin_path);
        cmd.arg("--input")
            .arg(&track_p)
            .arg("--model-dir")
            .arg(&model_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("اجرای چاووش‌خوان با خطا مواجه شد: {e}"))?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to capture plugin stdout".to_string())?;
        let stderr = child.stderr.take();

        let reader = BufReader::new(stdout);
        let mut final_lrc: Option<String> = None;
        let mut error_message: Option<String> = None;

        for line in reader.lines() {
            let line = match line {
                Ok(l) => l,
                Err(_) => continue,
            };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
                match value.get("type").and_then(|v| v.as_str()) {
                    Some("progress") => {
                        let percent = value
                            .get("percent")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0)
                            .min(100) as u8;
                        let stage = value
                            .get("stage")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let _ = app.emit(
                            "lyrics-gen-progress",
                            LyricsGenProgressPayload { percent, stage },
                        );
                    }
                    Some("done") => {
                        if let Some(lrc) = value.get("lrc").and_then(|v| v.as_str()) {
                            final_lrc = Some(lrc.to_string());
                        }
                    }
                    Some("error") => {
                        let msg = value
                            .get("message")
                            .and_then(|v| v.as_str())
                            .unwrap_or("خطای ناشناخته در چاووش‌خوان")
                            .to_string();
                        error_message = Some(msg);
                    }
                    _ => {}
                }
            }
        }

        let status = child
            .wait()
            .map_err(|e| format!("Failed to wait for plugin process: {e}"))?;

        if let Some(msg) = error_message {
            return Err(msg);
        }

        let lrc = match final_lrc {
            Some(content) => content,
            None => {
                let stderr_text = stderr
                    .map(|s| {
                        let mut buf = String::new();
                        let _ = BufReader::new(s).read_line(&mut buf);
                        buf
                    })
                    .unwrap_or_default();
                if !status.success() {
                    return Err(format!(
                        "چاووش‌خوان با کد خطا خارج شد ({}): {}",
                        status,
                        stderr_text.trim()
                    ));
                }
                return Err("چاووش‌خوان خروجی لیریک برنگرداند.".to_string());
            }
        };

        if embed {
            if embed_lyrics_in_audio(&track_p, &lrc).is_err() {
                let lrc_path = track_p.with_extension("lrc");
                let _ = fs::write(&lrc_path, &lrc);
            }
        }

        Ok(lrc)
    })
    .await
    .map_err(|e| format!("Lyrics generation task failed: {e}"))?
}
