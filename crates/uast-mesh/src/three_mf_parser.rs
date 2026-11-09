//! Reads 3MF packages.

use crate::three_mf_reader::ThreeMfReader;
use crate::zip_archive::{entries, extract};
use crate::{ThreeMfDocument, ThreeMfError};

/// The relationship type that names a package's 3D model part.
const MODEL_RELATIONSHIP: &str = "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";

/// Reads 3MF (3D Manufacturing Format) packages, by the 3MF Core
/// specification 1.3, to the structure of their 3D model.
pub struct ThreeMfParser;

impl ThreeMfParser {
    /// Reads a `.3mf` package: a zip archive whose `_rels/.rels` names the
    /// model part.
    pub fn parse(bytes: &[u8]) -> Result<ThreeMfDocument, ThreeMfError> {
        let listed = entries(bytes)?;
        let find = |name: &str| {
            let name = name.trim_start_matches('/');
            listed
                .iter()
                .find(|entry| entry.name.eq_ignore_ascii_case(name))
        };
        let mut part = "3D/3dmodel.model".to_string();
        if let Some(rels) = find("_rels/.rels") {
            let rels = extract(bytes, rels)?;
            let rels = std::str::from_utf8(&rels).map_err(|_| ThreeMfError::NotUtf8)?;
            let xml = uast_xml::XmlParser::read(rels)?;
            let root = xml.root_element();
            let target = xml
                .child_elements(root)
                .into_iter()
                .filter(|&child| xml.local_name(child) == Some("Relationship"))
                .find(|&child| {
                    xml.attribute_value(child, "Type").as_deref() == Some(MODEL_RELATIONSHIP)
                })
                .and_then(|child| xml.attribute_value(child, "Target"));
            if let Some(target) = target {
                part = target.trim_start_matches('/').to_string();
            }
        }
        let entry = find(&part).ok_or(ThreeMfError::MissingModel)?;
        let model = extract(bytes, entry)?;
        let model = std::str::from_utf8(&model).map_err(|_| ThreeMfError::NotUtf8)?;
        let mut document = Self::parse_model(model)?;
        document.part = Some(format!("/{}", entry.name));
        Ok(document)
    }

    /// Reads a model part on its own: the XML of `3D/3dmodel.model`.
    pub fn parse_model(source: &str) -> Result<ThreeMfDocument, ThreeMfError> {
        ThreeMfReader::new(uast_xml::XmlParser::read(source)?)?.read()
    }
}
