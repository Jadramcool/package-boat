//! 跨平台应用数据路径：数据目录、接收目录与设备名。

use std::path::PathBuf;

/// 应用数据目录名：Linux 使用小写 XDG 风格，Windows/macOS 保持产品名。
#[cfg(target_os = "linux")]
pub const DIRECTORY_NAME: &str = "packetboat";
#[cfg(not(target_os = "linux"))]
pub const DIRECTORY_NAME: &str = "PacketBoat";

#[derive(Debug, Clone)]
pub struct Paths {
    pub data_dir: PathBuf,
    pub catalog: PathBuf,
    pub settings: PathBuf,
    pub history: PathBuf,
    pub receive_dir: PathBuf,
}

impl Paths {
    /// 用自定义数据目录替换 catalog/settings/history，接收目录保持不变。
    pub fn with_data_dir(mut self, data_dir: PathBuf) -> Self {
        self.data_dir = data_dir.clone();
        self.catalog = data_dir.join("catalog.json");
        self.settings = data_dir.join("settings.json");
        self.history = data_dir.join("history.json");
        self
    }
}

/// 解析平台默认路径。
///
/// - Windows: `%LOCALAPPDATA%\PacketBoat`
/// - macOS: `~/Library/Application Support/PacketBoat`
/// - Linux: `$XDG_DATA_HOME/packetboat` 或 `~/.local/share/packetboat`
///
/// 接收目录统一放在系统 Downloads 目录下的 `PacketBoat`。
pub fn default_paths() -> Result<Paths, String> {
    let data_dir = local_data_root()?.join(DIRECTORY_NAME);
    let receive_dir = downloads_dir()?.join("PacketBoat");
    Ok(Paths {
        catalog: data_dir.join("catalog.json"),
        settings: data_dir.join("settings.json"),
        history: data_dir.join("history.json"),
        data_dir,
        receive_dir,
    })
}

/// 创建应用数据目录（Unix 权限 0700）与接收目录（0755）。
pub fn ensure(paths: &Paths) -> Result<(), String> {
    std::fs::create_dir_all(&paths.data_dir).map_err(|err| format!("创建应用数据目录: {err}"))?;
    std::fs::create_dir_all(&paths.receive_dir).map_err(|err| format!("创建接收目录: {err}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&paths.data_dir, std::fs::Permissions::from_mode(0o700));
        let _ =
            std::fs::set_permissions(&paths.receive_dir, std::fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

/// 跨平台默认设备名。
pub fn default_device_name() -> String {
    hostname::get()
        .ok()
        .and_then(|name| name.into_string().ok())
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "PacketBoat 文件站".to_string())
}

fn downloads_dir() -> Result<PathBuf, String> {
    dirs::download_dir()
        .or_else(|| home_dir().ok().map(|home| home.join("Downloads")))
        .ok_or_else(|| "无法确定下载目录".to_string())
}

#[cfg(windows)]
fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "无法确定用户主目录".to_string())
}

#[cfg(not(windows))]
fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "无法确定用户主目录".to_string())
}

#[cfg(windows)]
fn local_data_root() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "无法确定 LocalAppData 目录".to_string())
}

#[cfg(target_os = "macos")]
fn local_data_root() -> Result<PathBuf, String> {
    Ok(home_dir()?.join("Library").join("Application Support"))
}

#[cfg(target_os = "linux")]
fn local_data_root() -> Result<PathBuf, String> {
    if let Some(value) = std::env::var_os("XDG_DATA_HOME") {
        if !value.is_empty() {
            return Ok(PathBuf::from(value));
        }
    }
    Ok(home_dir()?.join(".local").join("share"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_paths_shape() {
        let paths = default_paths().expect("paths resolve");
        assert!(paths.data_dir.ends_with(DIRECTORY_NAME));
        assert!(paths.catalog.ends_with("catalog.json"));
        assert!(paths.settings.ends_with("settings.json"));
        assert!(paths.history.ends_with("history.json"));
        assert!(paths.receive_dir.ends_with("PacketBoat"));
    }

    #[test]
    fn custom_data_dir_replaces_metadata_paths() {
        let data_dir = PathBuf::from("/tmp/packetboat-audit");
        let paths = default_paths().unwrap().with_data_dir(data_dir.clone());
        assert_eq!(paths.catalog, data_dir.join("catalog.json"));
        assert_eq!(paths.settings, data_dir.join("settings.json"));
        assert_eq!(paths.history, data_dir.join("history.json"));
    }

    #[test]
    fn default_device_name_is_non_empty() {
        assert!(!default_device_name().trim().is_empty());
    }
}
