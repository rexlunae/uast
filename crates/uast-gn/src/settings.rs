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
        }
    }
}
