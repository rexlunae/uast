use std::io::{Cursor, Write};
use uast_cfb::WordDocument;

fn document(flags: u16, bad_offset: bool) -> Vec<u8> {
    let mut word = vec![0u8; 1100];
    word[0..2].copy_from_slice(&0xa5ecu16.to_le_bytes());
    word[2..4].copy_from_slice(&0x00c1u16.to_le_bytes());
    word[10..12].copy_from_slice(&flags.to_le_bytes());
    word[6..8].copy_from_slice(&0x0411u16.to_le_bytes());
    word[32..34].copy_from_slice(&14u16.to_le_bytes());
    word[62..64].copy_from_slice(&22u16.to_le_bytes());
    word[76..80].copy_from_slice(&8u32.to_le_bytes());
    word[152..154].copy_from_slice(&93u16.to_le_bytes());
    let pair = 154 + 33 * 8;

    word[1024..1029].copy_from_slice(b"Caf\xe9 ");
    word[1040..1046].copy_from_slice(&[0x3d, 0xd8, 0x3a, 0xde, 13, 0]);

    let mut plc = Vec::new();
    for cp in [0u32, 5, 6, 8] {
        plc.extend_from_slice(&cp.to_le_bytes());
    }
    for packed in [
        (1024u32 * 2) | 0x4000_0000,
        if bad_offset { 2000 } else { 1040 },
        1042,
    ] {
        plc.extend_from_slice(&0u16.to_le_bytes());
        plc.extend_from_slice(&packed.to_le_bytes());
        plc.extend_from_slice(&0u16.to_le_bytes());
    }
    let mut clx = vec![2];
    clx.extend_from_slice(&(plc.len() as u32).to_le_bytes());
    clx.extend_from_slice(&plc);
    word[pair..pair + 4].copy_from_slice(&0u32.to_le_bytes());
    word[pair + 4..pair + 8].copy_from_slice(&(clx.len() as u32).to_le_bytes());

    let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    file.create_stream("/WordDocument")
        .unwrap()
        .write_all(&word)
        .unwrap();
    let table = if flags & 0x0200 == 0 {
        "/0Table"
    } else {
        "/1Table"
    };
    file.create_stream(table).unwrap().write_all(&clx).unwrap();
    file.into_inner().into_inner()
}

#[test]
fn compressed_text_uses_word_mapping_not_document_language() {
    let mut source = document(0, false);
    {
        let mut file = cfb::CompoundFile::open(Cursor::new(&mut source)).unwrap();
        use std::io::{Seek, SeekFrom};
        let mut stream = file.open_stream("/WordDocument").unwrap();
        stream.seek(SeekFrom::Start(1024)).unwrap();
        stream.write_all(&[0x80, 0x82, 0x8e, 0x9e, 0x9f]).unwrap();
    }
    let parsed = WordDocument::read(&source).unwrap();
    assert_eq!(parsed.text, "\u{80}\u{201a}\u{8e}\u{9e}\u{178}😺\r");
}

#[test]
fn ignores_reserved_piece_offset_bit() {
    let mut source = document(0, false);
    {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = cfb::CompoundFile::open(Cursor::new(&mut source)).unwrap();
        let mut stream = file.open_stream("/0Table").unwrap();
        stream.seek(SeekFrom::Start(26)).unwrap();
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        byte[0] |= 0x80;
        stream.seek(SeekFrom::Start(26)).unwrap();
        stream.write_all(&byte).unwrap();
    }
    assert_eq!(WordDocument::read(&source).unwrap().text, "Café 😺\r");
}

#[test]
fn reads_piece_table_and_keeps_raw_word_control_characters() {
    let source = document(0x0200, false);
    let document = WordDocument::read(&source).unwrap();
    assert_eq!(document.text, "Café 😺\r");
    assert_eq!(document.main_text_units, 8);
    assert_eq!(document.pieces.len(), 3);
    assert!(document.pieces[0].compressed);
    assert_eq!(document.pieces[2].offset, 1042);
    assert_eq!(document.container.bytes, source);
}

#[test]
fn refuses_encrypted_documents_and_out_of_bounds_pieces() {
    assert!(WordDocument::read(&document(0x0100, false)).is_err());
    assert!(WordDocument::read(&document(0, true)).is_err());
}
