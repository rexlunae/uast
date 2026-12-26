use crate::{ProgressPhase, ProgressSink};

/// A piece of work in flight: reports its end to the sink when it drops.
#[must_use = "a task ends when the guard drops"]
pub struct TaskGuard<'a> {
    sink: &'a dyn ProgressSink,
    phase: ProgressPhase,
    label: String,
    open: bool,
}

impl<'a> TaskGuard<'a> {
    /// A guard for the task `label` in `phase`, open from now.
    ///
    /// The sink is told the task ended when the guard is dropped or
    /// [`TaskGuard::finish`] is called, whichever comes first, exactly once.
    pub fn new(sink: &'a dyn ProgressSink, phase: ProgressPhase, label: impl Into<String>) -> Self {
        Self {
            sink,
            phase,
            label: label.into(),
            open: true,
        }
    }

    /// The phase the task belongs to.
    pub fn phase(&self) -> ProgressPhase {
        self.phase
    }

    /// The task's label.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// End the task now, telling the sink once.
    pub fn finish(mut self) {
        self.close();
    }

    fn close(&mut self) {
        if self.open {
            self.open = false;
            self.sink.task_end(self.phase, &self.label);
        }
    }
}

impl Drop for TaskGuard<'_> {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::TaskGuard;
    use crate::{ProgressMark, ProgressPhase, ProgressSink};
    use std::sync::Mutex;
    use std::time::Duration;

    #[derive(Default)]
    struct Capture {
        events: Mutex<Vec<String>>,
    }

    impl ProgressSink for Capture {
        fn phase_start(&self, _phase: ProgressPhase, _detail: &str) {}

        fn task_start(&self, phase: ProgressPhase, label: &str) -> TaskGuard<'_> {
            self.events
                .lock()
                .unwrap()
                .push(format!("start {phase} {label}"));
            TaskGuard::new(self, phase, label)
        }

        fn task_end(&self, phase: ProgressPhase, label: &str) {
            self.events
                .lock()
                .unwrap()
                .push(format!("end {phase} {label}"));
        }

        fn outcome(
            &self,
            _mark: ProgressMark,
            _label: &str,
            _elapsed: Option<Duration>,
            _detail: &str,
        ) {
        }
    }

    #[test]
    fn dropping_the_guard_ends_the_task_once() {
        let capture = Capture::default();
        let guard = capture.task_start(ProgressPhase::Translate, "unit");
        assert_eq!(guard.phase(), ProgressPhase::Translate);
        assert_eq!(guard.label(), "unit");
        drop(guard);
        assert_eq!(
            *capture.events.lock().unwrap(),
            ["start translate unit", "end translate unit"]
        );
    }

    #[test]
    fn finish_ends_the_task_once_and_drop_does_not_repeat_it() {
        let capture = Capture::default();
        let guard = capture.task_start(ProgressPhase::Build, "graph");
        guard.finish();
        assert_eq!(
            *capture.events.lock().unwrap(),
            ["start build graph", "end build graph"]
        );
    }

    #[test]
    fn a_guard_can_cross_threads() {
        fn assert_send<T: Send>() {}
        assert_send::<TaskGuard<'_>>();
    }
}
