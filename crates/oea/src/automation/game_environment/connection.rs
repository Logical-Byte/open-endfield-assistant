//! 当前选中的游戏来源与后台刷新规则。

mod state;

use std::sync::Mutex;

use oea_window::Window;
use serde::Serialize;
use tracing::debug;
use ts_rs::TS;

use super::{ConnectionMode, Error};

pub(crate) use state::State as ConnectionState;
pub(crate) type ConnectionSnapshot = state::Snapshot<WindowSource>;

#[derive(Clone)]
pub(crate) enum WindowSource {
    Desktop { window: Window, title: String },
    BrowserCloud { window: Window, title: String },
}

impl WindowSource {
    fn new(kind: SourceKind, window: Window, title: String) -> Self {
        match kind {
            SourceKind::Desktop => Self::Desktop { window, title },
            SourceKind::BrowserCloud => Self::BrowserCloud { window, title },
        }
    }

    pub(super) fn kind(&self) -> SourceKind {
        match self {
            Self::Desktop { .. } => SourceKind::Desktop,
            Self::BrowserCloud { .. } => SourceKind::BrowserCloud,
        }
    }

    pub(crate) fn window(&self) -> Window {
        match self {
            Self::Desktop { window, .. } | Self::BrowserCloud { window, .. } => *window,
        }
    }

    fn title(&self) -> &str {
        match self {
            Self::Desktop { title, .. } | Self::BrowserCloud { title, .. } => title,
        }
    }

    fn matching_title(&self) -> Option<String> {
        self.window().matching_title(self.kind().window_query())
    }

    fn observe(&self) -> Option<Self> {
        let title = self.matching_title()?;
        Some(Self::new(self.kind(), self.window(), title))
    }
}

#[derive(Serialize, TS)]
#[serde(tag = "state", rename_all = "camelCase")]
#[ts(export, export_to = "monitor/")]
pub enum ConnectionStatus {
    Disconnected,
    Connected {
        title: String,
        #[serde(rename = "sourceKind")]
        source_kind: SourceKind,
        revision: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "monitor/")]
pub enum SourceKind {
    Desktop,
    BrowserCloud,
}

impl ConnectionSnapshot {
    pub(crate) fn source(&self) -> Result<&WindowSource, Error> {
        match &self.state {
            ConnectionState::Connected(source) => Ok(source),
            ConnectionState::Disconnected => Err(Error::WindowUnavailable),
        }
    }

    pub(crate) fn status(&self) -> ConnectionStatus {
        let Ok(source) = self.source() else {
            return ConnectionStatus::Disconnected;
        };
        ConnectionStatus::Connected {
            title: source.title().into(),
            source_kind: source.kind(),
            revision: self.revision,
        }
    }
}

#[derive(Default)]
pub(crate) struct Connection {
    cache: Mutex<state::Cache<WindowSource>>,
}

impl Connection {
    pub(crate) fn snapshot(&self) -> ConnectionSnapshot {
        self.cache.lock().unwrap().snapshot()
    }

    pub(crate) fn refresh(&self, task_active: bool) {
        self.cache
            .lock()
            .unwrap()
            .refresh(task_active, WindowSource::observe, discover);
    }

    /// 复核调用方持有的连接。任务确认来源失效时，立即清除对应的缓存。
    pub(crate) fn validate(
        &self,
        snapshot: &ConnectionSnapshot,
        mode: ConnectionMode,
    ) -> Result<(), Error> {
        snapshot.source()?;
        self.cache
            .lock()
            .unwrap()
            .validate(
                snapshot.revision,
                mode == ConnectionMode::Automation,
                |source| source.matching_title().is_some(),
            )
            .then_some(())
            .ok_or(Error::WindowConnectionLost)
    }
}

pub(super) fn discover() -> Option<WindowSource> {
    SourceKind::ALL.into_iter().find_map(|kind| {
        let query = kind.window_query();
        let window = oea_window::search(query)
            .inspect_err(|error| debug!(?kind, ?error, "定位游戏窗口失败"))
            .ok()??;
        let title = window.matching_title(query)?;
        Some(WindowSource::new(kind, window, title))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_task_cannot_start_without_a_selected_source() {
        let connection = Connection::default();
        assert!(matches!(
            connection.validate(&connection.snapshot(), ConnectionMode::Automation),
            Err(Error::WindowUnavailable)
        ));
    }
}
