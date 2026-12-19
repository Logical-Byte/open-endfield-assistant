//! 窗口查找、画面准备和系统键鼠输入。

use image::{RgbaImage, imageops};
use oea_window::{ContentKind, InputPolicy, MouseButton, TitleMatch, Window, WindowQuery};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tracing::{debug, info, warn};

use super::connection::SourceKind;
use crate::automation::{Key, Point720p, capabilities};

use super::{
    CaptureError, ConnectionMode, Error, Resolution, ResolutionTransform, ScreenshotSize, Surface,
};

impl SourceKind {
    const ALL: [Self; 2] = [Self::Desktop, Self::BrowserCloud];

    fn window_query(self) -> WindowQuery<'static> {
        match self {
            Self::Desktop => WindowQuery {
                class_name: Some("UnityWndClass"),
                title: Some(TitleMatch::Exact("Endfield")),
            },
            // 浏览器会在标题后追加站点名，只能按包含匹配。
            Self::BrowserCloud => WindowQuery {
                class_name: Some("Chrome_WidgetWin_1"),
                title: Some(TitleMatch::Contains("云·终末地")),
            },
        }
    }

    fn content_kind(self) -> ContentKind {
        match self {
            Self::Desktop => ContentKind::Client,
            Self::BrowserCloud => ContentKind::BrowserViewport,
        }
    }

    /// 把游戏画面调整为 1280×720。
    ///
    /// 客户端通过 `Alt+Enter` 退出全屏后调整客户区；云游戏靠长按 `Esc` 退出全屏，
    /// 再按浏览器实测视口边距反推客户区，让网页视口等于 1280×720。
    fn prepare_720p(
        self,
        window: Window,
        validate: impl Fn() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        match self {
            Self::Desktop => {
                window.ensure_unity_windowed(&validate)?;
                validate()?;
                window.resize_client(1280, 720)
            }
            Self::BrowserCloud => window.resize_chromium_viewport(1280, 720, validate),
        }
    }
}

/// 每次连接都重新查找游戏窗口，优先选择 Windows 客户端，其次选择浏览器中的云终末地。
/// `mode` 只决定连接时如何准备画面。
pub fn connect(mode: ConnectionMode) -> Result<Box<dyn Surface>, Error> {
    discover()
        .ok_or(Error::WindowUnavailable)?
        .connect(mode, None)
}

pub(super) fn discover() -> Option<Source> {
    SourceKind::ALL.into_iter().find_map(|kind| {
        let query = kind.window_query();
        let window = oea_window::search(query)
            .inspect_err(|error| debug!(?kind, ?error, "定位游戏窗口失败"))
            .ok()??;
        let title = window.matching_title(query)?;
        Some(Source {
            window,
            kind,
            title,
        })
    })
}

#[derive(Clone)]
pub(crate) struct Source {
    window: Window,
    pub(super) kind: SourceKind,
    pub(super) title: String,
}

impl Source {
    pub(super) fn observe(&self) -> Option<Self> {
        let title = self.window.matching_title(self.kind.window_query())?;
        Some(Self { title, ..*self })
    }

    pub(super) fn is_foreground(&self) -> bool {
        self.window.is_foreground().unwrap_or(false)
    }

    pub(super) fn matches(&self) -> bool {
        self.window
            .matching_title(self.kind.window_query())
            .is_some()
    }

    pub(super) fn connect(
        self,
        mode: ConnectionMode,
        invalidated: Option<Arc<AtomicBool>>,
    ) -> Result<Box<dyn Surface>, Error> {
        let binding = Binding {
            source: self,
            invalidated,
        };
        let window = binding.source.window;
        let target = binding.source.kind;
        binding.validate()?;
        if mode == ConnectionMode::Automation {
            let result = target.prepare_720p(window, || binding.validate().map_err(Into::into));
            binding.validate()?;
            result.map_err(|error| {
                if let Some(reason) = error.downcast_ref::<Error>() {
                    return reason.clone();
                }
                warn!(error = %error, "自动将终末地画面调整为 1280×720 失败");
                debug!(error = ?error, "游戏窗口调整失败详情");
                Error::WindowCannotResizeTo720p
            })?;
            let _ = window
                .adjust_client_to_work_area(true)
                .inspect_err(|error| warn!(error = %error, "调整游戏窗口到工作区失败"));
        }
        let geometry_error = |error: anyhow::Error| {
            debug!(?error, "读取游戏画面区域或窗口尺寸失败");
            binding.validate().err().unwrap_or(Error::WindowUnavailable)
        };
        let content = window
            .content_rect(target.content_kind())
            .map_err(geometry_error)?;
        let size = window.client_size().map_err(geometry_error)?;
        let client = Resolution::new(size.width, size.height)?;
        let resolution = Resolution::new(content.width, content.height)?;
        if mode == ConnectionMode::Automation
            && (resolution.width != 1280 || resolution.height != 720)
        {
            warn!(%resolution, "游戏画面在定位后未保持 1280×720");
            return Err(Error::WindowCannotResizeTo720p);
        }

        // 云游戏的画面由浏览器合成，桌面为 SDR 内容，不受显示器 HDR 输出影响。
        if mode == ConnectionMode::Automation && target == SourceKind::Desktop {
            match window.is_hdr_enabled() {
                Ok(true) => return Err(Error::HdrEnabled),
                Ok(false) => {}
                Err(error) => warn!("检查显示器 HDR 状态失败: {error:#}，继续执行任务"),
            }
        }

        let transform = ResolutionTransform::new(client, content)?;

        if mode == ConnectionMode::Automation {
            info!("游戏分辨率: {resolution}");
        }

        binding.validate()?;
        Ok(Box::new(WindowSurface {
            binding,
            input: InputPolicy::builder()
                .activate_before_input(false)
                .build()
                .bind(window),
            transform,
        }))
    }
}

struct Binding {
    source: Source,
    invalidated: Option<Arc<AtomicBool>>,
}

impl Binding {
    fn validate(&self) -> Result<(), Error> {
        if !self.source.matches()
            || self
                .invalidated
                .as_ref()
                .is_some_and(|lost| lost.load(Ordering::Acquire))
        {
            return Err(Error::WindowConnectionLost);
        }
        Ok(())
    }
}

struct WindowSurface {
    binding: Binding,
    input: oea_window::Input,
    transform: ResolutionTransform,
}

impl WindowSurface {
    fn send_input(
        &mut self,
        send: impl FnOnce(&mut oea_window::Input) -> anyhow::Result<()>,
    ) -> Result<(), capabilities::Error> {
        self.binding.validate()?;
        let result = self.binding.source.window.activate_and_wait();
        // 等待前台焦点期间浏览器可能已切换标签页。
        self.binding.validate()?;
        let result = result.and_then(|()| send(&mut self.input));
        self.finish_input(result)
    }

    fn finish_input(&self, result: anyhow::Result<()>) -> Result<(), capabilities::Error> {
        self.binding.validate()?;
        result.map_err(|error| {
            debug!(?error, "操作游戏窗口失败");
            capabilities::Error::ExecutionFailed
        })
    }
}

impl Surface for WindowSurface {
    fn screenshot_with_size(&mut self, size: ScreenshotSize) -> Result<RgbaImage, CaptureError> {
        self.binding
            .validate()
            .map_err(CaptureError::GameEnvironment)?;
        let result = self.binding.source.window.screenshot();
        self.binding
            .validate()
            .map_err(CaptureError::GameEnvironment)?;
        let raw = result.map_err(|error| {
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

    fn click(&mut self, point: Point720p) -> Result<(), capabilities::Error> {
        let point = self.transform.to_client_point(point);
        self.send_input(|input| input.click(MouseButton::Left, point))
    }

    fn press_key(&mut self, key: Key) -> Result<(), capabilities::Error> {
        let virtual_key = match key {
            Key::Escape => 0x1B,
        };
        self.send_input(|input| input.press_key(virtual_key))
    }

    fn move_mouse(&mut self, point: Point720p) -> Result<(), capabilities::Error> {
        let point = self.transform.to_client_point(point);
        self.send_input(|input| input.move_mouse(point))
    }

    fn activate(&mut self) -> Result<(), capabilities::Error> {
        self.binding.validate()?;
        self.finish_input(self.binding.source.window.activate())
    }
}
