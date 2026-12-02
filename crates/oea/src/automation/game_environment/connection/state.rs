#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum State<S> {
    Disconnected,
    Connected(S),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Snapshot<S> {
    pub(crate) state: State<S>,
    pub(crate) revision: u32,
}

pub(super) struct Cache<S> {
    snapshot: Snapshot<S>,
    missed_once: bool,
}

impl<S> Default for Cache<S> {
    fn default() -> Self {
        Self {
            snapshot: Snapshot {
                state: State::Disconnected,
                revision: 0,
            },
            missed_once: false,
        }
    }
}

impl<S: Clone> Cache<S> {
    pub(super) fn snapshot(&self) -> Snapshot<S> {
        self.snapshot.clone()
    }

    pub(super) fn validate(
        &mut self,
        revision: u32,
        invalidate_on_miss: bool,
        matches: impl FnOnce(&S) -> bool,
    ) -> bool {
        if self.snapshot.revision != revision {
            return false;
        }
        let State::Connected(source) = &self.snapshot.state else {
            return false;
        };
        if matches(source) {
            return true;
        }
        if invalidate_on_miss {
            self.disconnect();
        }
        false
    }

    pub(super) fn refresh(
        &mut self,
        task_active: bool,
        observe: impl FnOnce(&S) -> Option<S>,
        discover: impl FnOnce() -> Option<S>,
    ) {
        if let State::Connected(source) = &self.snapshot.state {
            if let Some(source) = observe(source) {
                self.snapshot.state = State::Connected(source);
                self.missed_once = false;
                return;
            }
            if !task_active && !self.missed_once {
                self.missed_once = true;
                return;
            }
            self.disconnect();
        }
        if !task_active && let Some(source) = discover() {
            self.snapshot.state = State::Connected(source);
            self.snapshot.revision = self.snapshot.revision.wrapping_add(1);
        }
    }

    fn disconnect(&mut self) {
        self.snapshot.state = State::Disconnected;
        self.snapshot.revision = self.snapshot.revision.wrapping_add(1);
        self.missed_once = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_current_source_until_two_consecutive_misses() {
        let mut cache = Cache::default();
        cache.refresh(false, |_| None, || Some("cloud"));
        let original = cache.snapshot();

        let no_discovery = || panic!("当前来源仍应保留");
        cache.refresh(false, |_| Some("cloud"), no_discovery);
        cache.refresh(false, |_| None, no_discovery);
        assert_eq!(cache.snapshot(), original);
        cache.refresh(false, |_| Some("cloud"), no_discovery);
        cache.refresh(false, |_| None, no_discovery);
        assert_eq!(cache.snapshot(), original);

        cache.refresh(false, |_| None, || Some("desktop"));
        assert_eq!(cache.snapshot().state, State::Connected("desktop"));
        assert_ne!(cache.snapshot().revision, original.revision);
    }

    #[test]
    fn invalidation_blocks_replacement_until_task_exits() {
        let mut cache = Cache::default();
        cache.refresh(false, |_| None, || Some("cloud"));
        let old = cache.snapshot().revision;
        assert!(!cache.validate(old, true, |_| false));

        cache.refresh(true, |_| None, || panic!("任务运行期间不能改选"));
        assert_eq!(cache.snapshot().state, State::Disconnected);

        cache.refresh(false, |_| None, || Some("desktop"));
        assert!(!cache.validate(old, true, |_| panic!("旧连接不能核验新窗口")));
        assert_eq!(cache.snapshot().state, State::Connected("desktop"));
    }

    #[test]
    fn running_task_loses_its_source_without_switching_windows() {
        let mut cache = Cache::default();
        cache.refresh(false, |_| None, || Some("cloud"));
        let old = cache.snapshot().revision;
        cache.refresh(true, |_| None, || panic!("任务运行期间不能改选"));
        assert!(!cache.validate(old, true, |_| true));
        assert_eq!(cache.snapshot().state, State::Disconnected);
    }

    #[test]
    fn preview_rejects_an_unusable_source_without_clearing_the_connection() {
        let mut cache = Cache::default();
        cache.refresh(false, |_| None, || Some("cloud"));
        let original = cache.snapshot();
        assert!(!cache.validate(original.revision, false, |_| false));
        assert_eq!(cache.snapshot(), original);
    }
}
