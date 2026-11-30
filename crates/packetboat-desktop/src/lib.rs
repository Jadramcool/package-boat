//! PacketBoat 桌面端（Tauri 2）：把 packetboat-core 的服务器/目录表/设置桥接给前端。
//!
//! 模块划分：
//! - [`commands`]：暴露给前端的 Tauri 命令
//! - [`events`]：类型安全的前端事件
//! - [`state`]：共享状态与前端状态快照
//! - [`error`]：统一错误类型（序列化为字符串）
//! - [`tray`]：系统托盘
//! - [`window`]：窗口与进程生命周期

mod clipboard;
mod commands;
mod error;
mod events;
mod runtime_events;
mod state;
mod tray;
mod window;

use events::{ErrorNotice, StateChanged, SuccessNotice, TransfersChanged, WindowVisibilityChanged};
use state::{emit_state_changed, emit_window_visibility, Desktop};
use tauri::{Manager, WindowEvent};
use tauri_specta::{collect_commands, collect_events, Builder};
use tracing::{info, warn};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 调试构建时把命令/事件/类型导出为 TypeScript 绑定文件。
/// 路径基于 crate 根目录解析，无论从哪个工作目录启动都有效。
#[cfg(debug_assertions)]
fn export_bindings(builder: &Builder<tauri::Wry>) {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src/bindings.ts");
    builder
        .export(specta_typescript::Typescript::default(), &path)
        .expect("导出前端 bindings 失败");
    // specta 的多行 union 会在每行尾生成空格；统一去除，避免 git diff --check 失败。
    let source = std::fs::read_to_string(&path).expect("读取前端 bindings 失败");
    let normalized = source
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(&path, normalized).expect("格式化前端 bindings 失败");
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    /// 运行 `cargo test` 即可重新生成前端 bindings.ts。
    #[test]
    fn exports_typescript_bindings() {
        let builder = Builder::<tauri::Wry>::new()
            .commands(collect_commands![
                commands::get_state,
                commands::get_desktop_snapshot,
                commands::get_connected_devices,
                commands::get_active_transfers,
                commands::get_transfer_history,
                commands::get_note_content,
                commands::create_note,
                commands::clear_transfer_history,
                commands::set_history_retention,
                commands::set_low_memory_tray_minutes,
                commands::cancel_transfer,
                commands::pause_transfer,
                commands::resume_transfer,
                commands::add_linked_files,
                commands::read_clipboard_content,
                commands::choose_linked_files,
                commands::unshare,
                commands::clear_shared_files,
                commands::choose_receive_directory,
                commands::toggle_server,
                commands::set_require_pairing,
                commands::set_share_receive_dir,
                commands::rescan_receive_dir,
                commands::refresh_access_code,
                commands::reveal_item,
                commands::get_transfer_progress,
            ])
            .events(collect_events![
                StateChanged,
                ErrorNotice,
                SuccessNotice,
                WindowVisibilityChanged,
                TransfersChanged,
            ]);
        export_bindings(&builder);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let paths = match packetboat_core::appdata::default_paths() {
        Ok(paths) => paths,
        Err(message) => {
            eprintln!("无法确定用户数据目录：{message}");
            std::process::exit(1);
        }
    };
    if let Err(message) = packetboat_core::appdata::ensure(&paths) {
        eprintln!("初始化用户数据目录：{message}");
        std::process::exit(1);
    }

    let catalog = match packetboat_core::catalog::Catalog::open(paths.catalog.clone()) {
        Ok(catalog) => std::sync::Arc::new(catalog),
        Err(message) => {
            eprintln!("读取共享目录表失败：{message}");
            std::process::exit(1);
        }
    };
    let device_name = window::default_device_name();
    let settings = match packetboat_core::settings::Store::open(
        paths.settings.clone(),
        packetboat_core::settings::Settings::defaults(device_name, paths.receive_dir.clone()),
    ) {
        Ok(store) => std::sync::Arc::new(store),
        Err(message) => {
            eprintln!("读取设置失败：{message}");
            std::process::exit(1);
        }
    };
    let host = std::sync::Arc::new(packetboat_core::host::HostManager::new(
        catalog.clone(),
        settings.clone(),
        VERSION,
        paths.history.clone(),
    ));

    let builder = Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            commands::get_state,
            commands::get_desktop_snapshot,
            commands::get_connected_devices,
            commands::get_active_transfers,
            commands::get_transfer_history,
            commands::get_note_content,
            commands::create_note,
            commands::clear_transfer_history,
            commands::set_history_retention,
            commands::set_low_memory_tray_minutes,
            commands::cancel_transfer,
            commands::pause_transfer,
            commands::resume_transfer,
            commands::add_linked_files,
            commands::read_clipboard_content,
            commands::choose_linked_files,
            commands::unshare,
            commands::clear_shared_files,
            commands::choose_receive_directory,
            commands::toggle_server,
            commands::set_require_pairing,
            commands::set_share_receive_dir,
            commands::rescan_receive_dir,
            commands::refresh_access_code,
            commands::reveal_item,
            commands::get_transfer_progress,
        ])
        .events(collect_events![
            StateChanged,
            ErrorNotice,
            SuccessNotice,
            WindowVisibilityChanged,
            TransfersChanged,
        ]);

    // 调试构建时把命令/事件/类型导出为 TypeScript，前端据此获得类型安全封装。
    #[cfg(debug_assertions)]
    export_bindings(&builder);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Desktop {
            catalog,
            settings,
            host,
            version: VERSION.to_string(),
            webview_release_generation: std::sync::atomic::AtomicU64::new(0),
            #[cfg(target_os = "linux")]
            shutdown_started: std::sync::atomic::AtomicBool::new(false),
        })
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            tray::create_tray(app)?;
            runtime_events::spawn_transfer_events(app.handle().clone());

            // 启动时自动开启局域网服务（与 Go 版 `startup` 一致）
            let host = app.state::<Desktop>().host.clone();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let result = host.start().await;
                if let Err(err) = &result {
                    warn!("启动局域网服务失败: {err}");
                } else {
                    info!("局域网服务已启动");
                }
                // 无论成败都广播状态：前端 initialize 的 get_state 会与本任务
                // 竞速，缺少这一步 UI 会卡在"服务已停止"直到下一次用户操作。
                emit_state_changed(&handle);
            });
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // 关闭窗口 → 最小化到托盘（局域网服务继续运行）
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                emit_window_visibility(window.app_handle(), false);
                let _ = window.hide();
                window::schedule_webview_release(window.app_handle());
            }
            // 标题栏最小化/还原：暂停或恢复前端轮询。
            WindowEvent::Resized(_) => {
                let visible =
                    window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false);
                emit_window_visibility(window.app_handle(), visible);
            }
            WindowEvent::Focused(true) => {
                emit_window_visibility(window.app_handle(), true);
            }
            // 任务栏/窗口拖放文件 → 原位共享
            WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                commands::add_linked_from_paths(window.app_handle(), paths.clone());
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("error while building PacketBoat desktop")
        .run(|_app, event| match event {
            // 低内存托盘模式会销毁最后一个窗口；无退出码的 ExitRequested 必须阻止。
            tauri::RunEvent::ExitRequested {
                api, code: None, ..
            } => api.prevent_exit(),
            // Linux/WebKitGTK 在进程退出时可能遗留 WebProcess。先阻止退出，主线程
            // 终止内容进程并等待其消失，再以同一退出码结束，覆盖托盘退出和更新重启。
            #[cfg(target_os = "linux")]
            tauri::RunEvent::ExitRequested {
                api,
                code: Some(code),
                ..
            } => {
                let desktop = _app.state::<Desktop>();
                if desktop
                    .shutdown_started
                    .swap(true, std::sync::atomic::Ordering::SeqCst)
                {
                    return;
                }
                api.prevent_exit();
                let app = _app.clone();
                tauri::async_runtime::spawn(async move {
                    window::release_web_process_for_exit(&app).await;
                    app.exit(code);
                });
            }
            _ => {}
        });
}
