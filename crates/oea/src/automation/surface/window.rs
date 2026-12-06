//! 窗口查找、画面准备和系统键鼠输入。

use image::{RgbaImage, imageops};
use oea_window::{ContentKind, InputPolicy, MouseButton, TitleMatch, Window, WindowQuery};
use tracing::{debug, warn};

use crate::automation::{Key, Point720p};

use super::{CaptureError, Error, GameSurface, Resolution, ResolutionTransform, ScreenshotSize};

/// 游戏连接的用途，同时确定允许的窗口副作用与显示条件检查。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionMode {
    /// 准备 1280×720 游戏画面、保留尺寸移回工作区，并检查原生客户端 HDR。
    Automation,
    /// 只读取当前窗口和游戏画面，不激活、不恢复、不移动、不调整尺寸，也不检查 HDR。
    Monitor,
}

/// 支持的终末地运行方式。两种窗口同时存在时按声明顺序优先。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// Windows 客户端，客户区就是游戏画面。
    Desktop,
    /// 浏览器中的云游戏，游戏画面是客户区内的网页视口。
    Cloud,
}

impl Target {
    const ALL: [Self; 2] = [Self::Desktop, Self::Cloud];

    fn window_query(self) -> WindowQuery<'static> {
        match self {
            Self::Desktop => WindowQuery {
                class_name: Some("UnityWndClass"),
                title: Some(TitleMatch::Exact("Endfield")),
            },
            // 浏览器会在标题后追加站点名，只能按包含匹配。
            Self::Cloud => WindowQuery {
                class_name: Some("Chrome_WidgetWin_1"),
                title: Some(TitleMatch::Contains("云·终末地")),
            },
        }
    }

    fn content_kind(self) -> ContentKind {
        match self {
            Self::Desktop => ContentKind::Client,
            Self::Cloud => ContentKind::BrowserViewport,
        }
    }

    /// 把游戏画面调整为 1280×720。
    ///
    /// 客户端通过 `Alt+Enter` 退出全屏后调整客户区；云游戏靠长按 `Esc` 退出全屏，
    /// 再按浏览器实测视口边距反推客户区，让网页视口等于 1280×720。
    fn prepare_720p(self, window: Window) -> anyhow::Result<()> {
        match self {
            Self::Desktop => window
                .ensure_unity_windowed()
                .and_then(|()| window.resize_client(1280, 720)),
            Self::Cloud => window.resize_chromium_viewport(1280, 720),
        }
    }
}

/// 按连接用途准备窗口并检查显示条件。所有调用都检查客户区与内容区域尺寸有效性。
pub fn connect(mode: ConnectionMode) -> Result<WindowSurface, Error> {
    let (target, window) = find_window().ok_or(Error::WindowUnavailable)?;
    debug!(?target, "已定位终末地窗口");

    if mode == ConnectionMode::Automation {
        target.prepare_720p(window).map_err(|error| {
            warn!(error = %error, "自动将终末地画面调整为 1280×720 失败");
            debug!(error = ?error, "游戏窗口调整失败详情");
            Error::WindowCannotResizeTo720p
        })?;
        let _ = window
            .adjust_client_to_work_area(true)
            .inspect_err(|error| warn!(error = %error, "调整游戏窗口到工作区失败"));
    }

    let content = window
        .content_rect(target.content_kind())
        .map_err(|error| {
            debug!(error = ?error, "读取游戏画面区域失败");
            Error::WindowUnavailable
        })?;
    let size = window.client_size().map_err(|error| {
        debug!(error = ?error, "读取游戏窗口尺寸失败");
        Error::WindowUnavailable
    })?;
    let client = Resolution::new(size.width, size.height)?;
    let resolution = Resolution::new(content.width, content.height)?;
    if mode == ConnectionMode::Automation && (resolution.width != 1280 || resolution.height != 720)
    {
        warn!(%resolution, "游戏画面在定位后未保持 1280×720");
        return Err(Error::WindowCannotResizeTo720p);
    }

    // 云游戏的画面由浏览器合成，桌面为 SDR 内容，不受显示器 HDR 输出影响。
    if mode == ConnectionMode::Automation && target == Target::Desktop {
        match window.is_hdr_enabled() {
            Ok(true) => return Err(Error::HdrEnabled),
            Ok(false) => {}
            Err(error) => warn!("检查显示器 HDR 状态失败: {error:#}，继续执行任务"),
        }
    }

    let transform = ResolutionTransform::new(client, content)?;

    Ok(WindowSurface {
        window,
        input: InputPolicy::default().bind(window),
        resolution,
        transform,
    })
}

/// 任一终末地窗口位于前台。供任务热键判断适用范围。
#[cfg(windows)]
pub(crate) fn is_game_window_foreground() -> bool {
    Target::ALL.into_iter().any(|target| {
        find_matching_window(target.window_query())
            .and_then(|window| window.is_foreground().ok())
            .unwrap_or(false)
    })
}

fn find_window() -> Option<(Target, Window)> {
    Target::ALL.into_iter().find_map(|target| {
        find_matching_window(target.window_query()).map(|window| (target, window))
    })
}

fn find_matching_window(query: WindowQuery<'static>) -> Option<Window> {
    match oea_window::search(query) {
        Ok(window) => window,
        Err(error) => {
            debug!(error = ?error, "定位游戏窗口失败");
            None
        }
    }
}

/// Windows 客户端或普通浏览器窗口。输入使用系统键鼠。
pub struct WindowSurface {
    window: Window,
    input: oea_window::Input,
    transform: ResolutionTransform,
    resolution: Resolution,
}

impl WindowSurface {
    pub(super) fn resolution(&self) -> Resolution {
        self.resolution
    }

    /// 返回窗口客户区的物理像素尺寸，供开发者 CLI 报告连接结果。
    pub fn client_size(&self) -> (u32, u32) {
        self.transform.client_resolution().dimensions()
    }
}

impl GameSurface for WindowSurface {
    fn screenshot_with_size(&mut self, size: ScreenshotSize) -> Result<RgbaImage, CaptureError> {
        let raw = self.window.screenshot().map_err(|error| {
            debug!(error = ?error, "游戏截图失败");
            CaptureError::CaptureFailed
        })?;
        match size {
            ScreenshotSize::Canonical => self.transform.to_canonical_image(raw),
            ScreenshotSize::Native => self.transform.to_content_image(raw),
            ScreenshotSize::Exact { width, height } => {
                self.transform.to_canonical_image(raw).map(|image| {
                    imageops::resize(
                        &image,
                        width.max(1),
                        height.max(1),
                        imageops::FilterType::Triangle,
                    )
                })
            }
        }
        .map_err(CaptureError::GameEnvironment)
    }

    fn click(&mut self, point: Point720p) -> anyhow::Result<()> {
        let point = self.transform.to_client_point(point);
        self.input.click(MouseButton::Left, point)
    }

    fn press_key(&mut self, key: Key) -> anyhow::Result<()> {
        let virtual_key = match key {
            Key::Escape => 0x1B,
        };
        self.input.press_key(virtual_key)
    }

    fn move_mouse(&mut self, point: Point720p) -> anyhow::Result<()> {
        let point = self.transform.to_client_point(point);
        self.input.move_mouse(point)
    }

    fn activate(&mut self) -> anyhow::Result<()> {
        self.window.activate()
    }
}
