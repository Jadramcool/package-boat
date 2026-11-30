// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // AppImage 会打包 GTK/WebKit 运行库；部分 Wayland/VM 合成器下需要关闭
    // WebKit 合成模式才能稳定绘制窗口。deb 使用系统 WebKit，不强制该兼容开关。
    #[cfg(target_os = "linux")]
    if std::env::var_os("APPIMAGE").is_some() {
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }

    packetboat_desktop_lib::run();
}
