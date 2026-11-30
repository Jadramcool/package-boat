//! 窗口与进程生命周期辅助。

use crate::state::{emit_window_visibility, Desktop};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tracing::warn;

/// 显示并聚焦主窗口（若窗口未创建则先创建）。
pub fn show_main_window(app: &AppHandle) {
    cancel_webview_release(app);
    match app.get_webview_window("main") {
        Some(window) => {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
            emit_window_visibility(app, true);
        }
        None => {
            if let Ok(builder) = tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("PacketBoat · 局域网投递站")
            .inner_size(1180.0, 780.0)
            .min_inner_size(860.0, 620.0)
            .decorations(false)
            .center()
            .build()
            {
                let _ = builder.set_focus();
                emit_window_visibility(app, true);
            }
        }
    }
}

/// 默认设备名：优先取主机名，缺失时使用固定文案。
/// 取消尚未触发的低内存释放任务。
pub fn cancel_webview_release(app: &AppHandle) {
    if let Some(desktop) = app.try_state::<Desktop>() {
        desktop
            .webview_release_generation
            .fetch_add(1, Ordering::SeqCst);
    }
}

/// 窗口隐藏后按设置延迟销毁 WebView；托盘和局域网服务保持运行。
pub fn schedule_webview_release(app: &AppHandle) {
    let Some(desktop) = app.try_state::<Desktop>() else {
        return;
    };
    let generation = desktop
        .webview_release_generation
        .fetch_add(1, Ordering::SeqCst)
        + 1;
    let Some(delay) = webview_release_delay(desktop.settings.get().low_memory_tray_minutes) else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(delay).await;
        // hide() 的原生可见性状态可能滞后于 CloseRequested；短暂重试，避免首次检查
        // 仍为 visible 时把任务静默吞掉。
        for _ in 0..20 {
            let Some(desktop) = app.try_state::<Desktop>() else {
                return;
            };
            if desktop.webview_release_generation.load(Ordering::SeqCst) != generation {
                return;
            }
            let Some(window) = app.get_webview_window("main") else {
                return;
            };
            if !window.is_visible().unwrap_or(true) && !window.is_minimized().unwrap_or(false) {
                #[cfg(target_os = "linux")]
                {
                    use webkit2gtk::WebViewExt;

                    // WebKitGTK 在最后一个 WebView 销毁后仍可能保留 WebProcess。
                    // 主线程内先终止内容进程，再销毁窗口，避免每次托盘恢复都累积新进程。
                    let window_for_destroy = window.clone();
                    let result = window.with_webview(move |webview| {
                        webview.inner().terminate_web_process();
                        if let Err(err) = window_for_destroy.destroy() {
                            warn!("释放隐藏窗口 WebView 失败: {err}");
                        }
                    });
                    if let Err(err) = result {
                        warn!("终止 Linux WebProcess 失败，改为直接销毁窗口: {err}");
                        if let Err(err) = window.destroy() {
                            warn!("释放隐藏窗口 WebView 失败: {err}");
                        }
                    }
                }
                #[cfg(not(target_os = "linux"))]
                if let Err(err) = window.destroy() {
                    warn!("释放隐藏窗口 WebView 失败: {err}");
                }
                return;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    });
}

fn webview_release_delay(minutes: i64) -> Option<Duration> {
    if minutes <= 0 {
        return None;
    }
    if let Ok(raw) = std::env::var("PACKETBOAT_LOW_MEMORY_TRAY_DELAY_MS") {
        if let Ok(milliseconds) = raw.parse::<u64>() {
            return Some(Duration::from_millis(milliseconds));
        }
    }
    Some(Duration::from_secs((minutes as u64).saturating_mul(60)))
}

/// 默认设备名：统一使用核心库的跨平台主机名解析。
pub fn default_device_name() -> String {
    packetboat_core::appdata::default_device_name()
}

/// Linux 退出前终止 WebKitGTK 内容进程，避免系统留下孤儿进程或崩溃报告。
#[cfg(target_os = "linux")]
pub async fn release_web_process_for_exit(app: &AppHandle) {
    use webkit2gtk::WebViewExt;

    if let Some(window) = app.get_webview_window("main") {
        let (terminated_tx, terminated_rx) = tokio::sync::oneshot::channel();
        let result = window.with_webview(move |webview| {
            webview.inner().terminate_web_process();
            let _ = terminated_tx.send(());
        });
        match result {
            Ok(()) => {
                let _ = tokio::time::timeout(Duration::from_secs(2), terminated_rx).await;
            }
            Err(err) => warn!("退出时终止 Linux WebProcess 失败: {err}"),
        }
    }

    for _ in 0..40 {
        if linux_web_process_children(std::process::id()).is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    warn!("退出前仍有 Linux WebProcess 未结束");
}

#[cfg(target_os = "linux")]
fn linux_web_process_children(parent_pid: u32) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
        .filter(|pid| {
            let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) else {
                return false;
            };
            let mut ppid = None;
            let mut is_web_process = false;
            for line in status.lines() {
                if let Some(value) = line.strip_prefix("Name:\t") {
                    is_web_process = value == "WebKitWebProcess";
                } else if let Some(value) = line.strip_prefix("PPid:\t") {
                    ppid = value.parse::<u32>().ok();
                }
            }
            is_web_process && ppid == Some(parent_pid)
        })
        .collect()
}
/// 退出：先优雅停止局域网服务，再退出进程。
pub fn quit_app(app: &AppHandle) {
    let app = app.clone();
    if let Some(desktop) = app.try_state::<Desktop>() {
        let host = desktop.host.clone();
        tauri::async_runtime::spawn(async move {
            host.stop().await;
            app.exit(0);
        });
    } else {
        app.exit(0);
    }
}
