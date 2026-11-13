//! Run a script through UAST, without an external Python interpreter.
fn main() {
    let mut args = std::env::args().skip(1);
    let script = args.next().expect("usage: script FILE [ARGS...]");
    let args = args.collect::<Vec<_>>();
    let dir = std::env::current_dir().unwrap();
    let result = std::thread::spawn(move || {
        let mut environment = uast_python::ScriptEnvironment::new(&dir.to_string_lossy());
        environment.native_directory_isolation = true;
        uast_python::ScriptRun::within(&script, &args, environment).unwrap()
    })
    .join()
    .unwrap();
    print!("{}", result.stdout);
    eprint!("{}", result.stderr);
    std::process::exit(result.status);
}
