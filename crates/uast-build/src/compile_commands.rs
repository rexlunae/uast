use crate::BuildError;
use crate::compile_command::CompileCommand;
use crate::shell_words::split_words;
use std::path::Path;

/// Reads the entries of a `compile_commands.json` document.
pub fn parse_compile_commands(text: &str) -> Result<Vec<CompileCommand>, BuildError> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|error| {
        BuildError::new(format!("compile_commands.json is not valid JSON: {error}"))
    })?;
    let entries = value.as_array().ok_or_else(|| {
        BuildError::new("compile_commands.json must be a JSON array of compile commands")
    })?;
    let mut commands = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let object = entry.as_object().ok_or_else(|| {
            BuildError::new(format!(
                "compile_commands.json entry {index} is not a JSON object"
            ))
        })?;
        let directory = object
            .get("directory")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(".");
        let file = object
            .get("file")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| {
                BuildError::new(format!(
                    "compile_commands.json entry {index} has no string \"file\""
                ))
            })?;
        let output = object
            .get("output")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string);
        let arguments = if let Some(arguments) = object.get("arguments") {
            let array = arguments.as_array().ok_or_else(|| {
                BuildError::new(format!(
                    "compile_commands.json entry {index} has a non-array \"arguments\""
                ))
            })?;
            array
                .iter()
                .enumerate()
                .map(|(word, value)| {
                    value.as_str().map(str::to_string).ok_or_else(|| {
                        BuildError::new(format!(
                            "compile_commands.json entry {index} argument {word} is not a string"
                        ))
                    })
                })
                .collect::<Result<Vec<_>, _>>()?
        } else if let Some(command) = object.get("command").and_then(serde_json::Value::as_str) {
            split_words(command).map_err(|error| {
                BuildError::new(format!("compile_commands.json entry {index}: {error}"))
            })?
        } else {
            return Err(BuildError::new(format!(
                "compile_commands.json entry {index} has neither \"arguments\" nor \"command\""
            )));
        };
        commands.push(CompileCommand::new(directory, file, arguments, output));
    }
    Ok(commands)
}

/// Reads a `compile_commands.json` file.
pub fn read_compile_commands(path: &Path) -> Result<Vec<CompileCommand>, BuildError> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| BuildError::new(format!("cannot read {}: {error}", path.display())))?;
    let mut commands = parse_compile_commands(&text)
        .map_err(|error| BuildError::new(format!("{}: {error}", path.display())))?;
    let database_directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf);
    if let Some(directory) = &database_directory {
        for command in &mut commands {
            command.database_directory = Some(directory.clone());
        }
    }
    Ok(commands)
}

#[cfg(test)]
mod tests {
    use super::parse_compile_commands;

    #[test]
    fn both_arguments_and_command_strings_are_read() {
        let text = r#"[
            {"directory": "/work", "file": "a.c", "arguments": ["cc", "-DFOO=1", "-c", "a.c"]},
            {"directory": "/work", "file": "b.c", "command": "cc -I inc -DTWO=2 -c b.c", "output": "b.o"}
        ]"#;
        let commands = parse_compile_commands(text).unwrap();
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0].file, "a.c");
        assert_eq!(commands[0].arguments[1], "-DFOO=1");
        assert_eq!(
            commands[1].arguments,
            ["cc", "-I", "inc", "-DTWO=2", "-c", "b.c"]
        );
        assert_eq!(commands[1].output.as_deref(), Some("b.o"));
        assert!(parse_compile_commands("{}").is_err());
        assert!(parse_compile_commands(r#"[{"file":"a.c"}]"#).is_err());
    }
}
