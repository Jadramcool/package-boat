//! 将核心层传输版本变化合并为前端事件，避免活跃传输期间持续轮询 IPC。

use crate::events::TransfersChanged;
use crate::state::Desktop;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

const COALESCE: Duration = Duration::from_millis(200);

pub fn spawn_transfer_events(app: AppHandle) {
    let progress = app.state::<Desktop>().host.progress();
    let mut revision = progress.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            if revision.changed().await.is_err() {
                break;
            }
            // 高频块进度只推送合并后的最新快照，避免事件风暴。
            tokio::time::sleep(COALESCE).await;
            revision.borrow_and_update();
            let Some(window) = app.get_webview_window("main") else {
                continue;
            };
            if !window.is_visible().unwrap_or(false) {
                continue;
            }
            let payload = TransfersChanged {
                transfers: progress.list(),
                progress: progress.snapshot(),
            };
            let _ = payload.emit(&app);
        }
    });
}
