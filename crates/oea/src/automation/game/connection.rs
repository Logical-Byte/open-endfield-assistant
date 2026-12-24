//! 同一应用内的监控和真实任务共享来源，窗口准备在释放状态锁后执行。
mod state;

use serde::Serialize;
use std::sync::Mutex;
use ts_rs::TS;

use super::{
    ConnectionMode, Error, Surface,
    window::{self, Source},
};
use state::State;

pub(crate) type AutomationLease = state::AutomationLease<Source>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "monitor/")]
pub struct ConnectionStatus {
    sources: Vec<GameSource>,
    selected: Option<u32>,
    revision: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "monitor/")]
pub struct GameSource {
    id: u32,
    kind: SourceKind,
    title: String,
}

impl State<Source> {
    fn status(&self) -> ConnectionStatus {
        ConnectionStatus {
            sources: self
                .entries
                .iter()
                .map(|entry| GameSource {
                    id: entry.id,
                    kind: entry.source.kind,
                    title: entry.source.title.clone(),
                })
                .collect(),
            selected: self.selected,
            revision: self.revision,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "monitor/")]
pub enum SourceKind {
    Desktop,
    BrowserCloud,
}

#[derive(Default)]
pub(crate) struct ConnectionManager {
    state: Mutex<State<Source>>,
}

impl ConnectionManager {
    pub(crate) fn status(&self) -> ConnectionStatus {
        self.state.lock().unwrap().status()
    }

    pub(crate) fn select(&self, id: u32) -> ConnectionStatus {
        let mut state = self.state.lock().unwrap();
        state.select(id);
        state.status()
    }

    pub(crate) fn refresh(&self) {
        // 枚举失败时保留上一轮结果，避免将查询错误当成窗口关闭。
        match window::discover_all() {
            Ok(sources) => self
                .state
                .lock()
                .unwrap()
                .refresh(sources, Source::same_window),
            Err(error) => tracing::debug!(?error, "枚举游戏窗口失败"),
        }
    }

    pub(crate) fn is_foreground(&self) -> bool {
        self.state
            .lock()
            .unwrap()
            .validated(Source::matches)
            .is_some_and(Source::is_foreground)
    }

    pub(crate) fn acquire(&self, require_foreground: bool) -> Result<AutomationLease, Error> {
        let mut state = self.state.lock().unwrap();
        let source = state
            .validated(Source::matches)
            .ok_or(Error::WindowUnavailable)?;
        if require_foreground && !source.is_foreground() {
            return Err(Error::WindowUnavailable);
        }
        state.acquire().ok_or(Error::WindowUnavailable)
    }

    pub(crate) fn monitor(&self, id: u32) -> Result<Box<dyn Surface>, Error> {
        let source = {
            let state = self.state.lock().unwrap();
            if state.selected == Some(id) {
                state.validated(Source::matches)
            } else if state.occupied() {
                None
            } else {
                state.source(id)
            }
            .cloned()
            .ok_or(Error::WindowUnavailable)?
        };
        source.connect(ConnectionMode::Monitor, None)
    }

    /// 按用户请求把指定游戏来源调整为 1280×720。
    ///
    /// 与自动化任务共用来源占用与窗口准备流程，任务占用来源时拒绝调整。
    pub(crate) fn resize_720p(&self, id: u32) -> Result<(), Error> {
        let lease = {
            let mut state = self.state.lock().unwrap();
            let target_valid = if state.selected == Some(id) {
                state.validated(Source::matches).is_some()
            } else {
                state.source(id).is_some_and(Source::matches)
            };
            if !target_valid {
                return Err(Error::WindowUnavailable);
            }
            state.acquire_source(id).ok_or(Error::WindowUnavailable)?
        };
        lease.connect().map(|_| ())
    }
}

impl AutomationLease {
    pub(crate) fn connect(self) -> Result<Box<dyn Surface>, Error> {
        self.source
            .connect(ConnectionMode::Automation, Some(self.invalidated))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disconnected_rejects_both_scan_and_preview() {
        let game = ConnectionManager::default();
        assert!(matches!(game.acquire(false), Err(Error::WindowUnavailable)));
        assert!(matches!(game.monitor(1), Err(Error::WindowUnavailable)));
        assert!(matches!(game.resize_720p(1), Err(Error::WindowUnavailable)));
    }
}
