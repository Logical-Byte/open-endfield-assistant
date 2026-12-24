use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, Ordering},
};

/// 占用从接受启动请求延续到画面释放，也用于用户主动调整窗口时阻止并发操作。
/// 后台只持有弱引用，准备失败也会自动解除占用。
pub struct AutomationLease<S> {
    pub source: S,
    pub invalidated: Arc<AtomicBool>,
}

pub struct Entry<S> {
    pub id: u32,
    pub source: S,
    missed_once: bool,
}

pub struct State<S> {
    pub entries: Vec<Entry<S>>,
    pub selected: Option<u32>,
    pub revision: u32,
    next_id: u32,
    lease: Weak<AtomicBool>,
}

impl<S> Default for State<S> {
    fn default() -> Self {
        Self {
            entries: vec![],
            selected: None,
            revision: 0,
            next_id: 1,
            lease: Weak::new(),
        }
    }
}

impl<S: Clone + PartialEq> State<S> {
    pub fn occupied(&self) -> bool {
        self.lease.upgrade().is_some()
    }

    pub fn select(&mut self, id: u32) {
        if !self.occupied() && self.selected != Some(id) && self.source(id).is_some() {
            self.selected = Some(id);
            self.revision += 1;
        }
    }

    pub fn source(&self, id: u32) -> Option<&S> {
        self.entries.iter().find(|e| e.id == id).map(|e| &e.source)
    }

    pub fn validated(&self, matches: impl FnOnce(&S) -> bool) -> Option<&S> {
        let source = self.source(self.selected?)?;
        if matches(source) {
            return Some(source);
        }
        if let Some(lease) = self.lease.upgrade() {
            lease.store(true, Ordering::Release);
        }
        None
    }

    pub fn acquire(&mut self) -> Option<AutomationLease<S>> {
        let id = self.selected?;
        self.acquire_source(id)
    }

    pub fn acquire_source(&mut self, id: u32) -> Option<AutomationLease<S>> {
        if self.occupied() {
            return None;
        }
        let source = self.source(id)?.clone();
        let invalidated = Arc::new(AtomicBool::new(false));
        self.lease = Arc::downgrade(&invalidated);
        Some(AutomationLease {
            source,
            invalidated,
        })
    }

    pub fn refresh(&mut self, mut found: Vec<S>, same: impl Fn(&S, &S) -> bool) {
        let mut changed = false;
        let lease = self.lease.upgrade();
        // 按已有顺序更新，避免前台窗口变化引起列表重排。
        self.entries.retain_mut(|entry| {
            if let Some(i) = found.iter().position(|s| same(&entry.source, s)) {
                let next = found.remove(i);
                changed |= entry.source != next;
                entry.source = next;
                entry.missed_once = false;
                return true;
            }
            if self.selected == Some(entry.id)
                && let Some(active) = &lease
            {
                active.store(true, Ordering::Release);
            }
            if !entry.missed_once {
                entry.missed_once = true;
                return true;
            }
            if self.selected == Some(entry.id) {
                self.selected = None;
            }
            changed = true;
            false
        });
        for source in found {
            self.entries.push(Entry {
                id: self.next_id,
                source,
                missed_once: false,
            });
            self.next_id += 1;
            changed = true;
        }
        if lease.is_none()
            && self.selected.is_none()
            && let [only] = self.entries.as_slice()
            && !only.missed_once
        {
            self.selected = Some(only.id);
            changed = true;
        }
        if changed {
            self.revision += 1;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_complete_round_never_selects_the_first_of_many() {
        let mut state = State::default();
        state.refresh(vec!["A", "B"], PartialEq::eq);
        assert!(state.acquire().is_none());
        let id = state.entries[1].id;
        state.select(id);
        state.refresh(vec!["B", "A"], PartialEq::eq);
        assert_eq!(state.entries[1].id, id);
        assert_eq!(state.acquire().unwrap().source, "B");
    }

    #[test]
    fn idle_selection_survives_a_transient_miss() {
        let mut state = State::default();
        state.refresh(vec!["cloud"], PartialEq::eq);
        let id = state.selected.unwrap();
        state.refresh(vec!["desktop"], PartialEq::eq);
        assert_eq!(state.selected, Some(id));
        state.refresh(vec!["cloud", "desktop"], PartialEq::eq);
        state.refresh(vec!["desktop"], PartialEq::eq);
        assert_eq!(state.selected, Some(id));
        state.refresh(vec!["desktop"], PartialEq::eq);
        state.select(id);
        assert_eq!(state.acquire().unwrap().source, "desktop");
    }
    #[test]
    fn automatic_selection_waits_for_the_remaining_window_to_reappear() {
        let mut state = State::default();
        state.refresh(vec!["A"], PartialEq::eq);
        state.refresh(vec!["B"], PartialEq::eq);
        // A 连续两轮未出现，B 也在本轮消失，但仍暂时保留在列表里。
        state.refresh(vec![], PartialEq::eq);
        assert!(state.selected.is_none());

        state.refresh(vec!["B"], PartialEq::eq);
        assert_eq!(state.acquire().unwrap().source, "B");
    }

    #[test]
    fn lost_source_stays_invalid_and_reserved_until_drop() {
        let mut state = State::default();
        state.refresh(vec!["cloud"], PartialEq::eq);
        let lease = state.acquire().unwrap();
        assert!(state.acquire().is_none());
        state.refresh(vec!["desktop"], PartialEq::eq);
        assert!(lease.invalidated.load(Ordering::Acquire));
        state.refresh(vec!["desktop"], PartialEq::eq);
        state.select(state.entries[0].id);
        assert!(state.selected.is_none());
        drop(lease);
        state.refresh(vec!["desktop"], PartialEq::eq);
        assert_eq!(state.acquire().unwrap().source, "desktop");
    }
    #[test]
    fn a_mismatch_between_refreshes_invalidates_only_the_active_lease() {
        let mut state = State::default();
        state.refresh(vec!["cloud"], PartialEq::eq);
        let lease = state.acquire().unwrap();
        assert!(state.validated(|_| false).is_none());
        assert!(lease.invalidated.load(Ordering::Acquire));
        drop(lease);
        assert!(!state.acquire().unwrap().invalidated.load(Ordering::Acquire));
    }

    #[test]
    fn a_manual_resize_can_reserve_an_unselected_source() {
        let mut state = State::default();
        state.refresh(vec!["A", "B"], PartialEq::eq);
        let previewed = state.entries[1].id;
        let lease = state.acquire_source(previewed).unwrap();
        assert_eq!(lease.source, "B");
        assert!(state.acquire_source(state.entries[0].id).is_none());
        drop(lease);
        assert!(state.acquire_source(state.entries[0].id).is_some());
    }
}
