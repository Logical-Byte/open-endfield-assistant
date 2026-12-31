use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, Ordering},
};

/// 占用从接受启动请求延续到画面释放。后台只持有弱引用，准备失败也会自动解除占用。
pub struct AutomationLease<S> {
    pub source: S,
    pub invalidated: Arc<AtomicBool>,
}

pub struct State<S> {
    pub source: Option<S>,
    missed_once: bool,
    lease: Weak<AtomicBool>,
}

impl<S> Default for State<S> {
    fn default() -> Self {
        Self {
            source: None,
            missed_once: false,
            lease: Weak::new(),
        }
    }
}

impl<S: Clone> State<S> {
    /// 处理快捷键或预览请求时，如果发现当前窗口已不符合条件，就让本轮任务停止使用它。
    /// 只有后台检查才会更新连接状态，并统计连续多少次未找到当前游戏窗口。
    pub fn validated(&self, matches: impl FnOnce(&S) -> bool) -> Option<&S> {
        let source = self.source.as_ref()?;
        if matches(source) {
            return Some(source);
        }
        if let Some(lease) = self.lease.upgrade() {
            lease.store(true, Ordering::Release);
        }
        None
    }

    pub fn acquire(&mut self) -> Option<AutomationLease<S>> {
        if self.lease.upgrade().is_some() {
            return None;
        }
        let source = self.source.clone()?;
        let invalidated = Arc::new(AtomicBool::new(false));
        self.lease = Arc::downgrade(&invalidated);
        Some(AutomationLease {
            source,
            invalidated,
        })
    }

    pub fn refresh(
        &mut self,
        observe: impl FnOnce(&S) -> Option<S>,
        discover: impl FnOnce() -> Option<S>,
    ) {
        if let Some(source) = &self.source {
            if let Some(current) = observe(source) {
                self.source = Some(current);
                self.missed_once = false;
                return;
            }
            if let Some(lease) = self.lease.upgrade() {
                lease.store(true, Ordering::Release);
                self.source = None;
                self.missed_once = false;
                return;
            }
            if !self.missed_once {
                self.missed_once = true;
                return;
            }
        }
        self.missed_once = false;
        if self.lease.upgrade().is_none() {
            self.source = discover();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_selection_survives_a_transient_miss() {
        let mut state = State::default();
        state.refresh(|_| None, || Some("cloud"));
        state.refresh(|_| None, || Some("desktop"));
        assert_eq!(state.source, Some("cloud"));
        state.refresh(|s| Some(*s), || Some("desktop"));
        state.refresh(|_| None, || Some("desktop"));
        assert_eq!(state.source, Some("cloud"));
        state.refresh(|_| None, || Some("desktop"));
        assert_eq!(state.source, Some("desktop"));
    }

    #[test]
    fn lost_source_stays_invalid_and_reserved_until_drop() {
        let mut state = State::default();
        state.refresh(|_| None, || Some("cloud"));
        let lease = state.acquire().unwrap();
        assert!(state.acquire().is_none());
        state.refresh(|_| None, || Some("desktop"));
        assert!(state.source.is_none());
        state.refresh(|s| Some(*s), || Some("cloud"));
        assert!(lease.invalidated.load(Ordering::Acquire));
        assert!(state.source.is_none());
        drop(lease);
        state.refresh(|_| None, || Some("desktop"));
        assert_eq!(state.acquire().unwrap().source, "desktop");
    }

    #[test]
    fn a_mismatch_between_refreshes_invalidates_only_the_active_lease() {
        let mut state = State::default();
        state.refresh(|_| None, || Some("cloud"));
        let lease = state.acquire().unwrap();
        assert!(state.validated(|_| false).is_none());
        state.refresh(|s| Some(*s), || Some("desktop"));
        assert!(lease.invalidated.load(Ordering::Acquire));
        drop(lease);
        let next = state.acquire().unwrap();
        assert!(!next.invalidated.load(Ordering::Acquire));
    }
}
