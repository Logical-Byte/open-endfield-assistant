//! 游戏会话。
//!
//! 实现工作流所需的游戏操作能力，并持有游戏画面与识别资源。

mod capability_impls;

use std::sync::{Arc, Mutex};

use oea_vision as vision;

use crate::automation::{
    StopToken, capabilities,
    game::{AutomationLease, Surface},
    is_stop_requested,
    template_loader::TemplateLoader,
};

pub struct Session {
    surface: Box<dyn Surface>,
    /// 共享 OCR 引擎（跨会话复用模型加载）
    ocr: Arc<Mutex<vision::ocr::OcrEngine>>,
    /// 模板加载器（懒加载 + 缓存）
    templates: TemplateLoader,
    /// 停止令牌
    stop: StopToken,
}

impl Session {
    /// 连接游戏画面并创建会话。
    pub(crate) fn connect(
        lease: AutomationLease,
        ocr: &Arc<Mutex<vision::ocr::OcrEngine>>,
        templates: TemplateLoader,
        stop: StopToken,
    ) -> Result<Self, capabilities::Error> {
        let surface = lease.connect()?;

        Ok(Self {
            surface,
            ocr: Arc::clone(ocr),
            templates,
            stop,
        })
    }

    pub(crate) fn activate(&mut self) -> Result<(), capabilities::Error> {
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
