use std::path::{Path, PathBuf};
use std::process::Command;
use uast_core::NullProgress;
use uast_translate::{
    BuildLoaderRegistry, FrontendRegistry, TranslateOptions, TranslateRequest, translate,
};

fn temp_dir(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("wave2-go")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn cargo_run(output: &Path, name: &str) -> std::process::Output {
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("wave2-go-run-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let package = scratch.join("package");
    copy_tree(output, &package);
    let manifest = package.join("Cargo.toml");
    let contents = std::fs::read_to_string(&manifest).unwrap();
    if !contents.contains("[workspace]") {
        std::fs::write(&manifest, format!("{contents}\n[workspace]\n")).unwrap();
    }
    let result = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(&manifest)
        .env("CARGO_TARGET_DIR", scratch.join("target"))
        .output()
        .expect("run cargo");
    let _ = std::fs::remove_dir_all(&scratch);
    result
}

fn go_available() -> bool {
    Command::new("go")
        .arg("version")
        .output()
        .is_ok_and(|output| output.status.success())
}

fn go_run(root: &Path) -> Option<std::process::Output> {
    if !go_available() {
        return None;
    }
    write(root, "go.mod", "module fixture\n\ngo 1.21\n");
    Some(
        Command::new("go")
            .args(["run", "."])
            .current_dir(root)
            .output()
            .expect("run go"),
    )
}

fn translate_fixture(name: &str, files: &[(&str, &str)], expected: &str) -> String {
    let root = temp_dir(&format!("{name}-root"));
    let output = temp_dir(&format!("{name}-out"));
    for (path, contents) in files {
        write(&root, path, contents);
    }
    let request = TranslateRequest::new(&root, &output, format!("go_{name}"))
        .with_options(TranslateOptions::default().with_whole_tree(true));
    let outcome = translate(
        &request,
        &FrontendRegistry::builtin(),
        &BuildLoaderRegistry::builtin(),
        &NullProgress,
    )
    .unwrap_or_else(|error| panic!("{name} translates: {error}"));
    let manifest = outcome.contents("Cargo.toml").expect("manifest");
    let actual = cargo_run(&output, name);
    assert_eq!(
        actual.status.code(),
        Some(0),
        "{name} exit status\nstderr:\n{}\nmanifest:\n{manifest}",
        String::from_utf8_lossy(&actual.stderr)
    );
    let stdout = String::from_utf8_lossy(&actual.stdout).to_string();
    assert_eq!(stdout, expected, "{name} stdout\nmanifest:\n{manifest}");
    if let Some(go) = go_run(&root) {
        assert_eq!(
            String::from_utf8_lossy(&go.stdout),
            stdout,
            "{name} differs from go run\ngo stderr:\n{}",
            String::from_utf8_lossy(&go.stderr)
        );
    }
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&output);
    stdout
}

#[test]
fn structs_and_methods_translate_and_run() {
    let source = r#"package main

import "fmt"

type Point struct {
	X int
	Y int
}

func (p Point) Sum() int { return p.X + p.Y }

func (p *Point) Scale(k int) {
	p.X = p.X * k
	p.Y = p.Y * k
}

func main() {
	p := Point{X: 2, Y: 3}
	fmt.Println(p.Sum())
	p.Scale(2)
	fmt.Println(p.Sum(), p.X)
}
"#;
    translate_fixture("structs", &[("main.go", source)], "5\n10 4\n");
}

#[test]
fn structural_interfaces_dispatch() {
    let source = r#"package main

import "fmt"

type Shape interface {
	Area() int
}

type Rect struct {
	W int
	H int
}

func (r Rect) Area() int { return r.W * r.H }

type Square struct {
	S int
}

func (s Square) Area() int { return s.S * s.S }

func total(sh Shape) int { return sh.Area() }

func main() {
	r := Rect{W: 2, H: 3}
	s := Square{S: 4}
	fmt.Println(r.Area(), total(r))
	fmt.Println(s.Area(), total(s))
}
"#;
    translate_fixture("interfaces", &[("main.go", source)], "6 6\n16 16\n");
}

#[test]
fn slices_and_maps_translate_and_run() {
    let source = r#"package main

import "fmt"

func main() {
	xs := []int{1, 2, 3}
	xs = append(xs, 4, 5)
	fmt.Println(len(xs), xs[0], xs[4])
	ys := make([]int, 3)
	ys[1] = 7
	fmt.Println(len(ys), ys[1], ys[2])
	fmt.Println(xs[1:4][0], len(xs[1:4]))
	m := map[string]int{"a": 1, "b": 2}
	m["c"] = 3
	v := m["b"]
	fmt.Println(len(m), v, m["c"])
	v2, ok := m["a"]
	fmt.Println(v2, ok)
	_, missing := m["z"]
	fmt.Println(missing)
	delete(m, "a")
	sum := 0
	for _, val := range m {
		sum += val
	}
	fmt.Println(len(m), sum)
}
"#;
    translate_fixture(
        "containers",
        &[("main.go", source)],
        "5 1 5\n3 7 0\n2 3\n3 2 3\n1 true\nfalse\n2 5\n",
    );
}

#[test]
fn multiple_returns_and_errors_translate_and_run() {
    let source = r#"package main

import (
	"errors"
	"fmt"
)

func div(a int, b int) (int, error) {
	if b == 0 {
		return 0, errors.New("division by zero")
	}
	return a / b, nil
}

func check(n int) (int, error) {
	if n < 0 {
		return 0, fmt.Errorf("negative: %d", n)
	}
	return n * 2, nil
}

func main() {
	q, r := div(17, 5)
	fmt.Println(q, r)
	_, err := div(1, 0)
	if err != nil {
		fmt.Println("error:", err)
	}
	v, err2 := check(4)
	fmt.Println(v, err2 == nil)
	_, err3 := check(-3)
	fmt.Println(err3)
}
"#;
    translate_fixture(
        "results",
        &[("main.go", source)],
        "3 \nerror: division by zero\n8 true\nnegative: -3\n",
    );
}

#[test]
fn defer_runs_in_lifo_order() {
    let source = r#"package main

import "fmt"

func work() {
	defer fmt.Println("first")
	defer fmt.Println("second")
	fmt.Println("body")
}

func main() {
	work()
}
"#;
    translate_fixture("defer", &[("main.go", source)], "body\nsecond\nfirst\n");
}

#[test]
fn goroutines_channels_and_select_translate_and_run() {
    let source = r#"package main

import "fmt"

func sendValue(ch chan int, v int) {
	ch <- v
}

func main() {
	ch := make(chan int, 1)
	go sendValue(ch, 42)
	fmt.Println(<-ch)
	buf := make(chan int, 1)
	buf <- 7
	select {
	case v := <-buf:
		fmt.Println("got", v)
	default:
		fmt.Println("none")
	}
}
"#;
    translate_fixture("concurrency", &[("main.go", source)], "42\ngot 7\n");
}

#[test]
fn multi_file_go_packages_link() {
    let main = r#"package main

import "fmt"

func main() {
	fmt.Println(Greet("Go"), add(2, 3))
}
"#;
    let helper = r#"package main

func Greet(name string) string { return "hi " + name }

func add(a int, b int) int { return a + b }
"#;
    translate_fixture(
        "multifile",
        &[("main.go", main), ("helper.go", helper)],
        "hi Go 5\n",
    );
}

#[test]
fn core_standard_library_models_work() {
    let source = r#"package main

import (
	"fmt"
	"math"
	"sort"
	"strings"
)

func main() {
	s := strings.ToUpper("go")
	fmt.Println(s, strings.Contains("gopher", "go"), strings.HasPrefix("golang", "go"))
	parts := strings.Split("a,b,c", ",")
	fmt.Println(len(parts), parts[0], strings.Join(parts, "-"))
	xs := []int{3, 1, 2}
	sort.Ints(xs)
	fmt.Println(xs[0], xs[1], xs[2])
	fmt.Println(math.Sqrt(16.0), math.Abs(-2.5))
}
"#;
    translate_fixture(
        "stdlib",
        &[("main.go", source)],
        "GO true true\n3 a a-b-c\n1 2 3\n4 2.5\n",
    );
}

#[test]
fn control_flow_globals_bytes_and_formatting_work() {
    let source = r#"package main

import (
	"bytes"
	"fmt"
	"sync"
)

const Limit = 3

var Counter = 10

var mu sync.Mutex

var wg sync.WaitGroup

func classify(n int) string {
	switch {
	case n < 0:
		return "neg"
	case n == 0:
		return "zero"
	default:
		return "pos"
	}
}

func main() {
	mu.Lock()
	wg.Add(1)
	wg.Done()
	wg.Wait()
	mu.Unlock()
	sum := 0
	for i := 0; i < Limit; i++ {
		sum += i
	}
	fmt.Println(sum, Counter)
	Counter = Counter + 5
	fmt.Println(Counter, classify(-2), classify(0), classify(7))
	b := []byte("gopher")
	fmt.Println(bytes.Contains(b, []byte("go")), bytes.Equal(b, []byte("gopher")), string(b[0:3]))
	name := fmt.Sprintf("n=%d", sum)
	fmt.Println(name)
}
"#;
    translate_fixture(
        "control",
        &[("main.go", source)],
        "3 10\n15 neg zero pos\ntrue true gop\nn=3\n",
    );
}
