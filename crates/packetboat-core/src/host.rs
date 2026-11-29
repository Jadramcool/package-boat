//! 桌面宿主管理：按设置启动/停止/重启局域网服务器，跟踪运行状态。
//! 对应 Go 版 `internal/host`。

use crate::auth::{AuthManager, ConnectedDevice};
use crate::catalog::Catalog;
use crate::history::TransferHistory;
use crate::network::{local_addresses, LocalAddress};
use crate::progress::{ActiveTransfer, TransferRegistry};
use crate::server::{Config, Server};
use crate::settings::Store as SettingsStore;
use serde::Serialize;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

/// 宿主运行状态（桌面 UI 直接序列化为 JSON）。
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub struct HostState {
    pub running: bool,
    /// 可达性排序后的访问 URL 列表（等价于 `addresses` 的 `url` 投影，保留向后兼容）。
    pub urls: Vec<String>,
    /// 带适配器名、掩码、虚拟网卡标记与可达性分级的地址列表，供 UI 分组展示。
    pub addresses: Vec<LocalAddress>,
    pub access_code: String,
    /// 下载专用端口（与浏览端口分离，浏览器连接池互不挤占）。
    pub download_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

struct HostHandle {
    token: CancellationToken,
    task: JoinHandle<()>,
}

struct HostInner {
    handle: Option<HostHandle>,
    state: HostState,
    /// 运行中服务的认证句柄；用于热刷新配对码。
    auth: Option<Arc<AuthManager>>,
}

/// 绑定监听端口：目标端口被占用时自动顺延（最多尝试 50 个），端口 0 由系统分配。
/// CLI 与桌面宿主共用；调用方需自行决定是否回写设置。
pub async fn bind_with_fallback(host: &str, port: u16) -> Result<TcpListener, String> {
    if port == 0 {
        return TcpListener::bind((host, 0))
            .await
            .map_err(|err| format!("无法监听端口: {err}"));
    }
    let max_try = port.saturating_add(49);
    let mut last_error = String::new();
    for candidate in port..=max_try {
        match TcpListener::bind((host, candidate)).await {
            Ok(listener) => return Ok(listener),
            Err(err) => last_error = format!("{candidate}: {err}"),
        }
    }
    Err(format!(
        "无法监听端口（{port}-{max_try} 均被占用）：{last_error}"
    ))
}

/// 桌面宿主管理器。
pub struct HostManager {
    inner: Mutex<HostInner>,
    catalog: Arc<Catalog>,
    settings: Arc<SettingsStore>,
    version: String,
    progress: Arc<TransferRegistry>,
    /// 主机侧传输历史（挂在数据目录，按设置保留天数清理）。
    history: Arc<TransferHistory>,
    /// 串行化 start/stop/restart，防止并发调用双起服务器（TOCTOU 竞态）。
    lifecycle: tokio::sync::Mutex<()>,
}

impl HostManager {
    pub fn new(
        catalog: Arc<Catalog>,
        settings: Arc<SettingsStore>,
        version: &str,
        history_path: PathBuf,
    ) -> Self {
        let retention = settings.get().history_retention_days.max(0) as u32;
        let history = crate::history::open_at(&history_path, retention);
        let progress = TransferRegistry::new();
        progress.attach_history(Arc::clone(&history));
        HostManager {
            inner: Mutex::new(HostInner {
                handle: None,
                state: HostState::default(),
                auth: None,
            }),
            catalog,
            settings,
            version: version.to_string(),
            progress,
            history,
            lifecycle: tokio::sync::Mutex::new(()),
        }
    }

    /// 传输进度跟踪器（桌面端任务栏进度读取；与服务器共享同一实例）。
    pub fn progress(&self) -> Arc<TransferRegistry> {
        Arc::clone(&self.progress)
    }

    /// 主机侧传输历史。
    pub fn history(&self) -> Arc<TransferHistory> {
        Arc::clone(&self.history)
    }

    /// 当前历史条目（新到旧）。
    pub fn transfer_history(&self) -> Vec<crate::history::HistoryEntry> {
        self.history.list()
    }

    /// 清空历史，返回删除条数。
    pub fn clear_transfer_history(&self) -> Result<u32, String> {
        self.history.clear()
    }

    /// 更新历史保留天数并同步存储（0 关闭并清空）。
    pub fn set_history_retention_days(&self, days: u32) -> Result<(), String> {
        self.history.set_retention_days(days)
    }

    /// 读取文本投递正文；只允许读取仍在目录表中的小文本条目。
    pub fn note_content(&self, id: &str) -> Result<String, String> {
        let item = self
            .catalog
            .get(id)
            .ok_or_else(|| "文件不存在".to_string())?;
        if !item.is_note {
            return Err("该文件不是文本投递".to_string());
        }
        let metadata = std::fs::symlink_metadata(&item.local_path)
            .map_err(|_| "文本文件不存在".to_string())?;
        if !metadata.file_type().is_file() || metadata.len() > crate::files::MAX_NOTE_BYTES as u64 {
            return Err("文本内容超过大小限制".to_string());
        }
        let bytes = std::fs::read(&item.local_path).map_err(|_| "读取文本失败".to_string())?;
        if bytes.len() > crate::files::MAX_NOTE_BYTES {
            return Err("文本内容超过大小限制".to_string());
        }
        String::from_utf8(bytes).map_err(|_| "文本文件不是有效 UTF-8".to_string())
    }

    /// 从桌面主程序直接投递一段文本到接收目录。
    pub async fn create_note(
        &self,
        title: &str,
        content: &str,
    ) -> Result<crate::catalog::Item, String> {
        let receive_dir = PathBuf::from(self.settings.get().receive_dir);
        let file_mu = crate::files::file_operation_mutex();
        crate::files::save_note(&self.catalog, &receive_dir, title, content, &file_mu)
            .await
            .map_err(|error| match error {
                crate::files::SaveUploadError::TooLarge => "文本内容超过 64KB 限制".to_string(),
                crate::files::SaveUploadError::InvalidName => {
                    "文本内容不能为空，或标题无效".to_string()
                }
                other => other.to_string(),
            })
    }

    /// 当前活跃传输任务（桌面端「传输中」列表）。
    pub fn active_transfers(&self) -> Vec<ActiveTransfer> {
        self.progress.list()
    }

    /// 主动停止传输：标记取消，下载流在下一次读时结束并移出列表。
    pub fn cancel_transfer(&self, id: &str) -> bool {
        self.progress.cancel(id)
    }

    /// 暂停传输（挂起下载流）。
    pub fn pause_transfer(&self, id: &str) -> bool {
        self.progress.pause(id)
    }

    /// 继续传输。
    pub fn resume_transfer(&self, id: &str) -> bool {
        self.progress.resume(id)
    }

    /// 启动服务器（已在运行时则直接返回）。
    pub async fn start(&self) -> Result<(), String> {
        let _lifecycle = self.lifecycle.lock().await;
        {
            let inner = self.inner.lock().expect("host lock poisoned");
            if inner.state.running {
                return Ok(());
            }
        }

        let settings = self.settings.get();
        // 「展示接收目录既有文件」：启动时把扫描根挂到 catalog，列表/下载共用。
        if settings.share_receive_dir {
            self.catalog
                .set_inbox_dir(Some(settings.receive_dir.clone().into()));
        } else {
            self.catalog.set_inbox_dir(None);
        }
        let app = Server::new(Config {
            device_name: settings.device_name.clone(),
            storage_dir: settings.receive_dir.clone().into(),
            max_upload_bytes: settings.max_upload_bytes,
            version: self.version.clone(),
            catalog: Some(self.catalog.clone()),
            progress: Some(Arc::clone(&self.progress)),
            history: Some(Arc::clone(&self.history)),
            require_pairing: settings.require_pairing,
            download_port: None,
        })
        .inspect_err(|err| {
            let mut inner = self.inner.lock().expect("host lock poisoned");
            inner.state.error = Some(err.to_string());
        })?;

        let listener = bind_with_fallback(&settings.host, settings.port)
            .await
            .inspect_err(|err| {
                let mut inner = self.inner.lock().expect("host lock poisoned");
                inner.state.error = Some(err.to_string());
            })?;
        let actual_port = listener
            .local_addr()
            .map(|addr| addr.port())
            .unwrap_or(settings.port);

        // 端口被占用而顺延时，回写设置，保证界面显示与实际一致
        if settings.port != 0 && actual_port != settings.port {
            if let Err(err) = self.settings.set_port(actual_port) {
                warn!("回写端口设置失败: {err}");
            }
        }

        // 方案 C：单端口同源下载；并发 Range 由 DownloadSlots 限制
        let router = app.router();
        let token = CancellationToken::new();
        let shutdown_token = token.clone();
        crate::watch::spawn_catalog_watcher(app.catalog_handle(), app.hub_handle(), token.clone());
        let task = tokio::spawn(async move {
            let serve = axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(shutdown_token.cancelled_owned());
            if let Err(err) = serve.await {
                warn!("局域网服务异常退出: {err}");
            }
        });

        info!(port = actual_port, "局域网服务已启动");
        let mut inner = self.inner.lock().expect("host lock poisoned");
        inner.handle = Some(HostHandle { token, task });
        inner.auth = Some(app.auth_handle());
        let addresses = local_addresses(&settings.host, actual_port);
        inner.state = HostState {
            running: true,
            urls: addresses.iter().map(|a| a.url.clone()).collect(),
            addresses,
            access_code: app.access_code(),
            download_port: None,
            error: None,
        };
        Ok(())
    }

    /// 手动刷新配对码（服务未运行时返回错误）。已配对设备会话仍有效。
    pub fn refresh_access_code(&self) -> Result<String, String> {
        let mut inner = self.inner.lock().expect("host lock poisoned");
        if !inner.state.running {
            return Err("服务未运行，无法刷新配对码".to_string());
        }
        let Some(auth) = inner.auth.as_ref() else {
            return Err("服务未运行，无法刷新配对码".to_string());
        };
        let code = auth.rotate_code();
        inner.state.access_code = code.clone();
        Ok(code)
    }

    /// 当前已连接设备（服务未运行时返回空列表）。
    pub fn connected_devices(&self) -> Vec<ConnectedDevice> {
        let inner = self.inner.lock().expect("host lock poisoned");
        inner
            .auth
            .as_ref()
            .map(|auth| auth.devices())
            .unwrap_or_default()
    }

    /// 停止服务器并等待退出。
    pub async fn stop(&self) {
        let _lifecycle = self.lifecycle.lock().await;
        let handle = {
            let mut inner = self.inner.lock().expect("host lock poisoned");
            if !inner.state.running {
                return;
            }
            inner.state.running = false;
            inner.state.urls.clear();
            inner.state.addresses.clear();
            inner.state.access_code.clear();
            inner.state.download_port = None;
            inner.auth = None;
            inner.handle.take()
        };
        if let Some(handle) = handle {
            handle.token.cancel();
            // 等待优雅退出；超时后强制中止，避免泄漏的服务器继续占用端口
            let task = handle.task;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !task.is_finished() && std::time::Instant::now() < deadline {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            if !task.is_finished() {
                warn!("停止服务器超时，强制中止");
                task.abort();
                let _ = task.await;
            }
        }
    }

    /// 停止后立即重启。
    pub async fn restart(&self) -> Result<(), String> {
        self.stop().await;
        self.start().await
    }

    /// 当前状态。
    pub fn state(&self) -> HostState {
        self.inner.lock().expect("host lock poisoned").state.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[tokio::test]
    async fn starts_and_stops_http_service() {
        use std::path::PathBuf;
        let temp = std::env::temp_dir().join(format!("packetboat-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();

        let catalog = Arc::new(Catalog::open(PathBuf::new()).unwrap());
        let settings = Arc::new(
            SettingsStore::open(
                PathBuf::new(),
                Settings {
                    device_name: "test".into(),
                    host: "127.0.0.1".into(),
                    port: 0,
                    receive_dir: temp.to_string_lossy().into_owned(),
                    max_upload_bytes: 1024,
                    require_pairing: true,
                    share_receive_dir: false,
                    history_retention_days: 7,
                    low_memory_tray_minutes: 10,
                },
            )
            .unwrap(),
        );
        let manager = HostManager::new(catalog, settings, "test", temp.join("history.json"));
        manager.start().await.expect("start");
        let state = manager.state();
        assert!(state.running);
        assert_eq!(state.urls.len(), 1);
        assert_eq!(state.addresses.len(), 1);
        assert!(!state.access_code.is_empty());
        assert!(state.urls[0].contains("127.0.0.1"));
        // urls 必须是 addresses 的 url 投影，且顺序一致
        assert_eq!(
            state.urls,
            state
                .addresses
                .iter()
                .map(|a| a.url.clone())
                .collect::<Vec<_>>()
        );

        let response = reqwest_get(&state.urls[0]).await;
        assert_eq!(response, 200);

        manager.stop().await;
        assert!(!manager.state().running);
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[tokio::test]
    async fn port_conflict_falls_back() {
        use crate::settings::Settings;
        use std::path::PathBuf;
        let temp = std::env::temp_dir().join(format!("packetboat-host-fb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();

        // 先占住一个端口，让 start 顺延到下一个
        let occupied = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let occupied_port = occupied.local_addr().unwrap().port();

        let catalog = Arc::new(Catalog::open(PathBuf::new()).unwrap());
        let settings = Arc::new(
            SettingsStore::open(
                PathBuf::new(),
                Settings {
                    device_name: "test".into(),
                    host: "127.0.0.1".into(),
                    port: occupied_port,
                    receive_dir: temp.to_string_lossy().into_owned(),
                    max_upload_bytes: 1024,
                    require_pairing: true,
                    share_receive_dir: false,
                    history_retention_days: 7,
                    low_memory_tray_minutes: 10,
                },
            )
            .unwrap(),
        );
        let manager =
            HostManager::new(catalog, settings.clone(), "test", temp.join("history.json"));
        manager.start().await.expect("start should fall back");
        let state = manager.state();
        assert!(state.running);
        // 实际端口 ≠ 被占端口；URL 指向顺延后的端口
        let url = &state.urls[0];
        let actual_port: u16 = url.rsplit(':').next().unwrap().parse().unwrap();
        assert_ne!(actual_port, occupied_port);
        assert_eq!(settings.get().port, actual_port, "顺延后应回写 settings");

        manager.stop().await;
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[tokio::test]
    async fn concurrent_start_only_starts_once() {
        use crate::settings::Settings;
        use std::path::PathBuf;
        let temp = std::env::temp_dir().join(format!("packetboat-host-cc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();

        let catalog = Arc::new(Catalog::open(PathBuf::new()).unwrap());
        let settings = Arc::new(
            SettingsStore::open(
                PathBuf::new(),
                Settings {
                    device_name: "test".into(),
                    host: "127.0.0.1".into(),
                    port: 0,
                    receive_dir: temp.to_string_lossy().into_owned(),
                    max_upload_bytes: 1024,
                    require_pairing: true,
                    share_receive_dir: false,
                    history_retention_days: 7,
                    low_memory_tray_minutes: 10,
                },
            )
            .unwrap(),
        );
        let manager = Arc::new(HostManager::new(
            catalog,
            settings,
            "test",
            temp.join("history.json"),
        ));

        // 并发调用 start：只应成功启动一个服务器
        let mut handles = Vec::new();
        for _ in 0..5 {
            let manager = Arc::clone(&manager);
            handles.push(tokio::spawn(async move { manager.start().await }));
        }
        let results = futures_util::future::join_all(handles).await;
        assert!(results.into_iter().all(|r| r.unwrap().is_ok()));
        let state = manager.state();
        assert!(state.running);
        assert_eq!(state.urls.len(), 1);

        manager.stop().await;
        assert!(!manager.state().running);
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[tokio::test]
    async fn desktop_creates_and_reads_note_content() {
        use std::path::PathBuf;
        let temp =
            std::env::temp_dir().join(format!("packetboat-host-note-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        let catalog = Arc::new(Catalog::open(PathBuf::new()).unwrap());
        let settings = Arc::new(
            SettingsStore::open(
                PathBuf::new(),
                Settings {
                    device_name: "test".into(),
                    host: "127.0.0.1".into(),
                    port: 0,
                    receive_dir: temp.to_string_lossy().into_owned(),
                    max_upload_bytes: 1024,
                    require_pairing: true,
                    share_receive_dir: false,
                    history_retention_days: 7,
                    low_memory_tray_minutes: 10,
                },
            )
            .unwrap(),
        );
        let manager = HostManager::new(catalog, settings, "test", temp.join("history.json"));
        let note = manager
            .create_note("桌面投递", "可复制的正文")
            .await
            .unwrap();
        assert!(note.is_note);
        assert!(temp.join(&note.name).exists());
        assert_eq!(manager.note_content(&note.id).unwrap(), "可复制的正文");
        assert!(manager.note_content("missing").is_err());
        let _ = std::fs::remove_dir_all(&temp);
    }

    async fn reqwest_get(url: &str) -> u16 {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let host_port = url.trim_start_matches("http://");
        let mut stream = tokio::net::TcpStream::connect(host_port)
            .await
            .expect("connect");
        let _ = stream
            .write_all(
                format!("GET /api/info HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await;
        let mut buffer = [0u8; 4096];
        let n = stream.read(&mut buffer).await.expect("read");
        let response = String::from_utf8_lossy(&buffer[..n]);
        let status_line = response.lines().next().unwrap_or("");
        status_line
            .split_whitespace()
            .nth(1)
            .unwrap_or("0")
            .parse()
            .unwrap_or(0)
    }
}
