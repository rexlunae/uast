use std::io::{Cursor, Write};
use uast_cfb::CfbParser;
use uast_core::{DialectId, LanguageBearing, Uast};

fn fixture(version: cfb::Version) -> Vec<u8> {
    let mut file =
        cfb::CompoundFile::create_with_version(version, Cursor::new(Vec::new())).unwrap();
    file.create_storage("/folder").unwrap();
    file.create_stream("/folder/small")
        .unwrap()
        .write_all(b"small")
        .unwrap();
    file.create_stream("/large")
        .unwrap()
        .write_all(&vec![42; 5000])
        .unwrap();
    file.into_inner().into_inner()
}

#[test]
fn reads_nested_small_and_regular_streams_in_both_sector_sizes() {
    for (version, size) in [(cfb::Version::V3, 512), (cfb::Version::V4, 4096)] {
        let bytes = fixture(version);
        let file = CfbParser::read(&bytes).unwrap();
        assert_eq!(file.bytes, bytes);
        assert_eq!(file.sector_size, size);
        assert_eq!(file.stream("/folder/small"), Some(&b"small"[..]));
        assert_eq!(file.stream("/large"), Some(vec![42; 5000].as_slice()));
        assert!(!file.fat.is_empty());
        assert!(!file.mini_fat.is_empty());
        let Uast::Tree(tree) = file.to_uast().unwrap() else {
            panic!("expected tree")
        };
        tree.check().unwrap();
        assert_eq!(tree.dialect().unwrap(), Some(DialectId::CFB));
    }
}

#[test]
fn rejects_truncated_and_damaged_containers() {
    let bytes = fixture(cfb::Version::V3);
    assert!(CfbParser::read(&bytes[..100]).is_err());
    let mut damaged = bytes;
    damaged[0] = 0;
    assert!(CfbParser::read(&damaged).is_err());
}

#[test]
fn reads_extended_difat_and_rejects_repeated_fat_sectors() {
    let mut file =
        cfb::CompoundFile::create_with_version(cfb::Version::V3, Cursor::new(Vec::new())).unwrap();
    file.create_stream("/large")
        .unwrap()
        .write_all(&vec![42; 8 * 1024 * 1024])
        .unwrap();
    let mut bytes = file.into_inner().into_inner();
    let parsed = CfbParser::read(&bytes).unwrap();
    assert!(parsed.fat_sectors.len() > 109);
    assert_eq!(parsed.stream("/large").unwrap().len(), 8 * 1024 * 1024);
    let first = bytes[76..80].to_vec();
    bytes[80..84].copy_from_slice(&first);
    assert!(CfbParser::read(&bytes).is_err());
}
