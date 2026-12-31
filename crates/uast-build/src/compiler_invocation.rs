use crate::shell_words::split_words;
use crate::{BuildError, CompiledLanguage};

/// Value-taking options whose argument stays beside them in the flags.
const VALUE_FLAGS: [&str; 25] = [
    "-include",
    "-imacros",
    "-include-pch",
    "-MF",
    "-MT",
    "-MQ",
    "-target",
    "-arch",
    "-B",
    "-Xclang",
    "-Xlinker",
    "-Xassembler",
    "-Xpreprocessor",
    "-resource-dir",
    "-fplugin",
    "-isysroot",
    "--sysroot",
    "-working-directory",
    "-dependency-file",
    "-serialize-diagnostics",
    "-U",
    "-L",
    "-l",
    "-iquote",
    "-idirafter",
];

/// The wrapped tools a compile command may put before the compiler.
const WRAPPERS: [&str; 6] = ["env", "ccache", "sccache", "distcc", "icecc", "time"];

/// What a compiler command line says: the compiler, its flags, the inputs
/// it reads and the outputs it writes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompilerInvocation {
    /// The compiler program as written (a bare name or a path).
    pub compiler: String,
    /// Include directories, in search order, as written.
    pub includes: Vec<String>,
    /// Preprocessor definitions (`NAME` or `NAME=value`).
    pub defines: Vec<String>,
    /// Compiler flags, in the order the compiler sees them.
    pub flags: Vec<String>,
    /// Input files, as written.
    pub inputs: Vec<String>,
    /// Output files named with `-o`, as written.
    pub outputs: Vec<String>,
    /// The language forced with `-x` or read from the first input.
    pub language: Option<CompiledLanguage>,
    /// Whether the command compiles without linking (`-c`).
    pub compile_only: bool,
    /// Whether the command builds a shared library (`-shared`).
    pub shared: bool,
}

impl CompilerInvocation {
    /// Reads one compiler command line as a shell line without running a
    /// shell.
    pub fn from_command_line(line: &str) -> Result<Self, BuildError> {
        let words = split_words(line)?;
        Self::parse(&words)
    }

    /// Reads the words of one compiler command line.
    pub fn parse(words: &[String]) -> Result<Self, BuildError> {
        let mut index = 0;
        while index < words.len() && is_assignment(&words[index]) {
            index += 1;
        }
        while index < words.len() && is_wrapper(&words[index]) {
            let wrapper = wrapper_name(&words[index]);
            index += 1;
            if wrapper == "env" {
                while index < words.len() && is_assignment(&words[index]) {
                    index += 1;
                }
            }
        }
        let Some(compiler) = words.get(index) else {
            return Err(BuildError::new("compile command has no compiler"));
        };
        let mut invocation = Self {
            compiler: compiler.clone(),
            ..Self::default()
        };
        index += 1;
        while index < words.len() {
            let word = &words[index];
            if word == "-c" {
                invocation.compile_only = true;
                index += 1;
                continue;
            }
            if word == "-shared" {
                invocation.shared = true;
                invocation.flags.push(word.clone());
                index += 1;
                continue;
            }
            if let Some(value) = word.strip_prefix("-D") {
                if value.is_empty() {
                    index += 1;
                    if let Some(value) = words.get(index) {
                        invocation.defines.push(value.clone());
                    }
                } else {
                    invocation.defines.push(value.to_string());
                }
                index += 1;
                continue;
            }
            if let Some(value) = word.strip_prefix("-I") {
                if value.is_empty() {
                    index += 1;
                    if let Some(value) = words.get(index) {
                        invocation.includes.push(value.clone());
                    }
                } else {
                    invocation.includes.push(value.to_string());
                }
                index += 1;
                continue;
            }
            if word == "-isystem" || word == "-iquote" || word == "-idirafter" {
                index += 1;
                if let Some(value) = words.get(index) {
                    invocation.includes.push(value.clone());
                }
                index += 1;
                continue;
            }
            if let Some(value) = word
                .strip_prefix("-isystem")
                .or_else(|| word.strip_prefix("-iquote"))
                .or_else(|| word.strip_prefix("-idirafter"))
                .filter(|value| !value.is_empty())
            {
                invocation.includes.push(value.to_string());
                index += 1;
                continue;
            }
            if word == "-o" {
                index += 1;
                if let Some(value) = words.get(index) {
                    invocation.outputs.push(value.clone());
                }
                index += 1;
                continue;
            }
            if let Some(value) = word.strip_prefix("-o").filter(|value| !value.is_empty()) {
                invocation.outputs.push(value.to_string());
                index += 1;
                continue;
            }
            if word == "-x" {
                index += 1;
                if let Some(value) = words.get(index) {
                    invocation.language = CompiledLanguage::from_name(value);
                }
                index += 1;
                continue;
            }
            if let Some(value) = word.strip_prefix("-x").filter(|value| !value.is_empty()) {
                invocation.language = CompiledLanguage::from_name(value);
                index += 1;
                continue;
            }
            if is_value_flag(word) {
                invocation.flags.push(word.clone());
                if index + 1 < words.len() {
                    index += 1;
                    invocation.flags.push(words[index].clone());
                }
                index += 1;
                continue;
            }
            if word.starts_with('-') {
                invocation.flags.push(word.clone());
            } else {
                invocation.inputs.push(word.clone());
            }
            index += 1;
        }
        if invocation.language.is_none() {
            invocation.language = invocation
                .inputs
                .iter()
                .find_map(|input| CompiledLanguage::of_path(std::path::Path::new(input)));
        }
        Ok(invocation)
    }
}

fn is_assignment(word: &str) -> bool {
    !word.starts_with('-')
        && word
            .split_once('=')
            .is_some_and(|(name, _)| !name.is_empty() && name.chars().all(is_shell_name_char))
}

fn is_shell_name_char(character: char) -> bool {
    character == '_' || character.is_ascii_alphanumeric()
}

fn wrapper_name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn is_wrapper(word: &str) -> bool {
    WRAPPERS.contains(&wrapper_name(word))
}

fn is_value_flag(word: &str) -> bool {
    VALUE_FLAGS.contains(&word)
}

#[cfg(test)]
mod tests {
    use super::CompilerInvocation;
    use crate::CompiledLanguage;

    #[test]
    fn a_compile_command_is_split_into_typed_parts() {
        let invocation = CompilerInvocation::from_command_line(
            "/usr/bin/ccache g++ -std=c++17 -DAPP=1 -I include -Iinc -isystem /usr/include \
             -Wall -c -o build/main.o src/main.cpp",
        )
        .unwrap();
        assert_eq!(invocation.compiler, "g++");
        assert_eq!(invocation.defines, ["APP=1"]);
        assert_eq!(invocation.includes, ["include", "inc", "/usr/include"]);
        assert_eq!(invocation.flags, ["-std=c++17", "-Wall"]);
        assert_eq!(invocation.inputs, ["src/main.cpp"]);
        assert_eq!(invocation.outputs, ["build/main.o"]);
        assert_eq!(invocation.language, Some(CompiledLanguage::Cpp));
        assert!(invocation.compile_only);
    }

    #[test]
    fn a_link_command_keeps_its_libraries_and_inputs() {
        let invocation =
            CompilerInvocation::from_command_line("cc -o app main.o util.o -L build -lm").unwrap();
        assert_eq!(invocation.outputs, ["app"]);
        assert_eq!(invocation.inputs, ["main.o", "util.o"]);
        assert_eq!(invocation.flags, ["-L", "build", "-lm"]);
        assert!(!invocation.compile_only);
    }
}
