use serde::{Deserialize, Serialize};

/// An AST node attributing child nodes to a speaker: the identity `I`
/// identifies the speaker the node is relevant to, and the node contains the
/// child nodes attributed to them.
///
/// The shape mirrors `Result` with the parameters flipped: the speaker
/// identity plays the role of the error parameter — context that flows
/// through unchanged — while the contained nodes play the role of the
/// success value that `map` transforms. Result-style combinators follow:
/// `map_speaker` is the `map_err` analog, and `as_ref`, `as_mut`, and
/// `iter` work like their `Result` counterparts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spoken<I, N> {
    pub speaker: I,
    pub nodes: Vec<N>,
}

impl<I, N> Spoken<I, N> {
    /// Builds a spoken node from a speaker identity and its child nodes.
    pub fn new(speaker: I, nodes: Vec<N>) -> Self {
        Self { speaker, nodes }
    }

    /// The speaker identity of this node.
    pub fn speaker(&self) -> &I {
        &self.speaker
    }

    /// The child nodes attributed to the speaker.
    pub fn nodes(&self) -> &[N] {
        &self.nodes
    }

    /// Appends a child node.
    pub fn push(&mut self, node: N) {
        self.nodes.push(node);
    }

    /// The number of child nodes.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the node has no child nodes.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Unwraps the child nodes.
    pub fn into_nodes(self) -> Vec<N> {
        self.nodes
    }

    /// Transforms the child nodes, keeping the speaker identity — the
    /// `Result::map` analog.
    pub fn map<U>(self, f: impl FnMut(N) -> U) -> Spoken<I, U> {
        Spoken {
            speaker: self.speaker,
            nodes: self.nodes.into_iter().map(f).collect(),
        }
    }

    /// Transforms the speaker identity, keeping the child nodes — the
    /// `Result::map_err` analog.
    pub fn map_speaker<J>(self, f: impl FnOnce(I) -> J) -> Spoken<J, N> {
        Spoken {
            speaker: f(self.speaker),
            nodes: self.nodes,
        }
    }

    /// Re-attributes the child nodes to another speaker identity.
    pub fn with_speaker<J>(self, speaker: J) -> Spoken<J, N> {
        Spoken {
            speaker,
            nodes: self.nodes,
        }
    }

    /// Borrows the node, holding references to the identity and the child
    /// nodes — the `Result::as_ref` analog.
    pub fn as_ref(&self) -> Spoken<&I, &N> {
        Spoken {
            speaker: &self.speaker,
            nodes: self.nodes.iter().collect(),
        }
    }

    /// Mutably borrows the node — the `Result::as_mut` analog.
    pub fn as_mut(&mut self) -> Spoken<&mut I, &mut N> {
        Spoken {
            speaker: &mut self.speaker,
            nodes: self.nodes.iter_mut().collect(),
        }
    }

    /// Iterates over the child nodes in order.
    pub fn iter(&self) -> std::slice::Iter<'_, N> {
        self.nodes.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::Spoken;
    use crate::Uast;
    use crate::speaker::Speaker;

    #[test]
    fn spoken_nodes_contain_their_child_nodes() {
        let spoken = Spoken::new(
            Speaker::named("Alice"),
            vec![Uast::from_text("hello".to_string()), Uast::Empty],
        );

        assert_eq!(spoken.speaker().name, "Alice");
        assert_eq!(spoken.nodes().len(), 2);
        assert_eq!(spoken.nodes[0], Uast::from_text("hello".to_string()));
    }

    #[test]
    fn map_transforms_nodes_keeping_the_speaker() {
        let spoken = Spoken::new("alice-1", vec![1, 2, 3]).map(|value| value * 2);

        assert_eq!(spoken.speaker, "alice-1");
        assert_eq!(spoken.nodes, vec![2, 4, 6]);
    }

    #[test]
    fn map_speaker_transforms_the_identity() {
        let spoken =
            Spoken::new("alice-1", vec!["hi".to_string()]).map_speaker(|id| format!("user:{id}"));

        assert_eq!(spoken.speaker, "user:alice-1");
        assert_eq!(spoken.nodes, vec!["hi".to_string()]);
    }

    #[test]
    fn with_speaker_reattributes_the_content() {
        let spoken = Spoken::new("alice-1", vec!["hi".to_string()]).with_speaker(42u32);

        assert_eq!(spoken.speaker, 42);
        assert_eq!(spoken.nodes, vec!["hi".to_string()]);
    }

    #[test]
    fn as_ref_as_mut_and_iter_borrow_the_node() {
        let mut spoken = Spoken::new(Speaker::named("Alice"), vec![Uast::Empty]);

        let borrowed = spoken.as_ref();
        assert_eq!(borrowed.speaker.name, "Alice");
        assert_eq!(borrowed.nodes.len(), 1);

        assert_eq!(spoken.iter().count(), 1);

        if let Some(node) = spoken.as_mut().nodes.first_mut() {
            **node = Uast::from_text("changed".to_string());
        }
        assert_eq!(spoken.nodes[0], Uast::from_text("changed".to_string()));
    }

    #[test]
    fn spoken_nodes_push_and_unwrap_children() {
        let mut spoken = Spoken::new(Speaker::named("Bob"), Vec::new());
        spoken.push(Uast::Empty);
        spoken.push(Uast::from_text("hi".to_string()));

        assert_eq!(spoken.len(), 2);

        let nodes = spoken.into_nodes();
        assert_eq!(nodes, vec![Uast::Empty, Uast::from_text("hi".to_string())]);
    }

    #[test]
    fn spoken_nodes_roundtrip_through_serde() {
        let spoken = Spoken::new(
            Speaker::named("Alice"),
            vec!["first".to_string(), "second".to_string()],
        );

        let json = serde_json::to_string(&spoken).expect("expected serialization");
        let decoded: Spoken<Speaker, String> =
            serde_json::from_str(&json).expect("expected deserialization");

        assert_eq!(decoded, spoken);
    }
}
