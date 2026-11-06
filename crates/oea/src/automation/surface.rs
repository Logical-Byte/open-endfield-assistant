//! 游戏画面的观测与操作入口。
//!
//! 工作流只依赖 [`GameSurface`]，不关心游戏是本地窗口还是浏览器中的云游戏，
//! 也不关心坐标如何映射到具体的截图与输入实现。

use image::RgbaImage;
use oea_window::{InputPolicy, MouseButton, Window};
use serde::Serialize;
use tracing::{debug, warn};
use ts_rs::TS;

use crate::automation::{
    Key, Point720p,
    game_environment::{self, Environment, Requirements, Resolution, ResolutionTransform},
};

mod cloud;

pub(crate) use cloud::{CloudConnectError, CloudSurface};

/// 受管云终末地的状态。
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "cloud/", rename = "CloudStatus")]
pub struct CloudStatus {
    /// 受管浏览器是否正在运行。
    pub running: bool,
    /// 页面是否已经开始串流，可以开始任务。
    pub ready: bool,
}

/// 避免鼠标悬停干扰后续识别的安全位置，使用 720p 基准坐标。
const SAFE_MOUSE_POSITION: Point720p = Point720p { x: 640, y: 360 };

/// 一次游戏会话的画面与输入能力，坐标一律使用 1280×720 基准。
///
/// 实现负责把基准坐标映射到自己的输入空间，并保证截图已归一化到 1280×720。
pub trait GameSurface: Send {
    /// 游戏画面尺寸，仅用于日志与错误提示。
    fn resolution(&self) -> Resolution;

    /// 截取一帧游戏画面并归一化到 1280×720。
    fn screenshot(&mut self) -> anyhow::Result<RgbaImage>;

    /// 点击 720p 基准坐标，按下与抬起由实现配对完成。
    fn click(&mut self, point: Point720p) -> anyhow::Result<()>;

    /// 按下并松开一个逻辑按键。
    fn press_key(&mut self, key: Key) -> anyhow::Result<()>;

    /// 将鼠标移到不会干扰后续识别的安全位置。
    fn move_mouse_to_safe_position(&mut self) -> anyhow::Result<()>;

    /// 让游戏进入可以接受输入的状态，失败时由调用方决定是否继续。
    fn activate(&mut self) -> anyhow::Result<()>;
}

/// 查询受管云终末地的状态，不会启动浏览器。
pub(crate) fn cloud_status() -> CloudStatus {
    CloudSurface::state()
}

/// 启动或复用受管云终末地浏览器。
pub(crate) fn open_cloud() -> Result<CloudStatus, game_environment::Error> {
    CloudSurface::open().map_err(map_cloud_error)
}

/// 连接游戏画面：受管云游戏（已就绪）优先，其次本地客户端，最后是用户浏览器中的云终末地。
///
/// 不会自动启动浏览器：启动由用户在界面上显式触发。
pub(crate) fn connect(
    requirements: Requirements,
) -> Result<Box<dyn GameSurface>, game_environment::Error> {
    let cloud = CloudSurface::state();

    // 1. 已就绪的受管浏览器优先：用户显式启动过它，说明当前就是要用云。
    if cloud.ready {
        return CloudSurface::connect(true)
            .map(|surface| Box::new(surface) as Box<dyn GameSurface>)
            .map_err(map_cloud_error);
    }

    // 2. Windows 客户端窗口。
    match game_environment::connect_client(requirements) {
        Ok(environment) => return Ok(Box::new(DesktopSurface::new(environment))),
        Err(game_environment::Error::WindowUnavailable) => {}
        Err(error) => return Err(error),
    }

    // 3. 用户自己浏览器中的云终末地：沿用窗口截图。
    match game_environment::connect(requirements) {
        Ok(environment) => return Ok(Box::new(DesktopSurface::new(environment))),
        Err(game_environment::Error::WindowUnavailable) => {}
        Err(error) => return Err(error),
    }

    // 4. 都不存在：受管浏览器在运行但没就绪时提示去登录，否则提示打开游戏。
    if cloud.running {
        warn!("受管云终末地还没有开始串流，请先登录并开始游戏");
        Err(game_environment::Error::CloudPageUnavailable)
    } else {
        Err(game_environment::Error::WindowUnavailable)
    }
}

/// 把云游戏连接失败原因转换为用户可行动的错误。
fn map_cloud_error(error: CloudConnectError) -> game_environment::Error {
    match error {
        CloudConnectError::BrowserMissing => {
            debug!("未找到 Chrome 或 Edge，无法运行云终末地");
            game_environment::Error::CloudBrowserMissing
        }
        CloudConnectError::BrowserUnavailable(source) => {
            debug!(error = ?source, "启动云游戏浏览器失败");
            game_environment::Error::CloudBrowserStartFailed
        }
        CloudConnectError::PageUnavailable(source) => {
            debug!(error = ?source, "连接云游戏页面失败");
            game_environment::Error::CloudPageUnavailable
        }
        CloudConnectError::PageNotReady => {
            warn!("云游戏页面还没有开始串流，请在弹出的浏览器窗口里登录并开始游戏");
            game_environment::Error::CloudPageUnavailable
        }
        CloudConnectError::Resolution(error) => error,
    }
}

/// 本地游戏窗口：内容区域等于窗口客户区，输入是系统级物理键鼠。
pub(crate) struct DesktopSurface {
    window: Window,
    input: oea_window::Input,
    transform: ResolutionTransform,
    resolution: Resolution,
}

impl DesktopSurface {
    pub(crate) fn new(environment: Environment) -> Self {
        let input = InputPolicy::default().bind(environment.window);
        Self {
            window: environment.window,
            input,
            transform: environment.transform,
            resolution: environment.resolution,
        }
    }
}

impl GameSurface for DesktopSurface {
    fn resolution(&self) -> Resolution {
        self.resolution
    }

    fn screenshot(&mut self) -> anyhow::Result<RgbaImage> {
        let raw = self.window.screenshot()?;
        Ok(self.transform.to_canonical_image(raw)?)
    }

    fn click(&mut self, point: Point720p) -> anyhow::Result<()> {
        let point = self.transform.to_physical(point);
        self.input.click(MouseButton::Left, point)
    }

    fn press_key(&mut self, key: Key) -> anyhow::Result<()> {
        let virtual_key = match key {
            Key::Escape => 0x1B,
        };
        self.input.press_key(virtual_key)
    }

    fn move_mouse_to_safe_position(&mut self) -> anyhow::Result<()> {
        let point = self.transform.to_physical(SAFE_MOUSE_POSITION);
        self.input.move_mouse(point)
    }

    fn activate(&mut self) -> anyhow::Result<()> {
        self.window.activate()
    }
}
