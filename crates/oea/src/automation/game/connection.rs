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
#[serde(tag = "state", rename_all = "camelCase")]
#[ts(export, export_to = "monitor/")]
pub enum ConnectionStatus {
    Disconnected,
    Connected {
        title: String,
        #[serde(rename = "sourceKind")]
        source_kind: SourceKind,
    },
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
        match &self.state.lock().unwrap().source {
            None => ConnectionStatus::Disconnected,
            Some(source) => ConnectionStatus::Connected {
                title: source.title.clone(),
                source_kind: source.kind,
            },
        }
    }

    pub(crate) fn refresh(&self) {
        self.state
            .lock()
            .unwrap()
            .refresh(Source::observe, window::discover);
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

    pub(crate) fn monitor(&self) -> Result<Box<dyn Surface>, Error> {
        let source = self
            .state
            .lock()
            .unwrap()
            .validated(Source::matches)
            .cloned()
            .ok_or(Error::WindowUnavailable)?;
        source.connect(ConnectionMode::Monitor, None)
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
        assert!(matches!(game.monitor(), Err(Error::WindowUnavailable)));
    }
}
