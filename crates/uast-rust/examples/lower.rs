fn main() {
    let path = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let file = uast_rust::SourceFile {
        path,
        text,
        owns_directory: true,
    };
    let program = uast_rust::lower_crate(&file, &mut |_| None).unwrap();
    println!("{:#?}", program.body);
    for f in &program.functions {
        println!("fn {} {:#?}", f.name, f.body);
    }
}
