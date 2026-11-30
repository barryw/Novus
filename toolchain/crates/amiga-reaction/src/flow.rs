//! Section switching with close priority and rollback after failed entry.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Result of processing one pending section switch or close request.
pub enum Step {
    /// No request is pending or no section is active.
    Stay,
    /// Active section is still busy; request remains pending.
    Wait,
    /// Active section vetoed the request.
    Cancelled,
    /// New section became active.
    Changed,
    /// Close request completed; no section remains active.
    Closed,
    /// Entering the new section failed; previous section was retried.
    /// [`Flow::active`] is `None` if that retry also failed.
    Failed,
}

/// Application callbacks used by [`Flow`] to switch UI sections.
///
/// `enter` may fail after allocating resources. `cleanup` releases resources
/// from that failed entry. `leave` may veto a switch or close.
pub trait Sections {
    /// Reports whether the active section can be left now.
    fn ready(&self, active: usize) -> bool;
    /// Leaves the active section; `next = None` means close.
    fn leave(&mut self, active: usize, next: Option<usize>) -> bool;
    /// Enters `target`, returning whether it became usable.
    fn enter(&mut self, target: usize) -> bool;
    /// Cleans up resources from a failed `enter` call.
    fn cleanup(&mut self, target: usize);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pending {
    Section(usize),
    Close,
}

/// Tracks active section and pending section or close request.
///
/// Close has priority over section changes. A failed section entry triggers
/// cleanup and an attempt to restore the previous section.
pub struct Flow {
    active: Option<usize>,
    pending: Option<Pending>,
    count: usize,
}

impl Flow {
    /// Enters `first` of `count` sections and starts the flow.
    ///
    /// Calls `cleanup(first)` and returns `None` if initial entry fails.
    pub fn start(first: usize, count: usize, sections: &mut impl Sections) -> Option<Self> {
        if first >= count || !sections.enter(first) {
            if first < count {
                sections.cleanup(first);
            }
            return None;
        }
        Some(Self { active: Some(first), pending: None, count })
    }

    /// Current section index, or `None` after a completed close or failed restore.
    pub fn active(&self) -> Option<usize> {
        self.active
    }

    /// Whether a switch or close request awaits [`Self::step`].
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Requests another section, ignoring out-of-range targets.
    ///
    /// An existing close request cannot be replaced by a section request.
    pub fn request_section(&mut self, target: usize) {
        if target < self.count && self.pending != Some(Pending::Close) {
            self.pending = (self.active != Some(target)).then_some(Pending::Section(target));
        }
    }

    /// Requests close, replacing any pending section change.
    pub fn request_close(&mut self) {
        self.pending = Some(Pending::Close);
    }

    /// Processes one pending request using `sections` callbacks.
    ///
    /// Returns [`Step::Wait`] without clearing the request when the active
    /// section is busy. A veto returns [`Step::Cancelled`]; failed entry
    /// returns [`Step::Failed`] after cleanup and restore attempt.
    pub fn step(&mut self, sections: &mut impl Sections) -> Step {
        let (Some(previous), Some(target)) = (self.active, self.pending) else {
            return Step::Stay;
        };
        if !sections.ready(previous) {
            return Step::Wait;
        }
        self.pending = None;
        let next = match target { Pending::Section(next) => Some(next), Pending::Close => None };
        if !sections.leave(previous, next) {
            return Step::Cancelled;
        }
        self.active = None;
        let Pending::Section(next) = target else {
            return Step::Closed;
        };
        if sections.enter(next) {
            self.active = Some(next);
            return Step::Changed;
        }
        sections.cleanup(next);
        if sections.enter(previous) {
            self.active = Some(previous);
        } else {
            sections.cleanup(previous);
        }
        Step::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Stub {
        ready: bool,
        leave: bool,
        fail: Option<usize>,
        cleaned: Option<usize>,
        next: Option<Option<usize>>,
    }

    impl Sections for Stub {
        fn ready(&self, _: usize) -> bool { self.ready }
        fn leave(&mut self, _: usize, next: Option<usize>) -> bool { self.next = Some(next); self.leave }
        fn enter(&mut self, target: usize) -> bool { self.fail != Some(target) }
        fn cleanup(&mut self, target: usize) { self.cleaned = Some(target); }
    }

    #[test]
    fn waits_for_work_and_prioritizes_close() {
        let mut sections = Stub { ready: false, leave: true, fail: None, cleaned: None, next: None };
        let mut flow = Flow::start(0, 2, &mut sections).unwrap();
        flow.request_section(1);
        assert_eq!(flow.step(&mut sections), Step::Wait);
        sections.ready = true;
        flow.request_close();
        flow.request_section(1);
        assert_eq!(flow.step(&mut sections), Step::Closed);
        assert_eq!(flow.active(), None);
        assert_eq!(sections.next, Some(None));
    }

    #[test]
    fn veto_and_failed_entry_keep_or_restore_section() {
        let mut sections = Stub { ready: true, leave: false, fail: None, cleaned: None, next: None };
        let mut flow = Flow::start(0, 2, &mut sections).unwrap();
        flow.request_section(1);
        assert_eq!(flow.step(&mut sections), Step::Cancelled);
        assert_eq!(flow.active(), Some(0));
        assert_eq!(sections.next, Some(Some(1)));
        sections.leave = true;
        sections.fail = Some(1);
        flow.request_section(1);
        assert_eq!(flow.step(&mut sections), Step::Failed);
        assert_eq!(sections.cleaned, Some(1));
        assert_eq!(flow.active(), Some(0));
    }

    #[test]
    fn failed_restore_cleans_both_sections_and_leaves_no_active_section() {
        struct FailAfterStart { enters: usize, cleanups: usize }
        impl Sections for FailAfterStart {
            fn ready(&self, _: usize) -> bool { true }
            fn leave(&mut self, _: usize, _: Option<usize>) -> bool { true }
            fn enter(&mut self, _: usize) -> bool {
                self.enters += 1;
                self.enters == 1
            }
            fn cleanup(&mut self, _: usize) { self.cleanups += 1; }
        }
        let mut sections = FailAfterStart { enters: 0, cleanups: 0 };
        let mut flow = Flow::start(0, 2, &mut sections).unwrap();
        flow.request_section(1);
        assert_eq!(flow.step(&mut sections), Step::Failed);
        assert_eq!(flow.active(), None);
        assert_eq!(sections.enters, 3);
        assert_eq!(sections.cleanups, 2);
    }
}
