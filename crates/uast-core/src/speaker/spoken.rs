use serde::{Deserialize, Serialize};

use crate::speaker::Speaker;

/// The speaker monad: pairs child content with the speaker that produced it,
/// so every child node can be attributed. The speaker is fixed context
/// rather than a produced value: `Spoken::map` and `Spoken::bind` keep this
/// node's speaker while computing the content, and steps re-attribute
/// explicitly with `Spoken::with_speaker`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spoken<T> {
    pub speaker: Speaker,
    pub content: T,
}

impl<T> Spoken<T> {
    /// Wraps content under a speaker (the monadic return).
    pub fn new(speaker: Speaker, content: T) -> Self {
        Self { speaker, content }
    }

    /// Identifies the speaker of the content and its child nodes.
    pub fn speaker(&self) -> &Speaker {
        &self.speaker
    }

    /// The wrapped content.
    pub fn content(&self) -> &T {
        &self.content
    }

    /// Unwraps the content, dropping the speaker context.
    pub fn into_content(self) -> T {
        self.content
    }

    /// Transforms the content under the same speaker (fmap).
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Spoken<U> {
        Spoken {
            speaker: self.speaker,
            content: f(self.content),
        }
    }

    /// Sequences a computation under the same speaker (bind): the result
    /// keeps this node's speaker, so the child nodes of a spoken node always
    /// share one speaker. Steps that need another speaker re-attribute
    /// explicitly with `Spoken::with_speaker`.
    pub fn bind<U>(self, f: impl FnOnce(T) -> Spoken<U>) -> Spoken<U> {
        Spoken {
            speaker: self.speaker,
            content: f(self.content).content,
        }
    }

    /// Re-attributes the same content to another speaker.
    pub fn with_speaker(self, speaker: Speaker) -> Self {
        Self {
            speaker,
            content: self.content,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Speaker, Spoken};

    #[test]
    fn map_transforms_content_under_the_same_speaker() {
        let speaker = Speaker {
            name: "Bob".to_string(),
            id: Some("bob-1".to_string()),
        };
        let spoken = Spoken::new(speaker.clone(), "hello".to_string()).map(|text| text.len());

        assert_eq!(spoken.speaker(), &speaker);
        assert_eq!(spoken.into_content(), 5);
    }

    #[test]
    fn bind_sequences_content_under_the_fixed_speaker() {
        let alice = Speaker {
            name: "Alice".to_string(),
            id: None,
        };
        let spoken = Spoken::new(alice.clone(), 1)
            .bind(|value| {
                Spoken::new(
                    Speaker {
                        name: "Bob".to_string(),
                        id: None,
                    },
                    value * 2,
                )
            })
            .map(|value| value + 1);

        // The step's speaker is context, not a produced value: the chain
        // keeps Alice while the content composes.
        assert_eq!(spoken.speaker(), &alice);
        assert_eq!(spoken.into_content(), 3);
    }

    #[test]
    fn with_speaker_reattributes_the_content() {
        let alice = Speaker {
            name: "Alice".to_string(),
            id: None,
        };
        let bob = Speaker {
            name: "Bob".to_string(),
            id: None,
        };

        let spoken = Spoken::new(alice, "hello".to_string()).with_speaker(bob.clone());
        assert_eq!(spoken.speaker(), &bob);
        assert_eq!(spoken.into_content(), "hello");
    }

    #[test]
    fn spoken_roundtrips_through_serde() {
        let spoken = Spoken::new(
            Speaker {
                name: "Alice".to_string(),
                id: Some("alice-1".to_string()),
            },
            vec!["first".to_string(), "second".to_string()],
        );

        let json = serde_json::to_string(&spoken).expect("expected serialization");
        let decoded: Spoken<Vec<String>> =
            serde_json::from_str(&json).expect("expected deserialization");

        assert_eq!(decoded, spoken);
    }

    #[test]
    fn the_monad_laws_hold() {
        let speaker = Speaker {
            name: "Alice".to_string(),
            id: None,
        };

        // return x >>= f == f x, for context-preserving f
        assert_eq!(Spoken::new(speaker.clone(), 1).bind(step), step(1));

        // m >>= return == m, quantified over differing speakers
        let monad = Spoken::new(speaker.clone(), 7);
        assert_eq!(
            monad.clone().bind(|value| Spoken::new(
                Speaker {
                    name: "Bob".to_string(),
                    id: None,
                },
                value,
            )),
            monad
        );

        // (m >>= f) >>= g == m >>= (x -> f x >>= g)
        assert_eq!(
            monad.clone().bind(step).bind(double),
            monad.bind(|value| step(value).bind(double))
        );
    }

    fn step(value: u32) -> Spoken<u32> {
        Spoken::new(
            Speaker {
                name: "Alice".to_string(),
                id: None,
            },
            value + 1,
        )
    }

    fn double(value: u32) -> Spoken<u32> {
        Spoken::new(
            Speaker {
                name: "Bob".to_string(),
                id: None,
            },
            value * 2,
        )
    }
}
