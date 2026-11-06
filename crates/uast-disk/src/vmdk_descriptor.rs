//! The text that says what a VMDK disk is and which extents hold it.

use serde::{Deserialize, Serialize};

use crate::{DiskError, VmdkCreateType, VmdkExtent};

/// A VMDK descriptor: the one member of the disk family whose facts are written as text.
///
/// The descriptor is `key=value` lines, a list of extent lines, and a "disk database" of
/// `ddb.*` entries, with `#` comments between them. It is read into fields here rather than
/// given a text dialect of its own: every other disk dialect is pure structure with an empty
/// span, and the descriptor's lines are facts about that structure — which extents exist, which
/// image is the parent — so they become typed fields and attributes like the binary formats'.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmdkDescriptor {
    /// The descriptor format's version.
    pub version: u32,
    /// The content identifier, which changes whenever the disk is written.
    pub cid: u32,
    /// The parent's content identifier, `None` when the descriptor says there is no parent.
    pub parent_cid: Option<u32>,
    /// How the disk was laid out when it was created.
    pub create_type: VmdkCreateType,
    /// Where the parent descriptor is, for a child disk.
    pub parent_file_name_hint: Option<String>,
    /// The extents, in disk order.
    pub extents: Vec<VmdkExtent>,
    /// The disk database: geometry, adapter, tools version, identifiers.
    ///
    /// The keys are open — a writer adds its own — so they stay text pairs, in file order.
    pub ddb: Vec<(String, String)>,
    /// The other header settings the descriptor states, such as `encoding`.
    pub settings: Vec<(String, String)>,
}

impl VmdkDescriptor {
    /// The parent identifier that means "no parent".
    pub const NO_PARENT: u32 = 0xFFFF_FFFF;
    /// The first line every descriptor writer puts at the top.
    pub const FIRST_LINE: &'static str = "# Disk DescriptorFile";

    /// Reads a descriptor from its text.
    pub fn parse(text: &str) -> Result<Self, DiskError> {
        let mut version = None;
        let mut cid = None;
        let mut parent_cid = None;
        let mut create_type = None;
        let mut parent_file_name_hint = None;
        let mut extents = Vec::new();
        let mut ddb = Vec::new();
        let mut settings = Vec::new();

        for line in text.lines() {
            let line = line.trim_matches(|c: char| c.is_whitespace() || c == '\0');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(extent) = VmdkExtent::parse(line) {
                extents.push(extent);
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(DiskError::Unsupported {
                    what: "descriptor line that is neither a setting nor an extent",
                });
            };
            let key = key.trim();
            let value = unquote(value.trim());

            match key {
                "version" => version = value.parse().ok(),
                "CID" => cid = u32::from_str_radix(value, 16).ok(),
                "parentCID" => {
                    parent_cid =
                        Some(
                            u32::from_str_radix(value, 16).map_err(|_| DiskError::Missing {
                                what: "descriptor parentCID in hexadecimal",
                            })?,
                        );
                }
                "createType" => create_type = Some(VmdkCreateType::of_name(value)),
                "parentFileNameHint" => parent_file_name_hint = Some(value.to_string()),
                key if key.starts_with("ddb.") => ddb.push((key.to_string(), value.to_string())),
                key => settings.push((key.to_string(), value.to_string())),
            }
        }

        Ok(Self {
            version: version.ok_or(DiskError::Missing {
                what: "descriptor version",
            })?,
            cid: cid.ok_or(DiskError::Missing {
                what: "descriptor CID in hexadecimal",
            })?,
            parent_cid: parent_cid.filter(|cid| *cid != Self::NO_PARENT),
            create_type: create_type.ok_or(DiskError::Missing {
                what: "descriptor createType",
            })?,
            parent_file_name_hint,
            extents,
            ddb,
            settings,
        })
    }

    /// How many bytes the extents add up to, which is how large the disk is.
    pub fn virtual_bytes(&self) -> u64 {
        self.extents
            .iter()
            .fold(0u64, |total, extent| total.saturating_add(extent.bytes()))
    }

    /// Whether the descriptor names a parent disk.
    pub fn has_parent(&self) -> bool {
        self.parent_cid.is_some()
    }

    /// The disk-database value under `key`.
    pub fn ddb_value(&self, key: &str) -> Option<&str> {
        self.ddb
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }
}

/// A value without the quotes the descriptor puts around strings.
fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::VmdkDescriptor;
    use crate::{DiskError, VmdkCreateType, VmdkExtentKind};

    /// What `qemu-img create -f vmdk -o subformat=monolithicFlat f.vmdk 8M` writes.
    const FLAT: &str = "# Disk DescriptorFile
version=1
CID=2defd5ea
parentCID=ffffffff
createType=\"monolithicFlat\"

# Extent description
RW 16384 FLAT \"f-flat.vmdk\" 0

# The Disk Data Base
#DDB

ddb.virtualHWVersion = \"4\"
ddb.geometry.cylinders = \"16\"
ddb.geometry.heads = \"16\"
ddb.geometry.sectors = \"63\"
ddb.adapterType = \"ide\"
ddb.toolsVersion = \"2147483647\"
";

    #[test]
    fn a_flat_descriptor_names_its_extent_file() {
        let descriptor = VmdkDescriptor::parse(FLAT).expect("a descriptor");

        assert_eq!(descriptor.version, 1);
        assert_eq!(descriptor.cid, 0x2def_d5ea);
        assert_eq!(descriptor.parent_cid, None, "all ones is no parent");
        assert!(!descriptor.has_parent());
        assert_eq!(descriptor.create_type, VmdkCreateType::MonolithicFlat);
        assert_eq!(descriptor.extents.len(), 1);
        assert_eq!(descriptor.extents[0].kind, VmdkExtentKind::Flat);
        assert_eq!(descriptor.virtual_bytes(), 8 << 20);
        assert_eq!(descriptor.ddb.len(), 6);
        assert_eq!(descriptor.ddb_value("ddb.adapterType"), Some("ide"));
        assert!(descriptor.settings.is_empty());
    }

    #[test]
    fn a_child_names_its_parent() {
        let text = FLAT
            .replace("parentCID=ffffffff", "parentCID=12345678")
            .replace(
                "createType",
                "parentFileNameHint=\"base.vmdk\"\nencoding=\"UTF-8\"\ncreateType",
            );
        let descriptor = VmdkDescriptor::parse(&text).expect("a descriptor");

        assert_eq!(descriptor.parent_cid, Some(0x1234_5678));
        assert_eq!(
            descriptor.parent_file_name_hint.as_deref(),
            Some("base.vmdk")
        );
        assert_eq!(
            descriptor.settings,
            vec![("encoding".to_string(), "UTF-8".to_string())]
        );
    }

    #[test]
    fn a_descriptor_missing_what_it_must_say_is_refused() {
        assert_eq!(
            VmdkDescriptor::parse(&FLAT.replace("createType=\"monolithicFlat\"\n", "")),
            Err(DiskError::Missing {
                what: "descriptor createType"
            })
        );
        assert!(matches!(
            VmdkDescriptor::parse(&FLAT.replace("ddb.adapterType", "no equals here\nddb.x")),
            Err(DiskError::Unsupported { .. })
        ));
    }
}
