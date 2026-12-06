//! 游戏窗口连接、显示条件检查与识别坐标转换。

mod connection;
mod error;
mod resolution;

pub(crate) use connection::{Connection, ConnectionSnapshot, ConnectionStatus, WindowSource};
pub use error::Error;
pub use resolution::{Resolution, ResolutionTransform};

use tracing::{debug, warn};

use connection::SourceKind;
use oea_window::{ContentKind, TitleMatch, Window, WindowQuery};

/// 游戏连接的用途，同时确定允许的窗口副作用与显示条件检查。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionMode {
    /// 准备 1280×720 游戏画面、保留尺寸移回工作区，并检查原生客户端 HDR。
    Automation,
    /// 只读取当前窗口和游戏画面，不激活、不恢复、不移动、不调整尺寸，也不检查 HDR。
    Monitor,
}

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

pub struct Environment {
    pub window: Window,
    pub resolution: Resolution,
    /// 720p 识别坐标与窗口客户区物理坐标之间的转换。
    pub transform: ResolutionTransform,
}

/// 为独立开发者 CLI 查找一次窗口，并按指定用途准备游戏环境。
pub fn connect(mode: ConnectionMode) -> Result<Environment, Error> {
    let source = connection::discover().ok_or(Error::WindowUnavailable)?;
    connect_to(&source, mode, || Ok(()))
}

/// 使用已选中的窗口准备游戏环境和坐标转换。
pub(crate) fn connect_to(
    source: &WindowSource,
    mode: ConnectionMode,
    validate: impl Fn() -> Result<(), Error>,
) -> Result<Environment, Error> {
    let target = source.kind();
    let window = source.window();
    debug!(?target, "已定位终末地窗口");

    if mode == ConnectionMode::Automation {
        if let Err(error) = target.prepare_720p(window, || validate().map_err(Into::into)) {
            validate()?;
            warn!(error = %error, "自动将终末地画面调整为 1280×720 失败");
            debug!(error = ?error, "游戏窗口调整失败详情");
            return Err(Error::WindowCannotResizeTo720p);
        }
        validate()?;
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
    if mode == ConnectionMode::Automation && target == SourceKind::Desktop {
        match window.is_hdr_enabled() {
            Ok(true) => return Err(Error::HdrEnabled),
            Ok(false) => {}
            Err(error) => warn!("检查显示器 HDR 状态失败: {error:#}，继续执行任务"),
        }
    }

    let transform = ResolutionTransform::new(client, content)?;

    Ok(Environment {
        window,
        resolution,
        transform,
    })
}
