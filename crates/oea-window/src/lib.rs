//! 目标窗口查找、原始客户区截图与物理输入。
//!
//! 坐标和尺寸均使用客户区物理像素。窗口引用不拥有系统窗口，不自动重新查找。
//! 物理输入会操作系统光标和前台窗口，调用方应串行使用输入器。

mod input;
#[cfg(windows)]
mod windows;

pub use input::{Input, InputPolicy, InputPolicyBuilder, MouseButton, ScrollDelta};

use image::RgbaImage;

/// 客户区内的物理像素坐标。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// 一次查询观察到的客户区物理像素尺寸。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientSize {
    pub width: u32,
    pub height: u32,
}

/// 窗口内容区域在客户区中的位置与尺寸，使用物理像素。
///
/// 浏览器窗口的客户区还包含自绘的标签栏与地址栏，游戏画面只占据其中的网页视口。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// 内容区域的判定方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentKind {
    /// 整个客户区，例如原生游戏客户端。
    Client,
    /// 浏览器网页视口，排除标签栏、地址栏等浏览器自身界面。
    BrowserViewport,
}

/// 窗口标题匹配方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleMatch<'a> {
    /// 与窗口标题完全一致。
    Exact(&'a str),
    /// 窗口标题包含指定文本。浏览器会改写标题，云游戏只能按包含匹配。
    Contains(&'a str),
}

/// 匹配窗口条件，指定的条件必须同时满足。未指定的字段不参与匹配。
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowQuery<'a> {
    pub class_name: Option<&'a str>,
    pub title: Option<TitleMatch<'a>>,
}

/// 查找第一个匹配的顶层窗口，未找到返回 `None`。
///
/// 不恢复窗口、不改变前台窗口。非 Windows 平台返回 unsupported error。
pub fn search(query: WindowQuery<'_>) -> anyhow::Result<Option<Window>> {
    Ok(search_all(query)?
        .into_iter()
        .next()
        .map(|(window, _)| window))
}

/// 按枚举顺序返回匹配的顶层窗口及当时的标题。
pub fn search_all(query: WindowQuery<'_>) -> anyhow::Result<Vec<(Window, String)>> {
    #[cfg(windows)]
    {
        windows::window::search_all(query)
    }
    #[cfg(not(windows))]
    {
        let _ = query;
        Err(unsupported())
    }
}

/// 非拥有型窗口引用。窗口关闭后操作会失败，系统也可能重用原生窗口标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    #[cfg(windows)]
    raw: ::windows::Win32::Foundation::HWND,
}

// 仅保存非拥有型 HWND，不持有线程关联资源。输入屏蔽只存在于同步方法调用内部。
#[cfg(windows)]
unsafe impl Send for Window {}

impl Window {
    /// 直接检查当前窗口是否匹配查询，并返回观察到的窗口标题。
    pub fn matching_title(&self, query: WindowQuery<'_>) -> Option<String> {
        #[cfg(windows)]
        {
            windows::window::matching_title(*self, query)
        }
        #[cfg(not(windows))]
        {
            let _ = query;
            None
        }
    }

    /// 读取当前客户区尺寸，不缓存。零尺寸或窗口已失效时返回错误。
    pub fn client_size(&self) -> anyhow::Result<ClientSize> {
        #[cfg(windows)]
        {
            let _dpi = windows::DpiContext::enter()?;
            windows::validate(*self)?;
            let (width, height) = windows::window::client_size(*self)?;
            Ok(ClientSize {
                width: width as u32,
                height: height as u32,
            })
        }
        #[cfg(not(windows))]
        {
            Err(unsupported())
        }
    }

    /// 捕获完整客户区，返回物理尺寸 RGBA 像素。默认使用 `PrintWindow`。
    ///
    /// 不缩放、不编码、不激活窗口。截图尺寸可能与此前查询不同。调用为同步操作，
    /// 会等待目标窗口处理截图请求，不保证最小化或特殊渲染窗口能够提供有效画面。
    pub fn screenshot(&self) -> anyhow::Result<RgbaImage> {
        #[cfg(windows)]
        {
            let _dpi = windows::DpiContext::enter()?;
            windows::validate(*self)?;
            windows::capture::PrintWindowState::new(*self).screencap()
        }
        #[cfg(not(windows))]
        {
            Err(unsupported())
        }
    }

    /// 查询目标窗口是否位于前台，不改变前台窗口。
    pub fn is_foreground(&self) -> anyhow::Result<bool> {
        #[cfg(windows)]
        {
            windows::validate(*self)?;
            Ok(windows::window::is_foreground(*self))
        }
        #[cfg(not(windows))]
        {
            Err(unsupported())
        }
    }

    /// 请求激活目标窗口并移到 Z 序顶部，不设置始终置顶。
    ///
    /// 请求可能异步完成，返回成功不保证已成为前台窗口。
    pub fn activate(&self) -> anyhow::Result<()> {
        #[cfg(windows)]
        {
            windows::validate(*self)?;
            windows::window::request_activation(*self)
        }
        #[cfg(not(windows))]
        {
            Err(unsupported())
        }
    }

    /// 请求激活并等待系统确认窗口在前台。
    pub fn activate_and_wait(&self) -> anyhow::Result<()> {
        #[cfg(windows)]
        {
            windows::window::activate_and_wait(*self)
        }
        #[cfg(not(windows))]
        {
            Err(unsupported())
        }
    }

    /// 窗口最小化时将其恢复，并等待最小化状态结束。
    pub fn restore_if_minimized(&self) -> anyhow::Result<()> {
        #[cfg(windows)]
        {
            windows::window::restore_if_minimized(*self)
        }
        #[cfg(not(windows))]
        {
            Err(unsupported())
        }
    }

    /// 按 Unity 的 `Alt+Enter` 协议退出全屏，等待窗口化几何恢复。
    ///
    /// 仅适用于支持该协议的 Unity 窗口。先恢复最小化或最大化，
    /// 全屏时激活窗口并发送组合键，准备失败或等待超时返回错误。
    pub fn ensure_unity_windowed(
        &self,
        before_input: impl FnOnce() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        #[cfg(windows)]
        {
            let _dpi = windows::DpiContext::enter()?;
            windows::validate(*self)?;
            windows::window::ensure_unity_windowed(*self, before_input)
        }
        #[cfg(not(windows))]
        {
            let _ = before_input;
            Err(unsupported())
        }
    }

    /// 将客户区调整为指定物理像素尺寸，并等待尺寸连续稳定。
    ///
    /// 调用方应先完成目标窗口的窗口化过渡。此方法不激活窗口、不退出全屏。
    pub fn resize_client(&self, width: i32, height: i32) -> anyhow::Result<()> {
        #[cfg(windows)]
        {
            let _dpi = windows::DpiContext::enter()?;
            windows::validate(*self)?;
            windows::window::resize_client(*self, width, height)
        }
        #[cfg(not(windows))]
        {
            let _ = (width, height);
            Err(unsupported())
        }
    }

    /// 读取内容区域在客户区中的矩形，不缓存。
    ///
    /// `ContentKind::BrowserViewport` 通过 UI Automation 读取网页视口，读不到时返回错误。
    pub fn content_rect(&self, kind: ContentKind) -> anyhow::Result<ContentRect> {
        #[cfg(windows)]
        {
            let _dpi = windows::DpiContext::enter()?;
            windows::validate(*self)?;
            windows::window::content_rect(*self, kind)
        }
        #[cfg(not(windows))]
        {
            let _ = kind;
            Err(unsupported())
        }
    }

    /// 调整 Chromium 窗口，使网页视口的物理像素尺寸等于指定尺寸并保持稳定。
    ///
    /// 浏览器窗口的客户区包含自绘的工具栏，外框尺寸由实测的视口偏移反推，
    /// 不能使用 `AdjustWindowRectExForDpi` 预测。先恢复最小化或最大化窗口，
    /// 全屏时激活窗口并长按 `Esc` 退出。退出失败、读不到视口或尺寸不稳定时返回错误。
    pub fn resize_chromium_viewport(
        &self,
        width: i32,
        height: i32,
        validate: impl Fn() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        #[cfg(windows)]
        {
            let _dpi = windows::DpiContext::enter()?;
            windows::validate(*self)?;
            windows::window::resize_viewport(*self, width, height, validate)
        }
        #[cfg(not(windows))]
        {
            let _ = (width, height, validate);
            Err(unsupported())
        }
    }

    /// 调整客户区相对显示器工作区的位置。跳过最小化和最大化窗口。
    ///
    /// `preserve_size` 为 `false` 时，允许缩小超出工作区的客户区并等待尺寸稳定。
    /// 为 `true` 时只移动，客户区过大时仍可能部分超出工作区。
    /// 移动请求异步提交，不检查其他窗口遮挡，不保证返回时已完整可见。
    pub fn adjust_client_to_work_area(&self, preserve_size: bool) -> anyhow::Result<()> {
        #[cfg(windows)]
        {
            let _dpi = windows::DpiContext::enter()?;
            windows::window::adjust_client_to_work_area(*self, preserve_size)
        }
        #[cfg(not(windows))]
        {
            let _ = preserve_size;
            Err(unsupported())
        }
    }

    /// 查询窗口所在显示器是否启用 HDR。查询失败由调用方决定是否继续。
    pub fn is_hdr_enabled(&self) -> anyhow::Result<bool> {
        #[cfg(windows)]
        {
            windows::validate(*self)?;
            windows::window::is_hdr_enabled_on_window_monitor(*self)
        }
        #[cfg(not(windows))]
        {
            Err(unsupported())
        }
    }
}

#[cfg(not(windows))]
fn unsupported() -> anyhow::Error {
    anyhow::anyhow!(
        "window operations are not supported on {}",
        std::env::consts::OS
    )
}
