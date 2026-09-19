use crate::Uast;
use serde::{Deserialize, Serialize};

/// An ordered series of iterable parts, produced in sequence.
///
/// Parts are stored in production order: iterating a stream yields its parts
/// exactly in the order they were produced, and every push appends at the
/// end. A stream is the sequential counterpart of
/// [`Archive`](crate::Archive) — where an archive organizes entries
/// hierarchically, a stream preserves the order in which its parts were
/// produced, as with streamed documents, messages, or incremental results.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Stream {
    pub parts: Vec<Uast>,
}

impl Stream {
    /// Builds an empty stream.
    pub fn new() -> Self {
        Self { parts: Vec::new() }
    }

    /// Appends a part at the end of the production order.
    pub fn push(&mut self, part: impl Into<Uast>) {
        self.parts.push(part.into());
    }

    /// The number of parts produced so far.
    pub fn len(&self) -> usize {
        self.parts.len()
    }

    /// Whether no parts have been produced yet.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// Iterates over the parts in production order.
    pub fn iter(&self) -> std::slice::Iter<'_, Uast> {
        self.parts.iter()
    }
}

impl IntoIterator for Stream {
    type Item = Uast;
    type IntoIter = std::vec::IntoIter<Uast>;

    fn into_iter(self) -> Self::IntoIter {
        self.parts.into_iter()
    }
}

impl<'a> IntoIterator for &'a Stream {
    type Item = &'a Uast;
    type IntoIter = std::slice::Iter<'a, Uast>;

    fn into_iter(self) -> Self::IntoIter {
        self.parts.iter()
    }
}

impl FromIterator<Uast> for Stream {
    fn from_iter<I: IntoIterator<Item = Uast>>(parts: I) -> Self {
        Self {
            parts: parts.into_iter().collect(),
        }
    }
}

impl Extend<Uast> for Stream {
    fn extend<I: IntoIterator<Item = Uast>>(&mut self, parts: I) {
        self.parts.extend(parts);
    }
}

#[cfg(test)]
mod tests {
    use super::Stream;
    use crate::Uast;

    #[test]
    fn streams_yield_parts_in_production_order() {
        let mut stream = Stream::new();
        stream.push(Uast::from_text("first".to_string()));
        stream.push(Uast::Empty);
        stream.push(Uast::from_text("third".to_string()));

        let sources: Vec<&str> = stream
            .iter()
            .map(|part| match part {
                Uast::Document(document) => document.source.as_str(),
                Uast::Empty => "",
                _ => "",
            })
            .collect();

        assert_eq!(sources, vec!["first", "", "third"]);
        assert_eq!(stream.len(), 3);
        assert!(!stream.is_empty());
    }

    #[test]
    fn streams_collect_and_extend_in_order() {
        let stream: Stream = [Uast::from_text("first".to_string()), Uast::Empty]
            .into_iter()
            .collect();

        assert_eq!(stream.len(), 2);
        assert_eq!(stream.parts[0], Uast::from_text("first".to_string()));
        assert_eq!(stream.parts[1], Uast::Empty);

        let mut extended = Stream::new();
        extended.extend(stream);
        assert_eq!(
            extended.parts,
            vec![Uast::from_text("first".to_string()), Uast::Empty]
        );
    }

    #[test]
    fn streams_roundtrip_through_serde() {
        let mut stream = Stream::new();
        stream.push(Uast::from_text("first\nsecond".to_string()));
        stream.push(Uast::Empty);

        let json =
            serde_json::to_string(&Uast::Stream(stream.clone())).expect("expected serialization");
        let decoded = serde_json::from_str::<Uast>(&json).expect("expected deserialization");

        assert_eq!(decoded, Uast::Stream(stream));
    }

    #[test]
    fn empty_streams_are_empty() {
        let stream = Stream::new();

        assert!(stream.is_empty());
        assert_eq!(stream.iter().count(), 0);
    }
}
