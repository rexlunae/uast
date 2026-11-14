use std::path::PathBuf;

/// Where and for what a GN build is evaluated.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The root of the source tree, where `.gn` is.
    pub root: PathBuf,
    /// The build directory, source-absolute (`//out/Default/`).
    pub build_dir: String,
    /// The build arguments (`args.gn`'s contents). `None` reads the build
    /// directory's `args.gn` when there is one.
    pub args: Option<String>,
    /// The machine the build runs on, as GN names it (`linux`, `mac`, `win`).
    pub host_os: String,
    /// Its processor, as GN names it (`x64`, `arm64`, `x86`).
    pub host_cpu: String,
    /// Whether the build is evaluated for a platform other than the
    /// machine's own, whose SDKs, sysroots and toolchains the machine need
    /// not have. What the build asks about the machine then stays
    /// [`crate::Unknown`] where the machine has no answer: a script that
    /// fails, a file that is not there, the settings in
    /// [`Settings::machine_files`]. An assert on such a value is noted in
    /// [`uast_build::BuildGraph::unknown`] and does not stop the build.
    pub elsewhere: bool,
    /// Files (source-absolute) that describe the machine's own checkout
    /// rather than the code, such as the GN arguments gclient writes
    /// (`//build/config/gclient_args.gni`): elsewhere, the booleans they
    /// set are unknown, with the machine's values as its answers.
    pub machine_files: Vec<String>,
}

impl Settings {
    /// Settings for building the tree at `root` in `build_dir` on this
    /// machine.
    pub fn new(root: impl Into<PathBuf>, build_dir: &str) -> Self {
        let mut build_dir = if build_dir.starts_with("//") {
            build_dir.to_string()
        } else {
            format!("//{build_dir}")
        };
        if !build_dir.ends_with('/') {
            build_dir.push('/');
        }
        Self {
            root: root.into(),
            build_dir,
            args: None,
            host_os: match std::env::consts::OS {
                "macos" => "mac",
                "windows" => "win",
                os => os,
            }
            .to_string(),
            host_cpu: match std::env::consts::ARCH {
                "x86_64" => "x64",
                "aarch64" => "arm64",
                "x86" => "x86",
                "arm" => "arm",
                arch => arch,
            }
            .to_string(),
            elsewhere: false,
            machine_files: vec![],
        }
    }
}
