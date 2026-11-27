#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tauri::{WebviewUrl, WebviewWindowBuilder};

const INJECTED_SCRIPT: &str = r#"
(function() {
  if (window.__ANIMESHELF_INJECTED__) return;
  window.__ANIMESHELF_INJECTED__ = true;

  // 1. 屏蔽原生 confirm 干扰（导入默认直接全量覆盖）
  const origConfirm = window.confirm;
  window.confirm = function(msg) {
    if (msg && msg.includes('合并导入')) return false;
    return origConfirm ? origConfirm.apply(this, arguments) : true;
  };

  // 2. 拦截 animeshelf: 协议交由 Rust 原生唤醒本机程序
  document.addEventListener('click', function(e) {
    const a = e.target.closest('a[href^="animeshelf:"]');
    if (a) {
      e.preventDefault();
      e.stopPropagation();
      window.__TAURI__.core.invoke('open_animeshelf_uri', { uri: a.getAttribute('href') });
    }
  }, true);

  // 3. 注入右下角悬浮工具栏
  window.addEventListener('DOMContentLoaded', function() {
    const bar = document.createElement('div');
    bar.style.cssText = 'position:fixed;bottom:18px;left:18px;z-index:9998;display:flex;gap:8px;background:rgba(255,255,255,0.95);padding:6px 10px;border-radius:10px;box-shadow:0 4px 16px rgba(0,0,0,0.12);border:1px solid #e5e7eb;font-size:12px;';
    bar.innerHTML = `
      <button id="tb-bgm" style="background:#4f46e5;color:#fff;border:none;border-radius:6px;padding:5px 10px;font-weight:700;cursor:pointer;">⚡ 自动补全资料</button>
      <button id="tb-open-dir" style="background:#f3f4f6;color:#1f2937;border:1px solid #d1d5db;border-radius:6px;padding:5px 10px;font-weight:600;cursor:pointer;">📂 打开数据目录</button>
      <button id="tb-set-dir" style="background:#f3f4f6;color:#1f2937;border:1px solid #d1d5db;border-radius:6px;padding:5px 10px;font-weight:600;cursor:pointer;">⚙️ 自定义目录</button>
    `;
    document.body.appendChild(bar);

    document.getElementById('tb-open-dir').onclick = () => window.__TAURI__.core.invoke('open_data_dir');
    document.getElementById('tb-set-dir').onclick = () => showCustomDirModal();
    document.getElementById('tb-bgm').onclick = () => showBgmSyncModal();
  });

  // 自定义数据目录 HTML 模态弹窗（绕开桌面端禁用 prompt）
  async function showCustomDirModal() {
    const curDir = await window.__TAURI__.core.invoke('get_data_dir');
    const mask = document.createElement('div');
    mask.style.cssText = 'position:fixed;inset:0;background:rgba(0,0,0,0.45);z-index:10000;display:flex;align-items:center;justify-content:center;';
    mask.innerHTML = `
      <div style="background:#fff;border-radius:12px;padding:20px;width:520px;max-width:92vw;box-shadow:0 10px 30px rgba(0,0,0,0.2);">
        <h3 style="margin:0 0 8px;font-size:16px;">⚙️ 设置便携数据保存目录</h3>
        <p style="margin:0 0 12px;font-size:12px;color:#6b7280;">默认保存在软件同级 <b>Data</b> 文件夹。修改后重启软件生效：</p>
        <input id="inp-custom-dir" type="text" value="${curDir.replace(/"/g, '&quot;')}" style="width:100%;padding:8px 10px;border:1px solid #d1d5db;border-radius:8px;font-size:13px;margin-bottom:14px;" />
        <div style="display:flex;justify-content:flex-end;gap:8px;">
          <button id="btn-dir-reset" style="padding:6px 12px;border-radius:6px;border:1px solid #d1d5db;background:#fff;cursor:pointer;">恢复默认 Data 目录</button>
          <button id="btn-dir-cancel" style="padding:6px 12px;border-radius:6px;border:1px solid #d1d5db;background:#fff;cursor:pointer;">取消</button>
          <button id="btn-dir-save" style="padding:6px 14px;border-radius:6px;border:none;background:#4f46e5;color:#fff;font-weight:700;cursor:pointer;">保存设置</button>
        </div>
      </div>
    `;
    document.body.appendChild(mask);
    mask.querySelector('#btn-dir-cancel').onclick = () => mask.remove();
    mask.querySelector('#btn-dir-reset').onclick = async () => {
      await window.__TAURI__.core.invoke('set_custom_data_dir', { path: '' });
      alert('已恢复默认 Data 目录，重启程序后生效！');
      mask.remove();
    };
    mask.querySelector('#btn-dir-save').onclick = async () => {
      const val = mask.querySelector('#inp-custom-dir').value.trim();
      await window.__TAURI__.core.invoke('set_custom_data_dir', { path: val });
      alert('保存成功！重启程序后数据将读写新目录。');
      mask.remove();
    };
  }
  // Bangumi 三合一自动补全资料弹窗
  async function showBgmSyncModal() {
    const raw = localStorage.getItem('anime_tracker_data_v9');
    if (!raw) return alert('当前看板暂无数据可补全');
    const store = JSON.parse(raw);
    const allItems = [
      ...(store.animeList || []).map(x => ({ kind: 'anime', subjType: 2, ref: x, title: x.title, sub: x.seriesPartLabel || '' })),
      ...(store.seriesSources || []).map(x => ({ kind: 'source', subjType: 1, ref: x, title: x.title, sub: x.type || '' }))
    ];
    if (!allItems.length) return alert('当前列表为空');

    const mask = document.createElement('div');
    mask.style.cssText = 'position:fixed;inset:0;background:rgba(0,0,0,0.45);z-index:10000;display:flex;align-items:center;justify-content:center;';
    mask.innerHTML = `
      <div style="background:#fff;border-radius:12px;padding:20px;width:680px;max-width:94vw;max-height:85vh;display:flex;flex-direction:column;box-shadow:0 10px 30px rgba(0,0,0,0.2);">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px;">
          <h3 style="margin:0;font-size:16px;">⚡ Bangumi 开放数据库自动补全核对</h3>
          <button id="bgm-close" style="background:none;border:none;font-size:20px;cursor:pointer;">×</button>
        </div>
        <p style="margin:0 0 10px;font-size:12px;color:#6b7280;">安全补全总集/卷数、首播日期、原名评分简介与条目链接（<b>绝不覆盖</b>已看/已读进度与本地路径）：</p>
        <div id="bgm-list" style="flex:1;overflow-y:auto;border:1px solid #e5e7eb;border-radius:8px;padding:10px;display:flex;flex-direction:column;gap:8px;font-size:13px;">
          <div style="text-align:center;padding:20px;color:#6b7280;">正在检索 Bangumi 数据库，请稍候...</div>
        </div>
        <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:12px;">
          <button id="bgm-cancel" style="padding:6px 14px;border-radius:6px;border:1px solid #d1d5db;background:#fff;cursor:pointer;">关闭</button>
          <button id="bgm-apply" disabled style="padding:6px 16px;border-radius:6px;border:none;background:#059669;color:#fff;font-weight:700;cursor:pointer;">写入已勾选补全</button>
        </div>
      </div>
    `;
    document.body.appendChild(mask);
    mask.querySelector('#bgm-close').onclick = () => mask.remove();
    mask.querySelector('#bgm-cancel').onclick = () => mask.remove();

    const listEl = mask.querySelector('#bgm-list');
    const results = [];
    for (const item of allItems) {
      const kw = (item.title + ' ' + item.sub).replace(/（.*?）|\(.*?\)/g, '').trim();
      try {
        const res = await fetch(`https://bgm.tv{encodeURIComponent(kw)}?type=${item.subjType}&responseGroup=medium&max_results=1`, {
          headers: { 'User-Agent': 'AnimeShelfPro/1.0' }
        });
        const data = await res.json();
        const hit = data && data.list && data.list[0];
        if (hit) results.push({ item, hit });
      } catch (e) {}
    }

    if (!results.length) {
      listEl.innerHTML = '<div style="text-align:center;padding:20px;color:#6b7280;">未匹配到可补全的条目，请检查网络或作品名称。</div>';
      return;
    }

    listEl.innerHTML = results.map((r, idx) => {
      const nameCn = r.hit.name_cn || r.hit.name;
      const eps = r.hit.eps_count || r.hit.eps || '未知';
      const air = r.hit.air_date || '未知';
      const score = (r.hit.rating && r.hit.rating.score) ? `${r.hit.rating.score}分` : '';
      return `
        <label style="display:flex;gap:10px;align-items:flex-start;padding:8px;border:1px solid #e5e7eb;border-radius:8px;background:#f9fafb;cursor:pointer;">
          <input type="checkbox" class="bgm-cb" data-idx="${idx}" checked style="margin-top:4px;" />
          <div style="flex:1;">
            <div style="font-weight:700;">${r.item.title} <span style="color:#4f46e5;">➔ ${nameCn}</span></div>
            <div style="font-size:12px;color:#4b5563;margin-top:2px;">
              匹配类型：${r.item.subjType === 2 ? '动画' : '书籍'} · 集/卷数：<b>${eps}</b> · 首播/发行：<b>${air}</b> ${score ? '· 评分：<b>' + score + '</b>' : ''}
            </div>
          </div>
        </label>
      `;
    }).join('');

    const applyBtn = mask.querySelector('#bgm-apply');
    applyBtn.disabled = false;
    applyBtn.onclick = () => {
      let count = 0;
      mask.querySelectorAll('.bgm-cb:checked').forEach(cb => {
        const { item, hit } = results[Number(cb.dataset.idx)];
        const bgmUrl = `https://bgm.tv{hit.id}`;
        const scoreStr = (hit.rating && hit.rating.score) ? `Bangumi ${hit.rating.score}分` : '';
        const origName = hit.name && hit.name !== item.title ? `原名：${hit.name}` : '';
        const summary = hit.summary ? hit.summary.replace(/\s+/g, ' ').slice(0, 90) + '...' : '';

        if (item.kind === 'anime') {
          if (hit.eps_count > 0 && (!item.ref.totalEp || item.ref.totalEp === 12)) item.ref.totalEp = hit.eps_count;
          if (hit.air_date && !item.ref.startDate && !item.ref.isCompleted) item.ref.startDate = hit.air_date;
          item.ref.links = item.ref.links || [];
          if (!item.ref.links.some(l => l.url === bgmUrl)) item.ref.links.push({ label: 'Bangumi', url: bgmUrl });
          item.ref.notes = item.ref.notes || [];
          const infoNote = [origName, scoreStr, summary].filter(Boolean).join(' | ');
          if (infoNote && !item.ref.notes.some(n => n.includes('Bangumi'))) item.ref.notes.push(infoNote);
        } else {
          if (hit.eps_count > 0 && !item.ref.total) item.ref.total = hit.eps_count;
          item.ref.links = item.ref.links || [];
          if (!item.ref.links.some(l => l.url === bgmUrl)) item.ref.links.push({ label: 'Bangumi', url: bgmUrl });
          const infoNote = [origName, scoreStr].filter(Boolean).join(' · ');
          if (infoNote && !(item.ref.note || '').includes('Bangumi')) {
            item.ref.note = item.ref.note ? `${item.ref.note} | ${infoNote}` : infoNote;
          }
        }
        count++;
      });
      store.savedAt = Date.now();
      localStorage.setItem('anime_tracker_data_v9', JSON.stringify(store));
      alert(`已成功补全 ${count} 条资料，页面即将刷新生效！`);
      location.reload();
    };
  }
})();
"#;

fn get_exe_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn resolve_data_dir() -> PathBuf {
    let exe_dir = get_exe_dir();
    let cfg_file = exe_dir.join("animeshelf_path.cfg");
    if let Ok(custom) = fs::read_to_string(&cfg_file) {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            let _ = fs::create_dir_all(&p);
            return p;
        }
    }
    let default_dir = exe_dir.join("Data");
    let _ = fs::create_dir_all(&default_dir);
    default_dir
}

fn decode_hex_utf16(hex_str: &str) -> String {
    let mut u16_buf = Vec::new();
    let bytes = hex_str.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if let Ok(chunk) = std::str::from_utf8(&bytes[i..i + 4]) {
            if let Ok(code) = u16::from_str_radix(chunk, 16) {
                u16_buf.push(code);
            }
        }
        i += 4;
    }
    String::from_utf16_lossy(&u16_buf)
}

#[tauri::command]
fn get_data_dir() -> String {
    resolve_data_dir().to_string_lossy().to_string()
}

#[tauri::command]
fn set_custom_data_dir(path: String) -> Result<(), String> {
    let cfg_file = get_exe_dir().join("animeshelf_path.cfg");
    if path.trim().is_empty() {
        let _ = fs::remove_file(cfg_file);
    } else {
        fs::write(cfg_file, path.trim()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn open_data_dir() {
    let dir = resolve_data_dir();
    let _ = Command::new("explorer.exe").arg(dir).spawn();
}

#[tauri::command]
fn open_animeshelf_uri(uri: String) {
    let rest = uri.strip_prefix("animeshelf:").unwrap_or(&uri);
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() < 2 {
        return;
    }
    let action = parts[0].to_lowercase();
    let target_path = decode_hex_utf16(parts[1]);
    let custom_exe = if parts.len() >= 3 {
        decode_hex_utf16(parts[2])
    } else {
        String::new()
    };

    if target_path.is_empty() {
        return;
    }

    match action.as_str() {
        "reveal" => {
            let _ = Command::new("explorer.exe")
                .arg(format!("/select,{}", target_path))
                .spawn();
        }
        "openas" => {
            let _ = Command::new("rundll32.exe")
                .args(["shell32.dll,OpenAs_RunDLL", &target_path])
                .spawn();
        }
        "with" if !custom_exe.is_empty() => {
            let _ = Command::new(custom_exe).arg(&target_path).spawn();
        }
        _ => {
            let _ = Command::new("cmd")
                .args(["/C", "start", "", &target_path])
                .spawn();
        }
    }
}

fn main() {
    let data_dir = resolve_data_dir();

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_data_dir,
            set_custom_data_dir,
            open_data_dir,
            open_animeshelf_uri
        ])
        .setup(move |app| {
            let main_window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("追番养肥看板 Pro")
                .inner_size(1440.0, 900.0)
                .min_inner_size(1000.0, 680.0)
                .center()
                .data_directory(data_dir.clone())
                .initialization_script(INJECTED_SCRIPT)
                .build()?;

            let _ = main_window.show();
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
