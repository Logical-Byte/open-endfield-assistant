//! Tauri 命令层：薄胶水，把前端 `invoke` 转发给 [`crate::controller::Controller`]。

use std::{fs, io::Cursor};

use base64::{Engine, engine::general_purpose::STANDARD};
use image::ImageFormat;
use serde::{Deserialize, Serialize};
use tracing::{debug, error, info, trace, warn};
use ts_rs::TS;

use crate::{
    app_paths::AppPaths,
    automation::{
        self,
        game::{self, CaptureError, ScreenshotSize},
    },
    controller::Controller,
    data::archive,
    platform, settings,
};

/// 截图操作的失败原因，由 `kind` 区分：
/// - `gameEnvironment`：游戏环境不满足截图条件，`reason` 携带具体环境事实。
/// - `captureFailed`：无法取得游戏窗口截图。
/// - `encodingFailed`：无法将截图编码为请求的图片格式。
#[derive(Debug, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, export_to = "errors/")]
pub enum ScreenshotError {
    GameEnvironment {
        /// 游戏窗口或显示设置的具体失败事实。
        reason: automation::GameEnvironmentError,
    },
    CaptureFailed,
    EncodingFailed,
}

/// 截图编码格式（与前端 `ScreenshotFormat` 对应，值为小写字符串）。
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "monitor/")]
pub enum ScreenshotFormat {
    Png,
    Jpeg,
    Webp,
}

impl ScreenshotFormat {
    /// 转换为 `image` crate 的编码格式。
    fn to_image_format(self) -> ImageFormat {
        match self {
            Self::Png => ImageFormat::Png,
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Webp => ImageFormat::WebP,
        }
    }
}

/// 启动指定种类的自动化任务（在后台线程执行，立即返回当前状态）。
#[tauri::command]
pub fn start_automation(
    state: tauri::State<Controller>,
    request: automation::StartRequest,
) -> Result<automation::Status, automation::Error> {
    state.start_automation(request)?;
    Ok(state.automation_status())
}

/// 请求停止当前自动化任务。
#[tauri::command]
pub fn stop_automation(state: tauri::State<Controller>) -> automation::Status {
    state.stop_automation();
    state.automation_status()
}

#[tauri::command]
pub fn get_game_connection(state: tauri::State<Controller>) -> game::ConnectionStatus {
    state.game.status()
}

/// 查询当前自动化状态。
#[tauri::command]
pub fn get_automation_status(state: tauri::State<Controller>) -> automation::Status {
    state.automation_status()
}

/// 返回前端展示、纠错与导出需要的精简档案目录。
#[tauri::command]
pub fn get_archive_catalog<'a>(state: tauri::State<'a, Controller>) -> &'a archive::Catalog {
    state.inner().archive_catalog()
}

/// 退出程序。
#[tauri::command]
pub fn quit(state: tauri::State<Controller>, app_handle: tauri::AppHandle) {
    state.quit(&app_handle);
}

/// 当前进程是否以管理员权限运行。
#[tauri::command]
pub fn is_elevated() -> bool {
    platform::admin::is_elevated()
}

/// 以管理员权限重启应用（成功后退出当前进程）。
#[tauri::command]
pub fn restart_as_admin(app_handle: tauri::AppHandle) -> Result<(), String> {
    platform::admin::restart_as_admin().map_err(|e| e.to_string())?;
    app_handle.exit(0);
    Ok(())
}

/// 读取 WebView2 当前缩放因子（`ZoomFactor`），用于前端初始化缩放滑块。
///
/// 缩放值的唯一持久化由 `WebView2` 自身负责（写入用户数据目录），
/// 前端只把它当作内存镜像，不再额外持久化。
#[tauri::command]
pub fn get_webview_zoom(window: tauri::WebviewWindow) -> Result<f64, String> {
    platform::webview::get_zoom(window).map_err(|e| e.to_string())
}

/// 在系统文件管理器中打开日志目录（不存在时先创建）。
///
/// 由于根目录由应用形态决定（OEA dev=项目根 / OEA release=`exe` 目录），静态 `scope` 无法精确
/// 表达，故不用前端 `openPath` + `scope` 方案，而用后端 Rust API `open_path`
/// （直接调不经 `scope` 检查），`capabilities` 无需放通任何路径。
#[tauri::command]
pub fn open_log_dir() -> Result<(), String> {
    let logs_dir = AppPaths::new()?.logs_dir();
    fs::create_dir_all(&logs_dir).map_err(|e| format!("无法创建日志目录: {e}"))?;
    tauri_plugin_opener::open_path(&logs_dir, None::<&str>)
        .map_err(|e| format!("无法打开日志目录: {e}"))
}

/// 加载 OEA 用户设置。
#[tauri::command]
pub fn load_oea_settings(
    state: tauri::State<Controller>,
    app: tauri::AppHandle,
) -> Result<settings::OeaSettings, settings::SettingsError> {
    let snapshot = state
        .settings_access()
        .initialize()
        .inspect_err(|error| {
            error!(error = %error, "读取设置失败");
        })?
        .snapshot();
    super::tray::refresh_locale(&app);
    Ok(snapshot)
}

/// 保存 OEA 用户设置。
#[tauri::command]
pub fn save_oea_settings(
    app: tauri::AppHandle,
    state: tauri::State<Controller>,
    oea_settings: settings::OeaSettings,
) -> Result<(), settings::SettingsError> {
    let store = state.settings_access().get()?;
    store.save(oea_settings).inspect_err(|error| {
        error!(error = %error, "保存设置文件失败");
    })?;
    super::tray::refresh_locale(&app);
    info!("已成功保存设置到 {}", store.path().display());
    Ok(())
}

/// 用 DPAPI（当前用户作用域）加密 CDK，返回 Base64 密文。
#[tauri::command]
pub fn cdk_encrypt(cdk: String) -> Result<String, String> {
    let encrypted = platform::data_protection::encrypt(cdk.trim().as_bytes()).map_err(|e| {
        error!("加密 CDK 失败: {e}");
        e.to_string()
    })?;
    Ok(STANDARD.encode(encrypted))
}

/// 用 DPAPI（当前用户作用域）解密 CDK 密文，返回明文。
#[tauri::command]
pub fn cdk_decrypt(encrypted: String) -> Result<String, String> {
    let blob = STANDARD.decode(encrypted.trim()).map_err(|e| {
        error!("CDK 密文 Base64 解码失败: {e}");
        e.to_string()
    })?;
    let plain = platform::data_protection::decrypt(&blob).map_err(|e| {
        error!("解密 CDK 失败: {e}");
        e.to_string()
    })?;
    String::from_utf8(plain).map_err(|e| format!("CDK 明文不是合法 UTF-8: {e}"))
}

#[tauri::command]
pub fn select_game_source(state: tauri::State<Controller>, id: u32) -> game::ConnectionStatus {
    if state.automation_status().is_active() {
        return state.game.status();
    }
    state.game.select(id)
}

/// 同一帧的预览图片和缩放前游戏内容区域的物理像素尺寸。
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "monitor/")]
pub struct Screenshot {
    data: String,
    content_width: u32,
    content_height: u32,
}

/// 以指定宽高为上限等比缩小游戏画面，保留原始比例。
///
/// 本命令每次调用只执行一次截图；帧率控制、定时轮询等逻辑全部由前端负责。
#[tauri::command]
pub async fn screenshot(
    state: tauri::State<'_, Controller>,
    id: u32,
    width: u32,
    height: u32,
    format: ScreenshotFormat,
) -> Result<Screenshot, ScreenshotError> {
    let mut surface = state
        .game
        .monitor(id)
        .map_err(|reason| ScreenshotError::GameEnvironment { reason })?;
    let content = surface
        .screenshot_with_size(ScreenshotSize::Native)
        .map_err(|error| match error {
            CaptureError::GameEnvironment(reason) => ScreenshotError::GameEnvironment { reason },
            CaptureError::CaptureFailed => ScreenshotError::CaptureFailed,
        })?;

    encode_preview(content, width, height, format)
}

fn encode_preview(
    content: image::RgbaImage,
    width: u32,
    height: u32,
    format: ScreenshotFormat,
) -> Result<Screenshot, ScreenshotError> {
    let (content_width, content_height) = content.dimensions();
    let mut image = image::DynamicImage::ImageRgba8(content);
    if content_width > width || content_height > height {
        image = image.resize(
            width.max(1),
            height.max(1),
            image::imageops::FilterType::Triangle,
        );
    }
    // 按格式编码（JPEG 不支持 alpha 通道，先转 RGB 再编码）
    let image_format = format.to_image_format();
    let mut buf = Cursor::new(Vec::new());

    let image = match format {
        ScreenshotFormat::Jpeg => image::DynamicImage::ImageRgb8(image.to_rgb8()),
        ScreenshotFormat::Png | ScreenshotFormat::Webp => image,
    };
    image.write_to(&mut buf, image_format).map_err(|error| {
        debug!(error = ?error, width, height, format = ?format, "截图编码失败");
        ScreenshotError::EncodingFailed
    })?;

    Ok(Screenshot {
        data: STANDARD.encode(buf.into_inner()),
        content_width,
        content_height,
    })
}

/// 写一条 TRACE 级日志到后端日志系统（进入文件 / 控制台，并广播给所有前端窗口）。
///
/// 前端通过这类命令把自己的运行信息接入统一日志管道，与后端日志一起排查问题。
#[tauri::command]
pub fn log_trace(message: String) {
    trace!("{}", message);
}

/// 写一条 DEBUG 级日志到后端日志系统（进入文件 / 控制台，并广播给所有前端窗口）。
#[tauri::command]
pub fn log_debug(message: String) {
    debug!("{}", message);
}

/// 写一条 INFO 级日志到后端日志系统（进入文件 / 控制台，并广播给所有前端窗口）。
#[tauri::command]
pub fn log_info(message: String) {
    info!("{}", message);
}

/// 写一条 WARN 级日志到后端日志系统（进入文件 / 控制台，并广播给所有前端窗口）。
#[tauri::command]
pub fn log_warn(message: String) {
    warn!("{}", message);
}

/// 写一条 ERROR 级日志到后端日志系统（进入文件 / 控制台，并广播给所有前端窗口）。
#[tauri::command]
pub fn log_error(message: String) {
    error!("{}", message);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_keeps_original_dimensions_and_only_scales_down_to_fit() {
        for (width, height, expected) in [
            (1600, 1000, (1152, 720)),
            (2560, 1080, (1280, 540)),
            (640, 480, (640, 480)),
        ] {
            let frame = encode_preview(
                image::RgbaImage::new(width, height),
                1280,
                720,
                ScreenshotFormat::Png,
            )
            .unwrap();
            assert_eq!((frame.content_width, frame.content_height), (width, height));
            let png = STANDARD.decode(frame.data).unwrap();
            let image = image::load_from_memory(&png).unwrap();
            assert_eq!((image.width(), image.height()), expected);
        }
    }
}
