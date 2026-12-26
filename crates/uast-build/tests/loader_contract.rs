use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;
use uast_build::{
    BuildError, BuildGraph, BuildLoader, BuildSelection, BuildSystem, Platform, PlatformNames,
    Target, TargetKind,
};
use uast_core::{NullProgress, ProgressMark, ProgressPhase, ProgressSink, TaskGuard};

const SYNTHETIC: &str = "synthetic";
const ROOT_MARKER: &str = "synthetic.build";

fn synthetic_system() -> BuildSystem {
    BuildSystem::Other(SYNTHETIC.to_string())
}

struct SyntheticLoader;

impl BuildLoader for SyntheticLoader {
    fn system(&self) -> BuildSystem {
        synthetic_system()
    }

    fn detect_root(&self, root: &Path) -> bool {
        root.join(ROOT_MARKER).is_file()
    }

    fn load(
        &self,
        _root: &Path,
        selection: &BuildSelection,
        sink: &dyn ProgressSink,
    ) -> Result<BuildGraph, BuildError> {
        sink.phase_start(ProgressPhase::Build, "read the synthetic build");
        let mut targets = BTreeMap::new();
        targets.insert(
            "//:app".to_string(),
            Target::new(TargetKind::Executable, "//build/toolchain:host"),
        );
        Ok(BuildGraph {
            system: self.system(),
            build_dir: selection.build_dir.clone().unwrap_or_default(),
            targets,
            default_targets: vec!["//:app".to_string()],
            toolchains: BTreeMap::new(),
            platforms: PlatformNames::default(),
            configured: Some(Platform {
                os: "linux".into(),
                cpu: "x86_64".into(),
            }),
            unknown: Vec::new(),
        })
    }
}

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

    fn outcome(&self, mark: ProgressMark, label: &str, elapsed: Option<Duration>, detail: &str) {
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
fn synthetic_build_system_displays_and_orders() {
    let synthetic = synthetic_system();
    assert_eq!(synthetic.name(), SYNTHETIC);
    assert_eq!(synthetic.to_string(), SYNTHETIC);
    assert_eq!(synthetic, BuildSystem::Other(SYNTHETIC.to_string()));
    assert_ne!(synthetic, BuildSystem::Other("other".into()));
    assert_ne!(synthetic, BuildSystem::Gn);
    assert!(BuildSystem::Mozilla < synthetic);
    assert!(synthetic < BuildSystem::Other("z".into()));
    assert!(!BuildSystem::ALL.contains(&synthetic));
}

#[test]
fn synthetic_loader_loads_a_graph_and_defaults_to_one_platform() {
    let root =
        std::env::temp_dir().join(format!("uast-build-loader-contract-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(ROOT_MARKER), "").unwrap();

    let loader: &dyn BuildLoader = &SyntheticLoader;
    assert!(loader.detect_root(&root));
    assert!(!loader.detect_root(Path::new("/definitely/not/a/synthetic/root")));
    assert_eq!(loader.system(), synthetic_system());

    let selection = BuildSelection {
        build_dir: Some("out/synthetic".into()),
        targets: vec!["//:app".into()],
        no_generate: false,
        jobs: Some(2),
        read_only: true,
    };
    let capture = Capture::default();
    let graph = loader.load(&root, &selection, &capture).unwrap();
    assert_eq!(graph.system, synthetic_system());
    assert_eq!(graph.build_dir, "out/synthetic");
    assert_eq!(graph.default_targets, ["//:app"]);
    assert!(graph.targets.contains_key("//:app"));
    assert_eq!(
        *capture.events.lock().unwrap(),
        [Event::Phase(
            ProgressPhase::Build,
            "read the synthetic build".into()
        )]
    );

    let platforms = loader
        .platforms(
            &root,
            &selection,
            &[Platform {
                os: "android".into(),
                cpu: "arm64".into(),
            }],
            &capture,
        )
        .unwrap();
    assert_eq!(platforms.graphs.len(), 1);
    assert!(platforms.not_translated.is_empty());
    assert_eq!(
        platforms.graphs[0].platform,
        Some(Platform {
            os: "linux".into(),
            cpu: "x86_64".into(),
        })
    );
    assert_eq!(platforms.graphs[0].graph, graph);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn capturing_sink_receives_typed_callbacks_and_null_progress_is_silent() {
    let capture = Capture::default();
    let sink: &dyn ProgressSink = &capture;
    sink.phase_start(ProgressPhase::Translate, "lower units");
    {
        let task = sink.task_start(ProgressPhase::Translate, "main.c");
        assert_eq!(task.phase(), ProgressPhase::Translate);
        assert_eq!(task.label(), "main.c");
    }
    sink.ready(2);
    sink.outcome(
        ProgressMark::Attention,
        "//:app",
        Some(Duration::from_millis(7)),
        "1 warning",
    );
    sink.warn("not translated for android/arm64");
    assert_eq!(
        *capture.events.lock().unwrap(),
        [
            Event::Phase(ProgressPhase::Translate, "lower units".into()),
            Event::TaskStart(ProgressPhase::Translate, "main.c".into()),
            Event::TaskEnd(ProgressPhase::Translate, "main.c".into()),
            Event::Ready(2),
            Event::Outcome(
                ProgressMark::Attention,
                "//:app".into(),
                Some(Duration::from_millis(7)),
                "1 warning".into(),
            ),
            Event::Warn("not translated for android/arm64".into()),
        ]
    );

    let null = NullProgress;
    let sink: &dyn ProgressSink = &null;
    sink.phase_start(ProgressPhase::Sync, "inputs");
    {
        let _task = sink.task_start(ProgressPhase::Sync, "inputs");
    }
    sink.ready(0);
    sink.outcome(ProgressMark::Skipped, "inputs", None, "");
    sink.warn("ignored");
}
