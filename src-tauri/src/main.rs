#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::PathBuf;
use tauri::Manager;
use tauri_plugin_opener::OpenerExt;

fn data_file_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法获取存储目录: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败: {e}"))?;
    Ok(dir.join("animeshelf_data.json"))
}

#[tauri::command]
fn cmd_get_storage_dir(app: tauri::AppHandle) -> Result<String, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法获取存储目录: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败: {e}"))?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
fn cmd_load_data(app: tauri::AppHandle) -> Result<String, String> {
    let path = data_file_path(&app)?;
    if path.exists() {
        fs::read_to_string(&path).map_err(|e| format!("读取数据失败: {e}"))
    } else {
        Ok(String::new())
    }
}

#[tauri::command]
fn cmd_save_data(app: tauri::AppHandle, json: String) -> Result<(), String> {
    let path = data_file_path(&app)?;
    fs::write(&path, json).map_err(|e| format!("写入数据失败: {e}"))
}

#[tauri::command]
fn open_external_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    if url.starts_with("https://") || url.starts_with("http://") {
        app.opener()
            .open_url(&url, None::<&str>)
            .map_err(|e| format!("打开链接失败: {e}"))?;
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            cmd_get_storage_dir,
            cmd_load_data,
            cmd_save_data,
            open_external_url
        ])
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                let handle = app.handle().clone();
                win.on_navigation(move |url| {
                    let scheme = url.scheme();
                    if scheme == "http" || scheme == "https" {
                        let _ = handle.opener().open_url(url.as_str(), None::<&str>);
                        return false;
                    }
                    true
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
