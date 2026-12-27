use crate::cmake_command::CmakeCommand;
use uast_build::BuildError;

/// Reads the command invocations of a `CMakeLists.txt` file.
pub(crate) fn parse_commands(text: &str) -> Result<Vec<CmakeCommand>, BuildError> {
    let chars: Vec<char> = text.chars().collect();
    let mut commands = Vec::new();
    let mut index = 0;
    loop {
        skip_trivia(&chars, &mut index);
        if index >= chars.len() {
            break;
        }
        let start = index;
        while index < chars.len() && (chars[index].is_alphanumeric() || chars[index] == '_') {
            index += 1;
        }
        if index == start {
            index += 1;
            continue;
        }
        let name: String = chars[start..index].iter().collect();
        skip_trivia(&chars, &mut index);
        if index >= chars.len() || chars[index] != '(' {
            continue;
        }
        index += 1;
        let arguments = parse_arguments(&chars, &mut index, &name)?;
        commands.push(CmakeCommand { name, arguments });
    }
    Ok(commands)
}

fn skip_trivia(chars: &[char], index: &mut usize) {
    while *index < chars.len() {
        if chars[*index].is_whitespace() {
            *index += 1;
        } else if chars[*index] == '#' {
            while *index < chars.len() && chars[*index] != '\n' {
                *index += 1;
            }
        } else {
            break;
        }
    }
}

fn parse_arguments(
    chars: &[char],
    index: &mut usize,
    command: &str,
) -> Result<Vec<String>, BuildError> {
    let mut arguments = Vec::new();
    let mut depth = 1usize;
    loop {
        skip_trivia(chars, index);
        if *index >= chars.len() {
            return Err(BuildError::new(format!(
                "CMakeLists.txt: command {command} has no closing ')'"
            )));
        }
        if chars[*index] == ')' && depth == 1 {
            *index += 1;
            return Ok(arguments);
        }
        let mut argument = String::new();
        let mut started = false;
        while *index < chars.len() {
            let character = chars[*index];
            if character.is_whitespace() || character == '#' {
                break;
            }
            if character == ')' && depth == 1 {
                break;
            }
            match character {
                '"' => {
                    started = true;
                    *index += 1;
                    while *index < chars.len() {
                        let quoted = chars[*index];
                        if quoted == '"' {
                            *index += 1;
                            break;
                        }
                        if quoted == '\\' {
                            *index += 1;
                            if *index < chars.len() {
                                if chars[*index] != '\n' {
                                    argument.push(chars[*index]);
                                }
                                *index += 1;
                            }
                        } else {
                            argument.push(quoted);
                            *index += 1;
                        }
                    }
                }
                '\\' => {
                    started = true;
                    *index += 1;
                    if *index < chars.len() {
                        if chars[*index] != '\n' {
                            argument.push(chars[*index]);
                        }
                        *index += 1;
                    }
                }
                '(' => {
                    depth += 1;
                    started = true;
                    argument.push(character);
                    *index += 1;
                }
                ')' => {
                    depth = depth.saturating_sub(1);
                    argument.push(character);
                    *index += 1;
                }
                character => {
                    argument.push(character);
                    started = true;
                    *index += 1;
                }
            }
        }
        if started {
            arguments.push(argument);
        } else if *index < chars.len() && chars[*index] == ')' && depth == 1 {
            *index += 1;
            return Ok(arguments);
        } else {
            skip_trivia(chars, index);
            if *index < chars.len() && chars[*index] == ')' && depth == 1 {
                *index += 1;
                return Ok(arguments);
            }
            if *index >= chars.len() {
                return Err(BuildError::new(format!(
                    "CMakeLists.txt: command {command} has no closing ')'"
                )));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_commands;

    #[test]
    fn commands_read_quotes_comments_and_subdirectories() {
        let text = r#"
# a comment
cmake_minimum_required(VERSION 3.20)
project(demo CXX)
set(SOURCES "a b.cpp" c.cpp) # trailing
add_library(core STATIC ${SOURCES})
if(NOT (A OR B))
  message(STATUS "ok")
endif()
"#;
        let commands = parse_commands(text).unwrap();
        let names: Vec<&str> = commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "cmake_minimum_required",
                "project",
                "set",
                "add_library",
                "if",
                "message",
                "endif"
            ]
        );
        let set = &commands[2];
        assert_eq!(set.arguments, ["SOURCES", "a b.cpp", "c.cpp"]);
        let library = &commands[3];
        assert_eq!(library.arguments, ["core", "STATIC", "${SOURCES}"]);
    }
}
