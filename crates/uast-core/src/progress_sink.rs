use crate::{ProgressMark, ProgressPhase, TaskGuard};
use std::time::Duration;

/// Where progress goes: one trait for build loaders, frontends and the
/// pipeline that drives them.
///
/// A library never prints progress itself; it reports through the sink the
/// caller gave it, and the caller renders the calls to its terminal or log.
/// Every method may be called from any thread.
pub trait ProgressSink: Send + Sync {
    /// A phase of the run opened.
    fn phase_start(&self, phase: ProgressPhase, detail: &str);

    /// Start a piece of work that may run long. The returned guard reports
    /// the task ended when it drops.
    fn task_start(&self, phase: ProgressPhase, label: &str) -> TaskGuard<'_>;

    /// A task started by [`ProgressSink::task_start`] ended.
    fn task_end(&self, phase: ProgressPhase, label: &str) {
        let _ = (phase, label);
    }

    /// How many units of work the current phase could start now but has not.
    fn ready(&self, count: u64) {
        let _ = count;
    }

    /// One piece of work ended.
    fn outcome(&self, mark: ProgressMark, label: &str, elapsed: Option<Duration>, detail: &str) {
        let _ = (mark, label, elapsed, detail);
    }

    /// Something left out, refused or failed that the run goes on without.
    fn warn(&self, message: &str) {
        let _ = message;
    }
}

#[cfg(test)]
mod tests {
    use super::ProgressSink;
    use crate::{NullProgress, ProgressMark, ProgressPhase, TaskGuard};
    use std::sync::Mutex;
    use std::time::Duration;

    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        Phase(ProgressPhase, String),
        TaskStart(ProgressPhase, String),
        TaskEnd(ProgressPhase, String),
        Ready(u64),
        Outcome(ProgressMark, String, Option<Duration>, String),
        Warn(String),
    }

    #[derive(Default)]
    struct Capture {
        events: Mutex<Vec<Event>>,
    }

    impl ProgressSink for Capture {
        fn phase_start(&self, phase: ProgressPhase, detail: &str) {
            self.events
                .lock()
                .unwrap()
                .push(Event::Phase(phase, detail.to_owned()));
        }

        fn task_start(&self, phase: ProgressPhase, label: &str) -> TaskGuard<'_> {
            self.events
                .lock()
                .unwrap()
                .push(Event::TaskStart(phase, label.to_owned()));
            TaskGuard::new(self, phase, label)
        }

        fn task_end(&self, phase: ProgressPhase, label: &str) {
            self.events
                .lock()
                .unwrap()
                .push(Event::TaskEnd(phase, label.to_owned()));
        }

        fn ready(&self, count: u64) {
            self.events.lock().unwrap().push(Event::Ready(count));
        }

        fn outcome(
            &self,
            mark: ProgressMark,
            label: &str,
            elapsed: Option<Duration>,
            detail: &str,
        ) {
            self.events.lock().unwrap().push(Event::Outcome(
                mark,
                label.to_owned(),
                elapsed,
                detail.to_owned(),
            ));
        }

        fn warn(&self, message: &str) {
            self.events
                .lock()
                .unwrap()
                .push(Event::Warn(message.to_owned()));
        }
    }

    #[test]
    fn a_sink_can_be_used_as_a_trait_object_from_any_thread() {
        fn report(sink: &dyn ProgressSink) {
            sink.phase_start(ProgressPhase::Build, "read build");
            sink.ready(3);
            {
                let _task = sink.task_start(ProgressPhase::Build, "target");
            }
            sink.outcome(
                ProgressMark::Done,
                "//:app",
                Some(Duration::from_millis(5)),
                "1 target",
            );
            sink.warn("not translated for other/arch");
        }

        let capture = Capture::default();
        std::thread::scope(|scope| {
            scope.spawn(|| report(&capture));
        });
        assert_eq!(
            *capture.events.lock().unwrap(),
            [
                Event::Phase(ProgressPhase::Build, "read build".into()),
                Event::Ready(3),
                Event::TaskStart(ProgressPhase::Build, "target".into()),
                Event::TaskEnd(ProgressPhase::Build, "target".into()),
                Event::Outcome(
                    ProgressMark::Done,
                    "//:app".into(),
                    Some(Duration::from_millis(5)),
                    "1 target".into(),
                ),
                Event::Warn("not translated for other/arch".into()),
            ]
        );
    }

    #[test]
    fn null_progress_accepts_every_call() {
        fn report(sink: &dyn ProgressSink) {
            sink.phase_start(ProgressPhase::Index, "walk");
            sink.ready(0);
            {
                let _task = sink.task_start(ProgressPhase::Index, "walk");
            }
            sink.outcome(ProgressMark::Skipped, "file", None, "");
            sink.warn("ignored");
        }
        let null = NullProgress;
        report(&null);
    }
}
