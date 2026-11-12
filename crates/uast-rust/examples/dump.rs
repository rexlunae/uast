fn main() {
    let path = std::env::args().nth(1).unwrap();
    print!(
        "{}",
        uast_rust::dump(&std::fs::read_to_string(path).unwrap())
    );
}
