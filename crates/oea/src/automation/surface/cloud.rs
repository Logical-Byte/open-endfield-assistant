//! 浏览器中的云终末地：通过调试协议截图与输入。
//!
//! 画面与输入都在网页视口内，坐标使用 CSS 像素；视口固定后与 720p 基准一一对应。

use std::{thread, time::Duration};

use anyhow::Context;
use image::RgbaImage;
use oea_browser::{Browser, LaunchOptions, Page, ScreenshotFormat};
use oea_window::ContentRect;
use tracing::{debug, info};

use crate::{
    app_paths::AppPaths,
    automation::{
        Key, Point720p,
        game_environment::{self, Resolution, ResolutionTransform},
        surface::{GameSurface, SAFE_MOUSE_POSITION},
    },
};

/// 云终末地页面地址。
const CLOUD_URL: &str = "https://endfield.hypergryph.com/cloud";
/// 用于定位云终末地页面的文本，浏览器会改写标题，只能用地址匹配。
const PAGE_MATCH: &str = "endfield.hypergryph.com";
/// 浏览器配置目录名，位于应用缓存目录下，同时保存登录态。
const PROFILE_DIR: &str = "cloud-browser";
/// 视口变更后等待串流重新协商的最长时间。
const STREAM_TIMEOUT: Duration = Duration::from_secs(5);
/// 点击「开始游戏」后等待串流出现的最长时间。云端重新分配机器可能需要十几秒。
const STREAM_START_TIMEOUT: Duration = Duration::from_secs(30);
/// 等待页面加载完成的最长时间。
const PAGE_READY_TIMEOUT: Duration = Duration::from_secs(10);
/// 点击「开始游戏」的脚本；按钮是普通 DOM 元素，直接触发点击即可。
const START_BUTTON_SCRIPT: &str = "(function(){var n=document.querySelectorAll('button,[role=button],a');\
 for(var i=0;i<n.length;i++){var t=n[i].textContent.trim();\
 if(t==='开始游戏'){n[i].click();return true;}}\
 return false;})()";
/// 页面自己恢复串流的等待时间，超时后才尝试点「开始游戏」。
const STREAM_RESUME_TIMEOUT: Duration = Duration::from_secs(3);
/// 轮询串流尺寸的间隔。
const STREAM_POLL: Duration = Duration::from_millis(100);

/// 连接云终末地失败的具体原因，由调用方转换成用户可行动的错误。
#[derive(Debug)]
pub(crate) enum CloudConnectError {
    /// 本机没有可用的 Chromium 系浏览器。
    BrowserMissing,
    /// 浏览器无法启动，或调试连接建立失败。
    BrowserUnavailable(anyhow::Error),
    /// 浏览器中没有云终末地页面。
    PageUnavailable(anyhow::Error),
    /// 页面还没有开始串流，通常是还没登录或没点开始游戏。
    PageNotReady,
    /// 游戏画面分辨率不支持。
    Resolution(game_environment::Error),
}

/// 一次云游戏会话，持有浏览器进程与长连接页面。
///
/// 调试连接必须保持：`Emulation` 的视口覆盖随连接断开而失效。
pub(crate) struct CloudSurface {
    /// 浏览器进程句柄；复用已有实例时不负责结束它。
    _browser: Browser,
    page: Page,
    transform: ResolutionTransform,
    resolution: Resolution,
}

impl CloudSurface {
    /// 浏览器配置目录，位于应用缓存目录下。
    fn profile_dir() -> anyhow::Result<std::path::PathBuf> {
        AppPaths::new()
            .map(|paths| paths.cache_dir().join(PROFILE_DIR))
            .map_err(anyhow::Error::msg)
    }

    /// 受管浏览器的当前状态，不会启动浏览器。
    pub(crate) fn state() -> super::CloudStatus {
        let Ok(dir) = Self::profile_dir() else {
            return super::CloudStatus {
                running: false,
                ready: false,
            };
        };
        let Ok(Some(browser)) = Browser::attach_existing(&dir) else {
            return super::CloudStatus {
                running: false,
                ready: false,
            };
        };
        let Ok(mut page) = browser.page(PAGE_MATCH) else {
            return super::CloudStatus {
                running: true,
                ready: false,
            };
        };
        let ready = stream_state(&mut page)
            .map(|state| state.width > 0)
            .unwrap_or(false);
        super::CloudStatus {
            running: true,
            ready,
        }
    }

    /// 连接或启动受管浏览器，并附着到云终末地页面。
    fn attach() -> Result<(Browser, Page), CloudConnectError> {
        let profile_dir = Self::profile_dir().map_err(CloudConnectError::BrowserUnavailable)?;
        let browser = match Browser::attach_existing(&profile_dir) {
            Ok(Some(browser)) => browser,
            Ok(None) => {
                if oea_browser::find_executable().is_none() {
                    return Err(CloudConnectError::BrowserMissing);
                }
                Browser::launch(&LaunchOptions {
                    executable: None,
                    user_data_dir: profile_dir,
                    url: CLOUD_URL.to_string(),
                    window_size: (1600, 1000),
                })
                .map_err(CloudConnectError::BrowserUnavailable)?
            }
            Err(error) => return Err(CloudConnectError::BrowserUnavailable(error)),
        };
        let page = browser
            .page(PAGE_MATCH)
            .map_err(CloudConnectError::PageUnavailable)?;
        Ok((browser, page))
    }

    /// 启动或复用受管浏览器，并尽量让它进入可串流状态。
    ///
    /// 返回的状态里 `ready` 为假时，通常是页面还在登录。
    pub(crate) fn open() -> Result<super::CloudStatus, CloudConnectError> {
        let (_browser, mut page) = Self::attach()?;
        let ready = start_stream(&mut page)?;
        Ok(super::CloudStatus {
            running: true,
            ready,
        })
    }

    /// 连接云终末地，并把网页视口固定为 1280×720。
    ///
    /// `require_stream` 为真时要求页面已经开始串流，否则视为还没登录或没开始游戏。
    /// 监控截图不要求串流，但同样固定视口：云端串流跟随视口尺寸，固定后截图与点击才是 1:1。
    pub(crate) fn connect(require_stream: bool) -> Result<Self, CloudConnectError> {
        let (browser, mut page) = Self::attach()?;
        page.set_viewport(1280, 720)
            .map_err(CloudConnectError::BrowserUnavailable)?;
        if require_stream {
            if !start_stream(&mut page)? {
                return Err(CloudConnectError::PageNotReady);
            }
            wait_for_stream(&mut page, 1280, 720).map_err(CloudConnectError::BrowserUnavailable)?;
        }

        let resolution = Resolution::new(1280, 720).map_err(CloudConnectError::Resolution)?;
        let content = ContentRect {
            x: 0,
            y: 0,
            width: 1280,
            height: 720,
        };
        let transform =
            ResolutionTransform::new(resolution, content).map_err(CloudConnectError::Resolution)?;
        info!(%resolution, "云游戏画面尺寸");

        Ok(Self {
            _browser: browser,
            page,
            transform,
            resolution,
        })
    }
}

impl GameSurface for CloudSurface {
    fn resolution(&self) -> Resolution {
        self.resolution
    }

    fn screenshot(&mut self) -> anyhow::Result<RgbaImage> {
        let bytes = self.page.screenshot(ScreenshotFormat::Png)?;
        let image = image::load_from_memory(&bytes).context("解码云游戏截图失败")?;
        Ok(self.transform.to_canonical_image(image.to_rgba8())?)
    }

    fn click(&mut self, point: Point720p) -> anyhow::Result<()> {
        let point = self.transform.to_physical(point);
        self.page.click(point.x, point.y)
    }

    fn press_key(&mut self, key: Key) -> anyhow::Result<()> {
        match key {
            Key::Escape => self.page.press_escape(),
        }
    }

    fn move_mouse_to_safe_position(&mut self) -> anyhow::Result<()> {
        let point = self.transform.to_physical(SAFE_MOUSE_POSITION);
        self.page.move_mouse(point.x, point.y)
    }

    fn activate(&mut self) -> anyhow::Result<()> {
        // 调试协议输入直接进入页面，不依赖窗口前台状态。
        Ok(())
    }
}

/// 视频元素的实际尺寸，页面还没有视频时为 0。
struct StreamState {
    width: u32,
    height: u32,
}

/// 读取视频元素的串流尺寸。
fn stream_state(page: &mut Page) -> anyhow::Result<StreamState> {
    let value = page.evaluate(
        "(function(){var v=document.querySelector('video');\
         return [v?v.videoWidth:0, v?v.videoHeight:0];})()",
    )?;
    let array = value.as_array().context("串流信息格式异常")?;
    let number = |index: usize| -> u32 {
        array
            .get(index)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0) as u32
    };

    Ok(StreamState {
        width: number(0),
        height: number(1),
    })
}

/// 让页面进入串流状态：先给页面自己恢复的机会，再尝试点击「开始游戏」。
///
/// 页面刚打开时按钮可能还没挂上点击处理，因此先等加载完成，并允许重复尝试。
fn start_stream(page: &mut Page) -> Result<bool, CloudConnectError> {
    if stream_ready(page, STREAM_RESUME_TIMEOUT)? {
        return Ok(true);
    }
    wait_for_page_ready(page)?;

    let deadline = std::time::Instant::now() + STREAM_START_TIMEOUT;
    loop {
        if click_start_button(page).map_err(CloudConnectError::BrowserUnavailable)? {
            debug!("已点击云游戏页面上的 “开始游戏”");
        }
        if stream_ready(page, Duration::from_secs(5))? {
            return Ok(true);
        }
        if std::time::Instant::now() >= deadline {
            return Ok(false);
        }
    }
}

/// 等待页面加载完成，最多等到 `PAGE_READY_TIMEOUT`。
fn wait_for_page_ready(page: &mut Page) -> Result<(), CloudConnectError> {
    let deadline = std::time::Instant::now() + PAGE_READY_TIMEOUT;
    loop {
        let state = page
            .evaluate("document.readyState")
            .map_err(CloudConnectError::BrowserUnavailable)?;
        if state.as_str() == Some("complete") {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Ok(());
        }
        thread::sleep(STREAM_POLL);
    }
}

/// 在超时内等待页面出现串流。
fn stream_ready(page: &mut Page, timeout: Duration) -> Result<bool, CloudConnectError> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if stream_state(page)
            .map_err(CloudConnectError::BrowserUnavailable)?
            .width
            > 0
        {
            return Ok(true);
        }
        if std::time::Instant::now() >= deadline {
            return Ok(false);
        }
        thread::sleep(STREAM_POLL);
    }
}

/// 点击页面上的「开始游戏」，返回是否找到并点击。
///
/// 页面需要一次点击才开始串流；登录失效时点击会弹出登录框，由后续串流检查继续判定。
fn click_start_button(page: &mut Page) -> anyhow::Result<bool> {
    Ok(page
        .evaluate(START_BUTTON_SCRIPT)?
        .as_bool()
        .unwrap_or(false))
}

/// 等待云端串流按新视口重新协商。
///
/// 视口改变后视频元素会短暂保持旧尺寸并被拉伸，需要等它的宽高比与视口一致再截图。
/// 页面上还没有视频元素时直接返回，避免在登录页等场景白等。
fn wait_for_stream(page: &mut Page, width: u32, height: u32) -> anyhow::Result<()> {
    let deadline = std::time::Instant::now() + STREAM_TIMEOUT;
    loop {
        let state = stream_state(page)?;
        if state.width == 0 || state.height == 0 {
            return Ok(());
        }
        let stream = u64::from(state.width) * u64::from(height);
        let viewport = u64::from(state.height) * u64::from(width);
        if stream.abs_diff(viewport) <= u64::from(width) {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            debug!("等待云游戏串流重新协商超时，按当前画面继续");
            return Ok(());
        }
        thread::sleep(STREAM_POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 手动冒烟测试：需要本机能启动浏览器，且受管浏览器已登录并开始串流。
    #[test]
    #[ignore = "需要本机可启动浏览器"]
    fn screenshot_is_canonical() {
        let mut surface = match CloudSurface::connect(true) {
            Ok(surface) => surface,
            Err(CloudConnectError::PageNotReady) => {
                println!("页面尚未进入游戏画面，跳过截图");
                return;
            }
            Err(error) => panic!("连接云游戏失败: {error:?}"),
        };
        let image = surface.screenshot().expect("截图失败");
        assert_eq!(image.dimensions(), (1280, 720));
    }
}
