//! Headless PacketBoat host for Linux and other desktop platforms.

use anyhow::{bail, Context, Result};
use clap::Parser;
use packetboat_core::appdata;
use packetboat_core::catalog::Catalog;
use packetboat_core::host::HostManager;
use packetboat_core::settings::{Settings, Store};
use std::path::PathBuf;
use std::sync::Arc;

const GIB: i64 = 1024 * 1024 * 1024;

#[derive(Debug, Parser)]
#[command(
    name = "packetboat-host",
    about = "PacketBoat 无界面局域网投递主机",
    version
)]
struct Cli {
    /// 数据目录；默认按平台使用 XDG/Application Support/LocalAppData。
    #[arg(long, env = "PACKETBOAT_DATA_DIR", value_name = "DIR")]
    data_dir: Option<PathBuf>,

    /// 接收目录；默认 ~/Downloads/PacketBoat。
    #[arg(long, env = "PACKETBOAT_RECEIVE_DIR", value_name = "DIR")]
    receive_dir: Option<PathBuf>,

    /// 监听地址。
    #[arg(long, value_name = "ADDR")]
    host: Option<String>,

    /// 监听端口；0 表示自动分配。
    #[arg(long, value_name = "PORT")]
    port: Option<u16>,

    /// 设备显示名称。
    #[arg(long, value_name = "NAME")]
    name: Option<String>,

    /// 单文件大小上限，单位 GiB。
    #[arg(long, value_name = "GIB")]
    max_size_gb: Option<i64>,

    /// 启用六位配对码认证。
    #[arg(long, conflicts_with = "no_pairing")]
    require_pairing: bool,

    /// 关闭六位配对码认证（仅建议在完全可信的局域网使用）。
    #[arg(long, conflicts_with = "require_pairing")]
    no_pairing: bool,

    /// 把接收目录顶层的既有文件加入共享清单。
    #[arg(long, conflicts_with = "no_share_receive_dir")]
    share_receive_dir: bool,

    /// 停止扫描接收目录顶层文件。
    #[arg(long, conflicts_with = "share_receive_dir")]
    no_share_receive_dir: bool,

    /// 原位共享文件或文件夹，可重复传入。
    #[arg(long = "share", value_name = "PATH")]
    share: Vec<PathBuf>,

    /// 传输历史保留天数；0 表示关闭历史。
    #[arg(long, value_name = "DAYS")]
    history_days: Option<u32>,
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("packetboat-host 启动失败: {error:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let mut paths = appdata::default_paths()
        .map_err(anyhow::Error::msg)
        .context("解析默认数据目录")?;
    if let Some(data_dir) = cli.data_dir {
        let absolute = std::path::absolute(&data_dir)
            .with_context(|| format!("解析数据目录 {}", data_dir.display()))?;
        paths = paths.with_data_dir(absolute);
    }
    if let Some(receive_dir) = cli.receive_dir {
        paths.receive_dir = std::path::absolute(&receive_dir)
            .with_context(|| format!("解析接收目录 {}", receive_dir.display()))?;
    }
    appdata::ensure(&paths)
        .map_err(anyhow::Error::msg)
        .context("初始化应用目录")?;

    let defaults = Settings::defaults(appdata::default_device_name(), paths.receive_dir.clone());
    let settings =
        Arc::new(Store::open(paths.settings.clone(), defaults).map_err(anyhow::Error::msg)?);

    if let Some(host) = cli.host {
        settings.set_host(&host).map_err(anyhow::Error::msg)?;
    }
    if let Some(port) = cli.port {
        settings.set_port(port).map_err(anyhow::Error::msg)?;
    }
    if let Some(name) = cli.name {
        settings
            .set_device_name(&name)
            .map_err(anyhow::Error::msg)?;
    }
    if let Some(max_size_gb) = cli.max_size_gb {
        if max_size_gb <= 0 {
            bail!("--max-size-gb 必须大于 0");
        }
        let max_bytes = max_size_gb
            .checked_mul(GIB)
            .ok_or_else(|| anyhow::anyhow!("--max-size-gb 数值过大"))?;
        settings
            .set_max_upload_bytes(max_bytes)
            .map_err(anyhow::Error::msg)?;
    }
    if cli.require_pairing {
        settings
            .set_require_pairing(true)
            .map_err(anyhow::Error::msg)?;
    }
    if cli.no_pairing {
        settings
            .set_require_pairing(false)
            .map_err(anyhow::Error::msg)?;
    }
    if cli.share_receive_dir {
        settings
            .set_share_receive_dir(true)
            .map_err(anyhow::Error::msg)?;
    }
    if cli.no_share_receive_dir {
        settings
            .set_share_receive_dir(false)
            .map_err(anyhow::Error::msg)?;
    }
    if let Some(days) = cli.history_days {
        settings
            .set_history_retention_days(i64::from(days))
            .map_err(anyhow::Error::msg)?;
    }

    let catalog = Arc::new(Catalog::open(paths.catalog.clone()).map_err(anyhow::Error::msg)?);
    if !cli.share.is_empty() {
        let paths_to_share: Vec<String> = cli
            .share
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        let added = catalog
            .add_linked(&paths_to_share)
            .map_err(anyhow::Error::msg)?;
        if added.is_empty() {
            println!("共享路径均已存在，未新增条目。");
        } else {
            println!("已新增 {} 个共享条目。", added.len());
        }
    }

    let host = Arc::new(HostManager::new(
        Arc::clone(&catalog),
        Arc::clone(&settings),
        env!("CARGO_PKG_VERSION"),
        paths.history.clone(),
    ));
    host.start().await.map_err(anyhow::Error::msg)?;
    let state = host.state();
    let settings_now = settings.get();

    println!();
    println!("PacketBoat 主机 {}", env!("CARGO_PKG_VERSION"));
    println!("────────────────────────────────");
    for url in &state.urls {
        println!("访问地址  {url}");
    }
    println!("监听地址  {}", settings_now.host);
    if settings_now.require_pairing {
        println!("配对码    {}", state.access_code);
    } else {
        println!("配对码    已关闭（免配对）");
    }
    println!("接收目录  {}", settings_now.receive_dir);
    println!("数据目录  {}", paths.data_dir.display());
    println!("共享条目  {}", catalog.list().len());
    println!("按 Ctrl+C 停止服务");
    println!();

    wait_for_shutdown().await;
    println!("正在停止 PacketBoat 主机…");
    host.stop().await;
    Ok(())
}

async fn wait_for_shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn clap_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_repeated_share_paths_and_network_overrides() {
        let cli = Cli::try_parse_from([
            "packetboat-host",
            "--host",
            "0.0.0.0",
            "--port",
            "9000",
            "--share",
            "/tmp/a",
            "--share",
            "/tmp/b",
            "--no-pairing",
        ])
        .unwrap();
        assert_eq!(cli.host.as_deref(), Some("0.0.0.0"));
        assert_eq!(cli.port, Some(9000));
        assert_eq!(cli.share.len(), 2);
        assert!(cli.no_pairing);
    }

    #[test]
    fn rejects_conflicting_pairing_flags() {
        assert!(
            Cli::try_parse_from(["packetboat-host", "--require-pairing", "--no-pairing",]).is_err()
        );
    }
}
