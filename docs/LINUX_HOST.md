# Linux headless host

Linux 主机版使用 `packetboat-host`，不依赖 Tauri 或图形桌面。主机启动后，同局域网设备直接通过浏览器访问；上传、下载、配对、历史和文件监听全部复用 `packetboat-core`。

## Build

```bash
cargo build -p packetboat-cli --release
install -m 755 target/release/packetboat-host ~/.local/bin/packetboat-host
```

## Run

```bash
packetboat-host
```

常用参数：

```bash
packetboat-host \
  --host 0.0.0.0 \
  --port 8080 \
  --receive-dir ~/Downloads/PacketBoat \
  --share-receive-dir
```

原位共享额外文件或文件夹：

```bash
packetboat-host --share ~/Documents/report.pdf --share ~/Pictures
```

关闭配对码：

```bash
packetboat-host --no-pairing
```

查看全部选项：

```bash
packetboat-host --help
```

## Platform paths

| 内容 | Linux 默认路径 |
|---|---|
| 数据 | `$XDG_DATA_HOME/packetboat`，否则 `~/.local/share/packetboat` |
| 设置 | `$XDG_DATA_HOME/packetboat/settings.json` |
| 目录表 | `$XDG_DATA_HOME/packetboat/catalog.json` |
| 传输历史 | `$XDG_DATA_HOME/packetboat/history.json` |
| 接收目录 | 系统 Downloads 目录下的 `PacketBoat`（遵循 XDG user dirs） |

可用 `--data-dir` 和 `--receive-dir` 覆盖；也支持 `PACKETBOAT_DATA_DIR` / `PACKETBOAT_RECEIVE_DIR` 环境变量。

## systemd user service

```bash
mkdir -p ~/.config/systemd/user
cp packaging/systemd/user/packetboat-host.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now packetboat-host.service
```

查看状态和日志：

```bash
systemctl --user status packetboat-host.service
journalctl --user -u packetboat-host.service -f
```

## Firewall

默认使用 TCP 8080。若发行版启用了防火墙，需要允许局域网访问：

```bash
sudo ufw allow 8080/tcp
```

使用 firewalld 时请将端口加入当前区域。配对码只是轻量准入，不应把服务直接暴露到公网。

## Desktop GUI

发布页同时提供 `.deb` 与 AppImage。AppImage 支持应用内自动更新；`.deb` 使用系统包管理器升级。

```bash
sudo apt install ./PacketBoat_*_amd64.deb
```

或：

```bash
chmod +x PacketBoat_*_amd64.AppImage
./PacketBoat_*_amd64.AppImage
```

若系统没有 FUSE，可安装 `libfuse2t64`，或使用 `--appimage-extract-and-run` 启动。AppImage 启动时会自动设置 `WEBKIT_DISABLE_COMPOSITING_MODE=1`，避免部分 Wayland/VM 合成器下出现空白 WebView；deb 使用系统 WebKit，不强制关闭合成。

### Ubuntu validation

已在 Ubuntu 26.04 / GNOME Wayland 实机验证：

- Tauri 窗口渲染、自定义标题栏、最小化、最大化、还原和置顶
- 托盘注册、关闭到托盘、托盘恢复、单实例聚焦
- 低内存托盘：隐藏后 `WebKitWebProcess` 退出，恢复时重建且不累积进程
- 配对、上传、下载、Range 下载、文本投递、历史与接收目录扫描
- GTK 文件选择器、剪贴板读写、文件夹定位与外部打开链路
- 退出时清理 WebProcess，不遗留孤儿进程
- `deb`、AppImage 与 AppImage 更新清单构建

当前 X11 会话可完成窗口生命周期测试，但 VMware/Xwayland 下 WebKit 可能出现空白绘制；这是测试环境的合成器限制，不是 Wayland 桌面的验证结果。正式支持以 GNOME Wayland 为准，同时保留 X11 编译/运行路径。

## Scope

Linux 已覆盖 headless CLI 与 Tauri 桌面 GUI。macOS 只提供 Tauri 平台配置、APFS 路径语义和 CI 编译检查，当前没有 macOS 运行时测试环境。
