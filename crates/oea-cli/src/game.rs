//! 按命令装配游戏连接、截图与导航能力，不加载无关的识别资源。

use std::{path::PathBuf, thread, time::Duration};

use image::RgbaImage;
use oea_lib::automation::{
    Clock, Input, Key, Point720p, ScreenCapture, TemplateMatch, TemplateMatching, TemplateTarget,
    capabilities,
    surface::{GameSurface, window::WindowSurface},
    template_loader::TemplateLoader,
};
use oea_vision as vision;
use tracing::debug;

use super::commands;

pub(super) fn connect() -> Result<WindowSurface, commands::Error> {
    #[cfg(windows)]
    {
        use oea_lib::automation::surface::window;

        Ok(window::connect(window::ConnectionMode::Automation).map_err(anyhow::Error::new)?)
    }
    #[cfg(not(windows))]
    {
        Err(commands::Error {
            kind: "platform_unsupported",
            source: anyhow::anyhow!(
                "game window commands are unsupported on {}",
                std::env::consts::OS
            ),
        })
    }
}

/// 导航器需要的四种能力。截图命令无需创建输入器或模板缓存。
pub(super) struct NavigationContext {
    surface: WindowSurface,
    templates: TemplateLoader,
}

impl NavigationContext {
    pub(super) fn new(surface: WindowSurface, templates_root: impl Into<PathBuf>) -> Self {
        Self {
            surface,
            templates: TemplateLoader::new(templates_root),
        }
    }
}

impl ScreenCapture for NavigationContext {
    fn screenshot(&mut self) -> Result<RgbaImage, capabilities::Error> {
        self.surface.screenshot().map_err(capabilities::Error::from)
    }
}

impl Input for NavigationContext {
    fn click(&mut self, point: Point720p) -> Result<(), capabilities::Error> {
        self.surface.click(point).map_err(|error| {
            debug!(?point, error = ?error, "点击游戏窗口失败");
            capabilities::Error::ExecutionFailed
        })?;
        // 保持生产输入的点击后等待与鼠标归位，避免悬停影响后续识别。
        thread::sleep(Duration::from_millis(50));
        self.move_mouse_to_safe_position()
    }

    fn press_key(&mut self, key: Key) -> Result<(), capabilities::Error> {
        self.surface.press_key(key).map_err(|error| {
            debug!(?key, error = ?error, "发送游戏按键失败");
            capabilities::Error::ExecutionFailed
        })
    }

    fn move_mouse_to_safe_position(&mut self) -> Result<(), capabilities::Error> {
        self.surface
            .move_mouse(Point720p { x: 640, y: 360 })
            .map_err(|error| {
                debug!(error = ?error, "移动游戏鼠标失败");
                capabilities::Error::ExecutionFailed
            })
    }
}

impl TemplateMatching for NavigationContext {
    fn find_template(
        &mut self,
        screenshot: &RgbaImage,
        target: &TemplateTarget,
    ) -> Result<Option<TemplateMatch>, capabilities::Error> {
        let matched = (|| -> anyhow::Result<vision::template::MatchResult> {
            vision::template::match_(
                &vision::ImageRegion::new(screenshot, target.roi.into())?,
                self.templates.get(target.template_name)?,
            )
        })()
        .map_err(|error| {
            debug!(template = target.template_name, roi = ?target.roi, error = ?error, "模板匹配失败");
            capabilities::Error::ExecutionFailed
        })?;
        Ok(
            (matched.score >= target.threshold).then_some(TemplateMatch {
                region: matched.region.into(),
                score: matched.score,
            }),
        )
    }
}

impl Clock for NavigationContext {
    fn sleep(&mut self, duration: Duration) {
        thread::sleep(duration);
    }
}
