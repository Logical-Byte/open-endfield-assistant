//! 游戏画面的连接、观测与操作。

mod error;
mod resolution;
pub mod window;

pub use error::Error;

use image::RgbaImage;
use tracing::info;

use crate::automation::{Key, Point720p, capabilities};

use self::{
    resolution::{Resolution, ResolutionTransform},
    window::ConnectionMode,
};

#[derive(Debug, Clone, Copy)]
pub enum ScreenshotSize {
    /// 与自动化坐标一致的 1280×720 画面。
    Canonical,
    /// 裁出的游戏画面，保留原始像素尺寸。
    Native,
    /// 将 720p 画面缩放到指定尺寸，每边至少一像素。
    Exact { width: u32, height: u32 },
}

#[derive(Debug)]
pub enum CaptureError {
    GameEnvironment(Error),
    CaptureFailed,
}

impl From<CaptureError> for capabilities::Error {
    fn from(error: CaptureError) -> Self {
        match error {
            CaptureError::GameEnvironment(reason) => reason.into(),
            CaptureError::CaptureFailed => Self::CaptureFailed,
        }
    }
}

/// 将已裁出的游戏画面归一化到 1280×720，供离线识别使用。
pub fn normalize_game_image(image: RgbaImage) -> Result<RgbaImage, Error> {
    let (width, height) = image.dimensions();
    ResolutionTransform::new(
        Resolution::new(width, height)?,
        oea_window::ContentRect {
            x: 0,
            y: 0,
            width,
            height,
        },
    )?
    .to_canonical_image(image)
}

/// 一次游戏会话的画面与输入能力，坐标一律使用 1280×720 基准。
///
/// 实现负责把基准坐标映射到自己的输入空间。请求其他截图尺寸时，输入坐标仍以 720p 为基准。
pub trait GameSurface: Send {
    /// 截取一帧游戏画面并归一化到 1280×720。
    fn screenshot(&mut self) -> Result<RgbaImage, CaptureError> {
        self.screenshot_with_size(ScreenshotSize::Canonical)
    }

    /// 按指定尺寸截取一帧游戏画面。
    fn screenshot_with_size(&mut self, size: ScreenshotSize) -> Result<RgbaImage, CaptureError>;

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
    let surface = window::connect(ConnectionMode::Automation)?;
    info!("游戏分辨率: {}", surface.resolution());
    Ok(Box::new(surface))
}
