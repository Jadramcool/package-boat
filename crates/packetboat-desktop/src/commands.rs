//! Tauri 命令：状态查询、共享管理、接收目录、服务开关与进度。
//! 命令命名与 JSON 结构与 Go 版 Wails `DesktopApp` 对齐，前端用 `invoke` 调用。

use crate::clipboard::{self, ClipboardContent};
use crate::error::AppError;
use crate::state::{
    build_state, emit_error, emit_notice, emit_state_changed, Desktop, StatePayload,
};
use packetboat_core::catalog::Item;
use packetboat_core::history::HistoryEntry;
use packetboat_core::progress::{ActiveTransfer, TransferProgress};
use packetboat_core::settings::Settings;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// 桌面端运行时快照：一次 IPC 返回轮询所需的小体积数据。
/// 历史列表体积可能较大，仅在调用方明确需要时返回。
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct DesktopSnapshot {
    #[specta(type = u32)]
    pub catalog_revision: u64,
    pub devices: Vec<packetboat_core::auth::ConnectedDevice>,
    pub transfers: Vec<ActiveTransfer>,
    pub history: Option<Vec<HistoryEntry>>,
    pub progress: TransferProgress,
}

#[tauri::command]
#[specta::specta]
pub fn get_state(state: State<'_, Desktop>) -> StatePayload {
    build_state(&state)
}

/// 一次 IPC 获取设备、活跃传输、任务栏进度；历史可按需附带。
#[tauri::command]
#[specta::specta]
pub fn get_desktop_snapshot(state: State<'_, Desktop>, include_history: bool) -> DesktopSnapshot {
    DesktopSnapshot {
        catalog_revision: state.catalog.revision(),
        devices: state.host.connected_devices(),
        transfers: state.host.active_transfers(),
        history: include_history.then(|| state.host.transfer_history()),
        progress: state.host.progress().snapshot(),
    }
}

/// 当前已连接/已配对设备（服务未运行时返回空列表）。
#[tauri::command]
#[specta::specta]
pub fn get_connected_devices(
    state: State<'_, Desktop>,
) -> Vec<packetboat_core::auth::ConnectedDevice> {
    state.host.connected_devices()
}

/// 原位共享一批文件（来自拖拽或选择），返回本次新增的条目。
#[tauri::command]
#[specta::specta]
pub async fn add_linked_files(
    app: AppHandle,
    state: State<'_, Desktop>,
    paths: Vec<String>,
) -> Result<Vec<Item>, AppError> {
    match state.catalog.add_linked(&paths) {
        Ok(items) => {
            emit_state_changed(&app);
            Ok(items)
        }
        Err(err) => {
            emit_error(&app, &err);
            Err(err.into())
        }
    }
}

/// 读取系统剪贴板：文件管理器复制的文件路径优先，否则回退到文本。
#[tauri::command]
#[specta::specta]
pub async fn read_clipboard_content() -> Result<ClipboardContent, AppError> {
    tauri::async_runtime::spawn_blocking(clipboard::read_clipboard_content)
        .await
        .map_err(|err| AppError::new(format!("读取剪贴板任务失败：{err}")))?
}

/// 弹出文件选择对话框并原位共享所选文件。
#[tauri::command]
#[specta::specta]
pub async fn choose_linked_files(
    app: AppHandle,
    state: State<'_, Desktop>,
) -> Result<Vec<Item>, AppError> {
    let picked = app
        .dialog()
        .file()
        .set_title("选择要共享的文件（不会复制或移动）")
        .blocking_pick_files();
    let Some(files) = picked else {
        return Ok(Vec::new());
    };
    let paths: Vec<String> = files
        .into_iter()
        .filter_map(|file| file.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    add_linked_files(app, state, paths).await
}

/// 取消共享：只移出共享清单，不删除磁盘文件（含本地文件 / 远程接收）。
#[tauri::command]
#[specta::specta]
pub fn unshare(app: AppHandle, state: State<'_, Desktop>, id: String) -> Result<(), AppError> {
    match state.catalog.remove(&id) {
        Ok(_) => {
            emit_state_changed(&app);
            Ok(())
        }
        Err(err) => {
            emit_error(&app, &err);
            Err(err.into())
        }
    }
}

/// 清空共享清单，但不删除原位共享文件或接收目录中的实际文件。
#[tauri::command]
#[specta::specta]
pub fn clear_shared_files(app: AppHandle, state: State<'_, Desktop>) -> Result<u32, AppError> {
    match state.catalog.clear() {
        Ok(count) => {
            emit_state_changed(&app);
            Ok(count as u32)
        }
        Err(err) => {
            emit_error(&app, &err);
            Err(err.into())
        }
    }
}

/// 选择远程上传文件的接收目录；更新设置后重启局域网服务。
#[tauri::command]
#[specta::specta]
pub async fn choose_receive_directory(
    app: AppHandle,
    state: State<'_, Desktop>,
) -> Result<String, AppError> {
    let current = state.settings.get().receive_dir;
    let picked = app
        .dialog()
        .file()
        .set_title("选择远程上传文件的接收目录")
        .set_directory(PathBuf::from(&current))
        .blocking_pick_folder();
    let Some(folder) = picked else {
        return Ok(current);
    };
    let directory = folder
        .into_path()
        .map_err(|err| AppError::new(err.to_string()))?
        .to_string_lossy()
        .into_owned();

    let updated = state
        .settings
        .set_receive_dir(&directory)
        .inspect_err(|err| emit_error(&app, err))?;

    if let Err(err) = state.host.restart().await {
        emit_error(&app, &err);
        return Err(err.into());
    }
    emit_state_changed(&app);
    Ok(updated.receive_dir)
}

/// 开关局域网服务器。
#[tauri::command]
#[specta::specta]
pub async fn toggle_server(app: AppHandle, state: State<'_, Desktop>) -> Result<(), AppError> {
    let result = if state.host.state().running {
        state.host.stop().await;
        Ok(())
    } else {
        state.host.start().await
    };
    match result {
        Ok(()) => {
            emit_state_changed(&app);
            Ok(())
        }
        Err(err) => {
            emit_error(&app, &err);
            Err(err.into())
        }
    }
}

/// 更新「是否需要配对码访问」开关；服务运行中时重启以生效。
#[tauri::command]
#[specta::specta]
pub async fn set_require_pairing(
    app: AppHandle,
    state: State<'_, Desktop>,
    enabled: bool,
) -> Result<Settings, AppError> {
    let updated = state
        .settings
        .set_require_pairing(enabled)
        .inspect_err(|err| emit_error(&app, err))?;

    if state.host.state().running {
        if let Err(err) = state.host.restart().await {
            emit_error(&app, &err);
            return Err(err.into());
        }
    }
    emit_state_changed(&app);
    Ok(updated)
}

/// 更新「是否展示接收目录内既有文件」开关；服务运行中时重启以生效。
#[tauri::command]
#[specta::specta]
pub async fn set_share_receive_dir(
    app: AppHandle,
    state: State<'_, Desktop>,
    enabled: bool,
) -> Result<Settings, AppError> {
    let updated = state
        .settings
        .set_share_receive_dir(enabled)
        .inspect_err(|err| emit_error(&app, err))?;

    // 即使服务未运行，也同步 catalog 扫描根，保证桌面清单立刻反映。
    // 不在此重置隐藏名单：恢复已移出项走独立的「重新扫描」按钮。
    if enabled {
        state
            .catalog
            .set_inbox_dir(Some(updated.receive_dir.clone().into()));
    } else {
        state.catalog.set_inbox_dir(None);
    }

    if state.host.state().running {
        if let Err(err) = state.host.restart().await {
            emit_error(&app, &err);
            return Err(err.into());
        }
    }
    emit_state_changed(&app);
    Ok(updated)
}

/// 重新扫描接收目录：把此前「移出清单」的本地文件加回共享清单（不删除磁盘文件）。
/// 返回本次取消隐藏的路径条数。
#[tauri::command]
#[specta::specta]
pub fn rescan_receive_dir(app: AppHandle, state: State<'_, Desktop>) -> Result<u32, AppError> {
    match state.catalog.rescan_inbox() {
        Ok(restored) => {
            emit_state_changed(&app);
            Ok(restored as u32)
        }
        Err(err) => {
            emit_error(&app, &err);
            Err(err.into())
        }
    }
}

/// 手动刷新配对码（热更新，不重启服务）。返回新的六位码。
/// 已配对设备的会话仍然有效；新设备需使用新码。
#[tauri::command]
#[specta::specta]
pub fn refresh_access_code(app: AppHandle, state: State<'_, Desktop>) -> Result<String, AppError> {
    match state.host.refresh_access_code() {
        Ok(code) => {
            emit_state_changed(&app);
            emit_notice(&app, "配对码已刷新，请使用新码配对".to_string());
            Ok(code)
        }
        Err(err) => {
            emit_error(&app, &err);
            Err(err.into())
        }
    }
}

/// 在资源管理器中显示条目所在目录。
#[tauri::command]
#[specta::specta]
pub fn reveal_item(state: State<'_, Desktop>, id: String) -> Result<(), AppError> {
    let (item, _) = state
        .catalog
        .resolve(&id)
        .map_err(|_| AppError::new("文件不可用"))?;
    tauri_plugin_opener::reveal_item_in_dir(PathBuf::from(item.local_path))
        .map_err(|err| AppError::new(err.to_string()))
}

/// 当前传输进度（任务栏进度条轮询）。
#[tauri::command]
#[specta::specta]
pub fn get_transfer_progress(state: State<'_, Desktop>) -> TransferProgress {
    state.host.progress().snapshot()
}

/// 当前活跃传输任务（桌面端「传输中」实时监控）。
#[tauri::command]
#[specta::specta]
pub fn get_active_transfers(state: State<'_, Desktop>) -> Vec<ActiveTransfer> {
    state.host.active_transfers()
}

/// 主机侧传输历史（已完成/取消/中断，新到旧；落盘元数据）。
#[tauri::command]
#[specta::specta]
pub fn get_transfer_history(
    state: State<'_, Desktop>,
) -> Vec<packetboat_core::history::HistoryEntry> {
    state.host.transfer_history()
}

/// 读取文本投递正文，供桌面端一键复制。
#[tauri::command]
#[specta::specta]
pub fn get_note_content(state: State<'_, Desktop>, id: String) -> Result<String, AppError> {
    state.host.note_content(&id).map_err(AppError::new)
}

/// 桌面主程序直接投递文本，写入接收目录并加入共享清单。
#[tauri::command]
#[specta::specta]
pub async fn create_note(
    app: AppHandle,
    state: State<'_, Desktop>,
    title: String,
    content: String,
) -> Result<Item, AppError> {
    match state.host.create_note(&title, &content).await {
        Ok(item) => {
            emit_state_changed(&app);
            emit_notice(&app, "文本已投递并加入共享清单");
            Ok(item)
        }
        Err(err) => {
            emit_error(&app, &err);
            Err(err.into())
        }
    }
}

/// 清空传输历史，返回删除条数。
#[tauri::command]
#[specta::specta]
pub fn clear_transfer_history(app: AppHandle, state: State<'_, Desktop>) -> Result<u32, AppError> {
    match state.host.clear_transfer_history() {
        Ok(count) => {
            emit_state_changed(&app);
            Ok(count)
        }
        Err(err) => {
            emit_error(&app, &err);
            Err(err.into())
        }
    }
}

/// 更新隐藏到托盘后释放 WebView 的等待时间；0 表示保持常驻。
#[tauri::command]
#[specta::specta]
pub fn set_low_memory_tray_minutes(
    app: AppHandle,
    state: State<'_, Desktop>,
    minutes: u32,
) -> Result<Settings, AppError> {
    let updated = state
        .settings
        .set_low_memory_tray_minutes(i64::from(minutes))
        .inspect_err(|err| emit_error(&app, err))?;
    emit_state_changed(&app);
    Ok(updated)
}

/// 更新传输历史保留天数（0–365；0 关闭并清空）。无需重启服务。
#[tauri::command]
#[specta::specta]
pub async fn set_history_retention(
    app: AppHandle,
    state: State<'_, Desktop>,
    days: u32,
) -> Result<Settings, AppError> {
    if days > 365 {
        return Err(AppError::new("历史保留天数需在 0–365 之间"));
    }
    let previous_days = state.settings.get().history_retention_days;
    let updated = state
        .settings
        .set_history_retention_days(i64::from(days))
        .inspect_err(|err| emit_error(&app, err))?;
    if let Err(err) = state.host.set_history_retention_days(days) {
        // 历史存储失败时回滚设置，避免 UI/磁盘配置与实际历史策略不一致。
        let _ = state.settings.set_history_retention_days(previous_days);
        emit_error(&app, &err);
        return Err(err.into());
    }
    emit_state_changed(&app);
    Ok(updated)
}

/// 主动停止一个传输任务（从列表移除，并中止对应下载流）。
#[tauri::command]
#[specta::specta]
pub fn cancel_transfer(state: State<'_, Desktop>, id: String) -> Result<bool, AppError> {
    Ok(state.host.cancel_transfer(&id))
}

/// 暂停传输任务。
#[tauri::command]
#[specta::specta]
pub fn pause_transfer(state: State<'_, Desktop>, id: String) -> Result<bool, AppError> {
    Ok(state.host.pause_transfer(&id))
}

/// 继续传输任务。
#[tauri::command]
#[specta::specta]
pub fn resume_transfer(state: State<'_, Desktop>, id: String) -> Result<bool, AppError> {
    Ok(state.host.resume_transfer(&id))
}

/// 从任务栏拖入文件：直接把路径加入原位共享（非命令，供窗口事件调用）。
pub fn add_linked_from_paths(app: &AppHandle, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let state = app.state::<Desktop>();
    let strings: Vec<String> = paths
        .into_iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    match state.catalog.add_linked(&strings) {
        Ok(items) => {
            emit_state_changed(app);
            let message = if items.is_empty() {
                "所选文件已经在共享清单中。".to_string()
            } else {
                format!("已添加 {} 个共享文件", items.len())
            };
            emit_notice(app, message);
        }
        Err(err) => emit_error(app, err),
    }
}
