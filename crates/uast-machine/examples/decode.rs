//! Decodes hex bytes and prints the tree: `cargo run -p uast-machine --example decode -- <isa> <hex> [little|big]`.

use uast_core::{ByteOrder, InstructionSet};
use uast_machine::MachineReader;

fn main() {
    let mut args = std::env::args().skip(1);
    let isa: InstructionSet = args
        .next()
        .expect("an ISA")
        .parse()
        .expect("a registered ISA");
    let hex: String = args.next().expect("hex bytes").split_whitespace().collect();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
        .collect();
    let mut reader = MachineReader::new(isa);
    if let Some(order) = args.next() {
        reader = reader.with_byte_order(ByteOrder::from_name(&order).expect("little or big"));
    }
    match reader.read(&bytes) {
        Ok(tree) => println!(
            "{}",
            serde_json::to_string_pretty(&tree).expect("serializes")
        ),
        Err(error) => eprintln!("{error}"),
    }
}
