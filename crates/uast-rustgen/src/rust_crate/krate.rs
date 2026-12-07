#[allow(unused_imports)]
use super::*;

/// A crate before it becomes a tree: its package name and files.
#[derive(Debug, Clone)]
pub struct Crate {
    pub name: String,
    pub files: Vec<(String, FileContent)>,
}

impl Crate {
    /// The crate as one UAST.
    pub fn tree(&self) -> Result<Tree> {
        let mut builder = TreeBuilder::new();
        let mut files = vec![];
        for (path, content) in &self.files {
            let body = match content {
                FileContent::Rust(syntax) => push_syntax(&mut builder, syntax)?,
                FileContent::Text(contents) => builder.push_leaf(
                    NodeType::GROUP,
                    Span::EMPTY,
                    vec![AttributeKey::Text.text(contents)],
                )?,
            };
            files.push(builder.push(
                NodeType::GROUP,
                Span::EMPTY,
                vec![AttributeKey::Kind.text("file"), ("path".into(), text(path))],
                &[body],
            )?);
        }
        let krate = builder.push(
            NodeType::MODULE,
            Span::EMPTY,
            vec![
                AttributeKey::Kind.text("crate"),
                AttributeKey::Name.text(&self.name),
            ],
            &files,
        )?;
        let root = builder.push(NodeType::ROOT, Span::EMPTY, vec![], &[krate])?;
        Ok(builder.finish(root)?)
    }
}
