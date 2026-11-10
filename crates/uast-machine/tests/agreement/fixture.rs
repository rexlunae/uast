/// One target's encodings, read from its fixture.
pub struct Fixture {
    pub bytes: Vec<u8>,
    pub lengths: Vec<usize>,
    pub text: String,
}

impl Fixture {
    /// The fixture `name`, leaving out the encodings listed in `gaps`.
    pub fn read(name: &str, gaps: &[&str]) -> Self {
        let path = format!("{}/tests/fixtures/{name}.enc", env!("CARGO_MANIFEST_DIR"));
        let source = std::fs::read_to_string(&path).expect("fixture");
        let mut fixture = Self {
            bytes: Vec::new(),
            lengths: Vec::new(),
            text: String::new(),
        };
        for line in source.lines() {
            let (hex, text) = line.split_once('\t').expect("hex<TAB>text");
            if gaps.contains(&hex) {
                continue;
            }
            let before = fixture.bytes.len();
            fixture.bytes.extend(bytes(hex));
            fixture.lengths.push(fixture.bytes.len() - before);
            fixture.text.push_str(text);
            fixture.text.push('\n');
        }
        assert!(!fixture.lengths.is_empty(), "{name} has instructions");
        fixture
    }
}

/// The bytes a fixture writes as space-separated hex.
pub fn bytes(hex: &str) -> Vec<u8> {
    hex.split(' ')
        .map(|byte| u8::from_str_radix(byte, 16).expect("hex byte"))
        .collect()
}
