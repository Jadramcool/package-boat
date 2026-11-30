//! 桌面端共享状态与前端状态快照。

use crate::events::{ErrorNotice, StateChanged, SuccessNotice, WindowVisibilityChanged};
use packetboat_core::auth::ConnectedDevice;
use packetboat_core::catalog::{Catalog, Item};
use packetboat_core::host::{HostManager, HostState};
use packetboat_core::settings::{Settings, Store as SettingsStore};
use serde::Serialize;
#[cfg(target_os = "linux")]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;
use tauri::AppHandle;
use tauri_specta::Event;

/// 桌面端共享状态。
pub struct Desktop {
    pub catalog: Arc<Catalog>,
    pub settings: Arc<SettingsStore>,
    pub host: Arc<HostManager>,
    pub version: String,
    /// 窗口显示会递增该值，使尚未触发的低内存托盘释放任务失效。
    pub webview_release_generation: AtomicU64,
    /// 显式退出流程已经开始，避免 Linux WebProcess 清理后再次拦截退出。
    #[cfg(target_os = "linux")]
    pub shutdown_started: AtomicBool,
}

/// 返回给前端的完整状态快照（与 Go 版 `DesktopState` 字段一致）。
#[derive(Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub struct StatePayload {
    pub host: HostState,
    pub settings: Settings,
    pub items: Vec<Item>,
    #[specta(type = u32)]
    pub catalog_revision: u64,
    pub version: String,
    /// 已连接/已配对设备（服务未运行时为空）。
    pub devices: Vec<ConnectedDevice>,
}

pub fn build_state(state: &tauri::State<'_, Desktop>) -> StatePayload {
    StatePayload {
        host: state.host.state(),
        settings: state.settings.get(),
        items: state.catalog.list(),
        catalog_revision: state.catalog.revision(),
        version: state.version.clone(),
        devices: state.host.connected_devices(),
    }
}

pub fn emit_state_changed(app: &AppHandle) {
    let _ = StateChanged.emit(app);
}

pub fn emit_error(app: &AppHandle, message: impl std::fmt::Display) {
    let _ = ErrorNotice(message.to_string()).emit(app);
}

pub fn emit_notice(app: &AppHandle, message: impl std::fmt::Display) {
    let _ = SuccessNotice(message.to_string()).emit(app);
}

pub fn emit_window_visibility(app: &AppHandle, visible: bool) {
    let _ = WindowVisibilityChanged(visible).emit(app);
}
