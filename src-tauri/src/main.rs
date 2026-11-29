#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Serialize, Deserialize, Debug)]
struct StorePayload {
    #[serde(rename = "animeList", default)]
    anime_list: Vec<Value>,
    #[serde(rename = "seriesSources", default)]
    series_sources: Vec<Value>,
    #[serde(rename = "savedAt", default)]
    saved_at: i64,
}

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

fn resolve_db_file() -> PathBuf {
    resolve_storage_dir().join("animeshelf.db")
}

fn open_db() -> Result<Connection, String> {
    let conn = Connection::open(resolve_db_file()).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         CREATE TABLE IF NOT EXISTS anime_items (
             id TEXT PRIMARY KEY,
             sort_idx INTEGER NOT NULL,
             title TEXT,
             year TEXT,
             status TEXT,
             raw_json TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_anime_sort ON anime_items(sort_idx);
         CREATE INDEX IF NOT EXISTS idx_anime_year ON anime_items(year);
         CREATE INDEX IF NOT EXISTS idx_anime_status ON anime_items(status);
         CREATE TABLE IF NOT EXISTS series_items (
             id TEXT PRIMARY KEY,
             sort_idx INTEGER NOT NULL,
             raw_json TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS meta_kv (
             k TEXT PRIMARY KEY,
             v TEXT NOT NULL
         );",
    )
    .map_err(|e| e.to_string())?;
    Ok(conn)
}
fn write_full_store_to_db(conn: &mut Connection, payload: &StorePayload) -> Result<(), String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM anime_items", []).map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM series_items", []).map_err(|e| e.to_string())?;

    {
        let mut stmt = tx
            .prepare("INSERT INTO anime_items (id, sort_idx, title, year, status, raw_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
            .map_err(|e| e.to_string())?;
        for (i, item) in payload.anime_list.iter().enumerate() {
            let id = item.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| format!("a_{}", i));
            let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let year = item.get("year").and_then(|v| v.as_str()).unwrap_or("");
            let status = item.get("status").and_then(|v| v.as_str()).unwrap_or("");
            let raw = serde_json::to_string(item).map_err(|e| e.to_string())?;
            stmt.execute(params![id, i as i64, title, year, status, raw]).map_err(|e| e.to_string())?;
        }
    }

    {
        let mut stmt = tx
            .prepare("INSERT INTO series_items (id, sort_idx, raw_json) VALUES (?1, ?2, ?3)")
            .map_err(|e| e.to_string())?;
        for (i, item) in payload.series_sources.iter().enumerate() {
            let id = item.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| format!("s_{}", i));
            let raw = serde_json::to_string(item).map_err(|e| e.to_string())?;
            stmt.execute(params![id, i as i64, raw]).map_err(|e| e.to_string())?;
        }
    }

    tx.execute(
        "INSERT OR REPLACE INTO meta_kv (k, v) VALUES ('savedAt', ?1)",
        params![payload.saved_at.to_string()],
    )
    .map_err(|e| e.to_string())?;

    tx.commit().map_err(|e| e.to_string())
}

#[tauri::command]
fn cmd_get_storage_dir() -> String {
    resolve_storage_dir().to_string_lossy().to_string()
}

#[tauri::command]
fn cmd_load_data() -> Result<String, String> {
    let mut conn = open_db()?;

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM anime_items", [], |r| r.get(0))
        .unwrap_or(0);
    let has_meta: i64 = conn
        .query_row("SELECT COUNT(*) FROM meta_kv WHERE k = 'savedAt'", [], |r| r.get(0))
        .unwrap_or(0);

    let legacy_json = resolve_storage_dir().join("animeshelf_data.json");
    if count == 0 && has_meta == 0 && legacy_json.exists() {
        if let Ok(raw) = fs::read_to_string(&legacy_json) {
            if let Ok(parsed) = serde_json::from_str::<StorePayload>(&raw) {
                let _ = write_full_store_to_db(&mut conn, &parsed);
            }
        }
    }

    let mut anime_list = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT raw_json FROM anime_items ORDER BY sort_idx ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            if let Ok(v) = serde_json::from_str::<Value>(&r) {
                anime_list.push(v);
            }
        }
    }

    let mut series_sources = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT raw_json FROM series_items ORDER BY sort_idx ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            if let Ok(v) = serde_json::from_str::<Value>(&r) {
                series_sources.push(v);
            }
        }
    }

    let saved_at: i64 = conn
        .query_row("SELECT v FROM meta_kv WHERE k = 'savedAt'", [], |r| {
            let s: String = r.get(0)?;
            Ok(s.parse::<i64>().unwrap_or(0))
        })
        .unwrap_or(0);

    if anime_list.is_empty() && series_sources.is_empty() && saved_at == 0 {
        return Ok(String::new());
    }

    let out = StorePayload {
        anime_list,
        series_sources,
        saved_at,
    };
    serde_json::to_string(&out).map_err(|e| e.to_string())
}
#[tauri::command]
fn cmd_save_data(json: String) -> Result<(), String> {
    let mut conn = open_db()?;
    let parsed: StorePayload = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    write_full_store_to_db(&mut conn, &parsed)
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

    let old_db = resolve_db_file();
    let new_db = target.join("animeshelf.db");
    if old_db.exists() && old_db != new_db {
        let _ = fs::copy(&old_db, &new_db);
    }

    fs::write(pointer_file(), target.to_string_lossy().as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
fn cmd_wipe_all_disk_data() -> Result<(), String> {
    let mut conn = open_db()?;
    let empty = StorePayload {
        anime_list: vec![],
        series_sources: vec![],
        saved_at: 9999999999999,
    };
    write_full_store_to_db(&mut conn, &empty)?;
    let _ = conn.execute_batch("VACUUM;");
    let legacy_json = resolve_storage_dir().join("animeshelf_data.json");
    if legacy_json.exists() {
        let _ = fs::remove_file(legacy_json);
    }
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
