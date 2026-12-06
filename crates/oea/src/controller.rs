//! 应用控制器（Tauri 托管状态）。
//!
//! 职责边界：
//! - **应用编排**：根据任务种类创建真实游戏工作者。
//!
//! 自动化任务的状态机与执行线程由 [`automation::Runtime`] 拥有。

use std::sync::{Arc, Mutex};

use oea_vision as vision;
use tauri::{AppHandle, Manager};
use tracing::{info, warn};

use crate::{
    automation::{self, archive_scan, game_environment},
    data::{AppData, archive},
    navigation::Navigator,
    settings,
    update::{self, Updater},
};

/// 应用控制器（Tauri 托管状态）。
pub struct Controller {
    /// 用户设置存储
    settings_store: Arc<settings::SettingsAccess>,
    /// 共享 OCR 引擎（跨会话复用模型）
    ocr: Arc<Mutex<vision::ocr::OcrEngine>>,
    /// 导航器（本游戏全部场景，跨线程共享只读）
    navigator: Arc<Navigator>,
    /// 全局唯一自动化任务运行时
    automation_runtime: Arc<automation::Runtime>,
    game_connection: Arc<game_environment::Connection>,
    /// 各领域的只读运行时数据，启动时统一加载
    app_data: Arc<AppData>,
    /// 串行决定任务启动、安装接管与退出。接管或退出后保持为 true。
    update_installing: Mutex<bool>,
}

impl Controller {
    /// 创建控制器。
    pub(crate) fn new(
        settings_store: Arc<settings::SettingsAccess>,
        ocr: Arc<Mutex<vision::ocr::OcrEngine>>,
        navigator: Arc<Navigator>,
        automation_runtime: Arc<automation::Runtime>,
        app_data: AppData,
    ) -> Self {
        Self {
            settings_store,
            ocr,
            navigator,
            automation_runtime,
            game_connection: Arc::default(),
            app_data: Arc::new(app_data),
            update_installing: Mutex::new(false),
        }
    }

    pub fn settings_access(&self) -> &settings::SettingsAccess {
        &self.settings_store
    }

    /// 获取当前用户设置的独立快照，供无需持锁的异步流程使用。
    pub fn settings_snapshot(&self) -> Result<settings::OeaSettings, settings::SettingsError> {
        Ok(self.settings_store.get()?.snapshot())
    }

    /// 仅用于原生提示和托盘，不创建可写的默认设置。
    pub fn ui_locale(&self) -> crate::locale::UiLocale {
        self.settings_snapshot()
            .map(|settings| settings.ui_locale)
            .unwrap_or_else(|_| settings::system_ui_locale())
    }

    /// 读取当前自动化状态，空闲状态包含最近一次运行的结束信息。
    pub fn automation_status(&self) -> automation::Status {
        self.automation_runtime.status()
    }

    pub(crate) fn game_connection(&self) -> &game_environment::Connection {
        &self.game_connection
    }

    pub(crate) fn refresh_game_connection(&self) {
        // 和启动共用交接锁，避免在任务绑定来源的同时改选窗口。
        let _handoff = self.update_installing.lock().unwrap();
        self.game_connection
            .refresh(self.automation_runtime.uses_game_source());
    }

    /// 前端需要的有序精简档案目录。
    pub fn archive_catalog(&self) -> &archive::Catalog {
        self.app_data.archives().catalog()
    }

    // ========== 启动 / 停止 / 退出 ==========

    /// 启动指定种类的自动化任务。
    pub(crate) fn start_automation(
        &self,
        request: automation::StartRequest,
    ) -> Result<(), settings::SettingsError> {
        let installing = self.update_installing.lock().unwrap();
        if *installing {
            warn!("正在安装更新，拒绝启动自动化任务");
            return Ok(());
        }
        self.start_automation_locked(request)
    }

    fn start_automation_locked(
        &self,
        request: automation::StartRequest,
    ) -> Result<(), settings::SettingsError> {
        let settings = self.settings_snapshot()?;
        match request {
            automation::StartRequest::ArchiveScan { worker_type } => self.automation_runtime.start(
                automation::TaskKind::ArchiveScan,
                matches!(worker_type, automation::WorkerType::Production),
                || match worker_type {
                    automation::WorkerType::Production => {
                        Box::new(self.archive_scan_worker(settings))
                    }
                    automation::WorkerType::Simulation => Box::new(
                        archive_scan::SimulationWorker::new(Arc::clone(&self.app_data)),
                    ),
                },
            ),
        }
        Ok(())
    }

    /// 与所有任务启动入口共用接管锁，避免检查空闲后又被热键启动任务。
    pub(crate) fn install_when_idle<T>(
        &self,
        install: impl FnOnce() -> Result<T, update::Error>,
    ) -> Result<T, update::Error> {
        {
            let mut installing = self.update_installing.lock().unwrap();
            if *installing || self.automation_status().is_active() {
                return Err(update::Error::new(update::error::Reason::Busy));
            }
            *installing = true;
        }
        let result = install();
        if result.is_err() {
            *self.update_installing.lock().unwrap() = false;
        }
        result
    }

    /// 请求停止当前自动化任务（原子置位，由任务内部轮询实现优雅停止）。
    pub fn stop_automation(&self) {
        self.automation_runtime.stop();
    }

    /// 档案扫描专属快捷入口，供托盘和引号热键维持现有切换行为。
    pub fn toggle_archive_scan(&self) {
        self.toggle_archive_scan_with_scope(false);
    }

    pub(crate) fn toggle_archive_scan_from_hotkey(&self, app_foreground: bool) -> bool {
        self.toggle_archive_scan_with_scope(!app_foreground)
    }

    fn toggle_archive_scan_with_scope(&self, requires_game_foreground: bool) -> bool {
        let installing = self.update_installing.lock().unwrap();
        if requires_game_foreground {
            let snapshot = self.game_connection.snapshot();
            if !snapshot.source().is_ok_and(|source| {
                source.window().is_foreground().unwrap_or(false)
                    && self
                        .game_connection
                        .validate(&snapshot, game_environment::ConnectionMode::Monitor)
                        .is_ok()
            }) {
                return false;
            }
        }
        if self.automation_status().is_active() {
            self.stop_automation();
        } else if !*installing
            && let Err(error) =
                self.start_automation_locked(automation::StartRequest::ArchiveScan {
                    worker_type: automation::WorkerType::Production,
                })
        {
            warn!(error = %error, "设置不可用，未启动档案扫描");
        }
        true
    }

    /// 退出程序：请求停止后退出 Tauri 应用。
    pub fn quit(&self, app_handle: &AppHandle) {
        let mut installing = self.update_installing.lock().unwrap();
        if *installing || app_handle.state::<Updater>().is_installing() {
            warn!("正在安装更新，拒绝退出");
            return;
        }
        // 与安装/任务启动共用交接锁，退出请求发出后也不再接受新的接管。
        *installing = true;
        self.automation_runtime.request_stop_for_shutdown();
        info!("收到退出请求，正在退出程序...");
        app_handle.exit(0);
    }

    fn archive_scan_worker(&self, settings: settings::OeaSettings) -> archive_scan::Worker {
        archive_scan::Worker::new(
            settings,
            Arc::clone(&self.ocr),
            Arc::clone(&self.navigator),
            Arc::clone(&self.app_data),
            Arc::clone(&self.game_connection),
            self.game_connection.snapshot(),
        )
    }
}
