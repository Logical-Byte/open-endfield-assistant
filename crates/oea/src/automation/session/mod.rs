//! 游戏会话。
//!
//! 实现工作流所需的游戏操作能力，并封装游戏画面、输入与识别资源。

mod capability_impls;

use std::sync::{Arc, Mutex};

use oea_vision as vision;
use tracing::info;

use crate::automation::{
    StopToken, capabilities, game_environment, is_stop_requested,
    surface::{self, GameSurface},
    template_loader::TemplateLoader,
};

pub struct Session {
    /// 游戏画面与输入，封装具体平台的截图与点击实现。
    surface: Box<dyn GameSurface>,
    /// 共享 OCR 引擎（跨会话复用模型加载）
    ocr: Arc<Mutex<vision::ocr::OcrEngine>>,
    /// 模板加载器（懒加载 + 缓存）
    templates: TemplateLoader,
    /// 停止令牌
    stop: StopToken,
}

impl Session {
    /// 连接游戏窗口并创建会话。
    pub fn connect(
        ocr: &Arc<Mutex<vision::ocr::OcrEngine>>,
        templates: TemplateLoader,
        stop: StopToken,
    ) -> Result<Self, capabilities::Error> {
        let surface = surface::connect(game_environment::Requirements::default())?;
        info!("游戏分辨率: {}", surface.resolution());

        Ok(Self {
            surface,
            ocr: Arc::clone(ocr),
            templates,
            stop,
        })
    }

    /// 让游戏进入可以接受输入的状态。失败不阻断任务，由调用方决定是否继续。
    pub(crate) fn activate(&mut self) -> anyhow::Result<()> {
        self.surface.activate()
    }

    // ========== 停止 ==========

    /// 检查停止信号，由工作流出口将 `StoppedByUser` 转换为正常终态。
    pub(super) fn check_stop(&self) -> Result<(), capabilities::Error> {
        if is_stop_requested(&self.stop) {
            Err(capabilities::Error::StoppedByUser)
        } else {
            Ok(())
        }
    }
}
