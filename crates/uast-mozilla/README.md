# uast-mozilla

Reads a configured Mozilla (`mach`) build as a `uast-build` [`BuildLoader`]:
`mozinfo.json`, each directory's `backend.mk`, the global configured flags in
`config/autoconf.mk`, and the `dist_include` install manifest. A tree with no
export is refused with the command that writes one.

```rust
use std::path::Path;
use uast_build::BuildLoader;
use uast_core::NullProgress;
use uast_mozilla::MozillaLoader;

# fn example(root: &Path) -> Result<(), uast_build::BuildError> {
let graph = MozillaLoader.load(root, &Default::default(), &NullProgress)?;
# let _ = graph;
# Ok(())
# }
```
