//! Reads a pickle and writes it again, to stdout: `repickle FILE [PROTOCOL]`.
use std::io::Write;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a pickle file");
    let protocol = args
        .next()
        .map(|p| uast_pickle::Protocol::new(p.parse().expect("a number")).expect("a protocol"));
    let data = std::fs::read(path).expect("the file");
    let parsed = uast_pickle::PickleParser::read(&data).expect("a pickle");
    let out = uast_pickle::PickleWriter::write(&parsed.tree, protocol).expect("writes");
    std::io::stdout().write_all(&out).unwrap();
}
