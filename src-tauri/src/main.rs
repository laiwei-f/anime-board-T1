#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tauri::Manager;

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn pointer_file() -> PathBuf {
    exe_dir().join("animeshelf_storage_path.cfg")
}

fn resolve_storage_dir() -> PathBuf {
    if let Ok(saved) = fs::read_to_string(pointer_file()) {
        let trimmed = saved.trim();
        if !trimmed.is_empty() {
            let dir = PathBuf::from(trimmed);
            let _ = fs::create_dir_all(&dir);
            return dir;
        }
    }
    let default_dir = exe_dir().join("Data");
    let _ = fs::create_dir_all(&default_dir);
    default_dir
}

fn resolve_data_file() -> PathBuf {
    resolve_storage_dir().join("animeshelf_data.json")
}

#[tauri::command]
fn cmd_get_storage_dir() -> String {
    resolve_storage_dir().to_string_lossy().to_string()
}

#[tauri::command]
fn cmd_load_data() -> String {
    fs::read_to_string(resolve_data_file()).unwrap_or_default()
}

#[tauri::command]
fn cmd_save_data(json: String) -> Result<(), String> {
    let dir = resolve_storage_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("animeshelf_data.json"), json).map_err(|e| e.to_string())
}

#[tauri::command]
fn cmd_open_storage_dir() -> Result<(), String> {
    let dir = resolve_storage_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    Command::new("explorer")
        .arg(dir)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn cmd_change_storage_dir(new_dir: String) -> Result<String, String> {
    let target = PathBuf::from(new_dir.trim());
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;

    let old_file = resolve_data_file();
    let new_file = target.join("animeshelf_data.json");
    if old_file.exists() && old_file != new_file {
        let _ = fs::copy(&old_file, &new_file);
    }

    fs::write(pointer_file(), target.to_string_lossy().as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
fn cmd_wipe_all_disk_data() -> Result<(), String> {
    let file = resolve_data_file();
    if file.exists() {
        fs::remove_file(&file).map_err(|e| e.to_string())?;
    }
    let empty_json = r#"{"animeList":[],"seriesSources":[],"savedAt":9999999999999}"#;
    fs::write(&file, empty_json).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn cmd_open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("仅支持打开 http 或 https 外部网址".to_string());
    }
    #[cfg(target_os = "windows")]
    Command::new("cmd")
        .args(["/C", "start", "", trimmed])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // 启动时强制给主窗口和任务栏绑定高清圆角图标
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png")) {
                    let _ = window.set_icon(icon);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            cmd_get_storage_dir,
            cmd_load_data,
            cmd_save_data,
            cmd_open_storage_dir,
            cmd_change_storage_dir,
            cmd_wipe_all_disk_data,
            cmd_open_external_url
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
