//! One tensor as a safetensors header writes it.

use serde::Deserialize;

/// One tensor as the header writes it, before its offsets are made absolute.
///
/// The name is not in the descriptor: it is the key the descriptor sits under, so
/// it starts empty and the header reader fills it in. The offsets stay a pair
/// because that is what the header holds — a `[begin, end)` range relative to the
/// payload.
#[derive(Debug, Default, Clone, Deserialize)]
pub(crate) struct RawTensor {
    /// Filled in from the key the header holds this descriptor under.
    #[serde(default)]
    pub name: String,
    pub dtype: String,
    /// The shape, which the descriptor must declare.
    ///
    /// It is not defaulted: a missing shape would read as `[]`, and the product
    /// of an empty shape is one value, so a malformed header would produce a
    /// tensor that claims to be a scalar. A descriptor that says `"shape": []`
    /// is a different thing — a scalar written out — and parses.
    pub shape: Vec<u64>,
    #[serde(rename = "data_offsets")]
    pub offsets: (u64, u64),
}

#[cfg(test)]
mod tests {
    use super::RawTensor;

    #[test]
    fn a_descriptor_must_declare_its_shape() {
        // A written-out scalar is a shape of no dimensions, and parses.
        let scalar: RawTensor =
            serde_json::from_str(r#"{"dtype": "F32", "shape": [], "data_offsets": [0, 4]}"#)
                .expect("a scalar parses");
        assert!(scalar.shape.is_empty());

        // A descriptor that says nothing about its shape is malformed: defaulting
        // it to `[]` would make every such tensor claim to be a scalar.
        let missing: Result<RawTensor, _> =
            serde_json::from_str(r#"{"dtype": "F32", "data_offsets": [0, 4]}"#);
        assert!(missing.is_err(), "a missing shape is not a scalar");
    }

    #[test]
    fn a_descriptor_reads_its_offsets_as_a_pair() {
        let tensor: RawTensor = serde_json::from_str(
            r#"{"dtype": "F8_E4M3", "shape": [2, 3], "data_offsets": [4, 10]}"#,
        )
        .expect("the descriptor parses");

        assert_eq!(tensor.dtype, "F8_E4M3");
        assert_eq!(tensor.shape, vec![2, 3]);
        assert_eq!(tensor.offsets, (4, 10));
        // A name comes from the key, never from the descriptor.
        assert_eq!(tensor.name, "");
    }
}
