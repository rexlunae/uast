mod safetensors_dtype;
mod safetensors_error;
mod safetensors_file;
mod safetensors_header;
mod safetensors_index;
mod safetensors_index_document;
mod safetensors_index_metadata;
mod safetensors_metadata_entries;
mod safetensors_parser;
mod safetensors_raw_tensor;
mod safetensors_set;
mod safetensors_set_document;
mod safetensors_shard;
mod safetensors_tensor;
#[cfg(test)]
mod safetensors_watched;
mod safetensors_weight_map;

pub use safetensors_dtype::SafetensorsDtype;
pub use safetensors_error::SafetensorsError;
pub use safetensors_file::SafetensorsFile;
pub use safetensors_index::SafetensorsIndex;
pub use safetensors_parser::SafetensorsParser;
pub use safetensors_set::SafetensorsSet;
pub use safetensors_shard::SafetensorsShard;
pub use safetensors_tensor::SafetensorsTensor;

pub(crate) use safetensors_metadata_entries::MetadataEntries;
pub(crate) use safetensors_raw_tensor::RawTensor;
pub(crate) use safetensors_weight_map::SafetensorsWeightMap;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
