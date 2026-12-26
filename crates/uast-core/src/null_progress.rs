use crate::{ProgressPhase, ProgressSink, TaskGuard};

/// A progress sink that does nothing.
///
/// Use it when a caller wants the work without any progress reporting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct NullProgress;

impl ProgressSink for NullProgress {
    fn phase_start(&self, _phase: ProgressPhase, _detail: &str) {}

    fn task_start(&self, phase: ProgressPhase, label: &str) -> TaskGuard<'_> {
        TaskGuard::new(self, phase, label)
    }
}

#[cfg(test)]
mod tests {
    use super::NullProgress;
    use crate::ProgressSink;

    #[test]
    fn null_progress_is_a_send_sync_sink() {
        fn assert_sink<T: ProgressSink + Send + Sync>() {}
        assert_sink::<NullProgress>();
        let null = NullProgress;
        let _: &dyn ProgressSink = &null;
    }
}
