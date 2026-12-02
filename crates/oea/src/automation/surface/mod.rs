//! 游戏画面的连接、观测与操作。

mod error;
mod resolution;
pub mod window;

pub use error::Error;
pub use resolution::{Resolution, ResolutionTransform};

use image::RgbaImage;

use crate::automation::{Key, Point720p, capabilities};

use self::window::{ConnectionMode, WindowSurface};

/// 一次游戏会话的画面与输入能力，坐标一律使用 1280×720 基准。
///
/// 实现负责把基准坐标映射到自己的输入空间，并保证截图已归一化到 1280×720。
pub(super) trait GameSurface: Send {
    /// 游戏画面尺寸，仅用于日志与错误提示。
    fn resolution(&self) -> Resolution;

    /// 截取一帧游戏画面并归一化到 1280×720。
    fn screenshot(&mut self) -> Result<RgbaImage, capabilities::Error>;

    /// 点击 720p 基准坐标，按下与抬起由实现配对完成。
    fn click(&mut self, point: Point720p) -> anyhow::Result<()>;

    /// 按下并松开一个逻辑按键。
    fn press_key(&mut self, key: Key) -> anyhow::Result<()>;

    /// 将鼠标移到 720p 基准坐标。
    fn move_mouse(&mut self, point: Point720p) -> anyhow::Result<()>;

    /// 让游戏进入可以接受输入的状态，失败时由调用方决定是否继续。
    fn activate(&mut self) -> anyhow::Result<()>;
}

pub(super) fn connect_surface() -> Result<Box<dyn GameSurface>, Error> {
    let environment = window::connect(ConnectionMode::Automation)?;
    Ok(Box::new(WindowSurface::new(environment)))
}
