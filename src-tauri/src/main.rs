#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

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
    let file = resolve_storage_dir().join("animeshelf_data.json");
    if file.exists() {
        fs::remove_file(&file).map_err(|e| e.to_string())?;
    }
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let empty_json = format!(
        r#"{{"animeList":[],"seriesSources":[],"savedAt":{}}}"#,
        now_ms
    );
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

#[tauri::command]
fn cmd_open_local_target(path: String, action: Option<String>, exe: Option<String>) -> Result<(), String> {
    let clean = path.trim().trim_matches('"');
    if clean.is_empty() {
        return Err("本地路径不能为空".to_string());
    }
    let p = Path::new(clean);
    if !p.exists() {
        return Err(format!("找不到本地文件或文件夹：{}", clean));
    }

    #[cfg(target_os = "windows")]
    {
        let act = action.unwrap_or_else(|| "open".to_string());
        match act.as_str() {
            "reveal" => {
                Command::new("explorer")
                    .arg(format!("/select,{}", clean))
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            "openas" => {
                Command::new("rundll32.exe")
                    .args(["shell32.dll,OpenAs_RunDLL", clean])
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            "with" => {
                let custom_exe = exe.unwrap_or_default().trim().trim_matches('"').to_string();
                if custom_exe.is_empty() || !Path::new(&custom_exe).exists() {
                    return Err(format!("指定的打开程序不存在：{}", custom_exe));
                }
                let mut cmd = Command::new(&custom_exe);
                if let Some(parent) = Path::new(&custom_exe).parent() {
                    cmd.current_dir(parent);
                }
                cmd.arg(clean).spawn().map_err(|e| e.to_string())?;
            }
            _ => {
                if p.is_dir() {
                    Command::new("explorer")
                        .arg(clean)
                        .spawn()
                        .map_err(|e| e.to_string())?;
                } else {
                    let ext = p.extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();

                    if ext == "exe" || ext == "bat" || ext == "cmd" {
                        let work_dir = p.parent()
                            .map(|d| d.to_string_lossy().to_string())
                            .unwrap_or_else(|| ".".to_string());
                        Command::new("cmd")
                            .args(["/C", "start", "", "/D", &work_dir, clean])
                            .spawn()
                            .map_err(|e| e.to_string())?;
                    } else {
                        Command::new("cmd")
                            .args(["/C", "start", "", clean])
                            .spawn()
                            .map_err(|e| e.to_string())?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            cmd_get_storage_dir,
            cmd_load_data,
            cmd_save_data,
            cmd_open_storage_dir,
            cmd_change_storage_dir,
            cmd_wipe_all_disk_data,
            cmd_open_external_url,
            cmd_open_local_target
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
