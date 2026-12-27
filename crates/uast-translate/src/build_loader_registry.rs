use std::path::Path;
use uast_build::{BuildLoader, BuildSystem};
use uast_cmake::CMakeLoader;
use uast_make::MakeLoader;

/// The build loaders one translation may read a source tree with.
#[derive(Default)]
pub struct BuildLoaderRegistry {
    loaders: Vec<Box<dyn BuildLoader>>,
}

impl BuildLoaderRegistry {
    /// A registry with no loaders.
    pub fn empty() -> Self {
        Self::default()
    }

    /// The registry of loaders this crate ships.
    ///
    /// Build-system loaders are added here by the crates that implement
    /// them; a caller's own loader is added with
    /// [`BuildLoaderRegistry::register`] and needs no change here.
    pub fn builtin() -> Self {
        let mut registry = Self::default();
        registry.register(Box::new(uast_mozilla::MozillaLoader));
        registry.register(Box::new(CMakeLoader::new()));
        registry.register(Box::new(MakeLoader::new()));
        registry
    }

    /// Adds `loader` to the registry.
    pub fn register(&mut self, loader: Box<dyn BuildLoader>) {
        self.loaders.push(loader);
    }

    /// The number of registered loaders.
    pub fn len(&self) -> usize {
        self.loaders.len()
    }

    /// Whether no loader is registered.
    pub fn is_empty(&self) -> bool {
        self.loaders.is_empty()
    }

    /// The registered loaders, in registration order.
    pub fn loaders(&self) -> &[Box<dyn BuildLoader>] {
        &self.loaders
    }

    /// The build systems the registered loaders read.
    pub fn systems(&self) -> Vec<BuildSystem> {
        self.loaders.iter().map(|loader| loader.system()).collect()
    }

    /// The first registered loader that recognizes `root` as a build root.
    pub fn loader_for(&self, root: &Path) -> Option<&dyn BuildLoader> {
        self.loaders
            .iter()
            .find(|loader| loader.detect_root(root))
            .map(|loader| loader.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::BuildLoaderRegistry;
    use std::collections::BTreeMap;
    use std::path::Path;
    use uast_build::{
        BuildError, BuildGraph, BuildLoader, BuildSelection, BuildSystem, PlatformNames,
    };
    use uast_core::ProgressSink;

    struct SyntheticLoader;

    impl BuildLoader for SyntheticLoader {
        fn system(&self) -> BuildSystem {
            BuildSystem::Other("synthetic".into())
        }

        fn detect_root(&self, root: &Path) -> bool {
            root.join("synthetic.build").is_file()
        }

        fn load(
            &self,
            _root: &Path,
            _selection: &BuildSelection,
            _sink: &dyn ProgressSink,
        ) -> Result<BuildGraph, BuildError> {
            Ok(BuildGraph {
                system: self.system(),
                build_dir: String::new(),
                targets: BTreeMap::new(),
                default_targets: Vec::new(),
                toolchains: BTreeMap::new(),
                platforms: PlatformNames::default(),
                configured: None,
                unknown: Vec::new(),
            })
        }
    }

    #[test]
    fn loader_for_finds_the_registered_loader_that_recognizes_a_root() {
        let root = std::env::temp_dir().join(format!(
            "uast-translate-loader-registry-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("synthetic.build"), "").unwrap();

        let mut registry = BuildLoaderRegistry::empty();
        assert!(registry.is_empty());
        assert!(registry.loader_for(&root).is_none());
        registry.register(Box::new(SyntheticLoader));
        assert_eq!(registry.len(), 1);
        assert_eq!(registry.systems(), [BuildSystem::Other("synthetic".into())]);
        assert_eq!(
            registry.loader_for(&root).unwrap().system(),
            BuildSystem::Other("synthetic".into())
        );
        assert!(
            registry
                .loader_for(Path::new("/definitely/not/a/synthetic/root"))
                .is_none()
        );
        assert_eq!(
            BuildLoaderRegistry::builtin().systems(),
            [BuildSystem::Mozilla, BuildSystem::CMake, BuildSystem::Make]
        );

        std::fs::remove_dir_all(&root).unwrap();
    }
}
