use crate::{FileContext, FileRole, Frontend, LanguageId};
use std::path::Path;

/// The language frontends one translation may dispatch to.
#[derive(Default)]
pub struct FrontendRegistry {
    frontends: Vec<Box<dyn Frontend>>,
}

impl FrontendRegistry {
    /// A registry with no frontends.
    pub fn empty() -> Self {
        Self::default()
    }

    /// The registry of frontends this crate ships.
    ///
    /// Language frontends are added here by the crates that implement them;
    /// a caller's own frontend is added with [`FrontendRegistry::register`]
    /// and needs no change here.
    pub fn builtin() -> Self {
        Self::default()
    }

    /// Adds `frontend` to the registry.
    pub fn register(&mut self, frontend: Box<dyn Frontend>) {
        self.frontends.push(frontend);
    }

    /// The number of registered frontends.
    pub fn len(&self) -> usize {
        self.frontends.len()
    }

    /// Whether no frontend is registered.
    pub fn is_empty(&self) -> bool {
        self.frontends.is_empty()
    }

    /// The registered frontends, in registration order.
    pub fn frontends(&self) -> &[Box<dyn Frontend>] {
        &self.frontends
    }

    /// The languages the registered frontends name.
    pub fn languages(&self) -> Vec<LanguageId> {
        self.frontends
            .iter()
            .map(|frontend| frontend.language())
            .collect()
    }

    /// The first registered frontend that handles `path` in `context`, with
    /// the role it gives the file.
    pub fn resolve<'a>(
        &'a self,
        path: &Path,
        context: &FileContext<'_>,
    ) -> Option<(&'a dyn Frontend, FileRole)> {
        self.frontends.iter().find_map(|frontend| {
            let role = frontend.handles_file(path, context);
            (role != FileRole::Ignored).then(|| (frontend.as_ref(), role))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::FrontendRegistry;
    use crate::{
        FileContext, FileRole, Frontend, FrontendError, FrontendInput, LanguageId, LoweredUnit,
    };
    use std::path::Path;
    use uast_core::ProgressSink;

    struct SynFrontend;

    impl Frontend for SynFrontend {
        fn language(&self) -> LanguageId {
            LanguageId::Other("synthetic".into())
        }

        fn handles_file(&self, path: &Path, _context: &FileContext<'_>) -> FileRole {
            if path.extension().is_some_and(|extension| extension == "syn") {
                FileRole::CompiledUnit
            } else {
                FileRole::Ignored
            }
        }

        fn lower(
            &self,
            input: &FrontendInput<'_>,
            _sink: &dyn ProgressSink,
        ) -> Result<LoweredUnit, FrontendError> {
            Ok(LoweredUnit::new(
                self.language(),
                input.path,
                Default::default(),
            ))
        }
    }

    #[test]
    fn resolve_returns_the_first_frontend_that_handles_a_file() {
        let mut registry = FrontendRegistry::empty();
        assert!(registry.is_empty());
        registry.register(Box::new(SynFrontend));
        assert_eq!(registry.len(), 1);
        assert_eq!(
            registry.languages(),
            [LanguageId::Other("synthetic".into())]
        );
        let root = Path::new("/src");
        let context = FileContext::whole_tree(root);
        let (frontend, role) = registry.resolve(Path::new("main.syn"), &context).unwrap();
        assert_eq!(frontend.language(), LanguageId::Other("synthetic".into()));
        assert_eq!(role, FileRole::CompiledUnit);
        assert!(registry.resolve(Path::new("main.rb"), &context).is_none());
        assert!(FrontendRegistry::builtin().is_empty());
    }
}
