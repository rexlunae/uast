use crate::cmake_argument::CmakeArgument;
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
) -> Result<Vec<CmakeArgument>, BuildError> {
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
        let mut was_quoted = false;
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
                    was_quoted = true;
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
                                let escaped = chars[*index];
                                if escaped != '\n' {
                                    if escaped == '$' || escaped == '\\' {
                                        argument.push('\\');
                                    }
                                    argument.push(escaped);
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
                        let escaped = chars[*index];
                        if escaped != '\n' {
                            if escaped == '$' || escaped == '\\' {
                                argument.push('\\');
                            }
                            argument.push(escaped);
                        }
                        *index += 1;
                    }
                }
                '(' | ')' => {
                    if character == '(' && argument.ends_with('$') {
                        let mut nested = 0usize;
                        while *index < chars.len() {
                            let fragment = chars[*index];
                            argument.push(fragment);
                            *index += 1;
                            match fragment {
                                '(' => nested += 1,
                                ')' => {
                                    nested -= 1;
                                    if nested == 0 {
                                        break;
                                    }
                                }
                                _ => {}
                            }
                        }
                        if nested != 0 {
                            return Err(BuildError::new(format!(
                                "CMakeLists.txt: command {command} has an unterminated $( fragment"
                            )));
                        }
                        continue;
                    }
                    if character == '(' {
                        depth += 1;
                    } else {
                        depth = depth.saturating_sub(1);
                    }
                    if started {
                        arguments.push(CmakeArgument {
                            text: std::mem::take(&mut argument),
                            quoted: was_quoted,
                        });
                        started = false;
                        was_quoted = false;
                    }
                    arguments.push(CmakeArgument::unquoted(character.to_string()));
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
            arguments.push(CmakeArgument {
                text: argument,
                quoted: was_quoted,
            });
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
        let set_arguments: Vec<&str> = set
            .arguments
            .iter()
            .map(|argument| argument.text.as_str())
            .collect();
        assert_eq!(set_arguments, ["SOURCES", "a b.cpp", "c.cpp"]);
        assert!(set.arguments[1].quoted);
        assert!(!set.arguments[0].quoted);
        let library = &commands[3];
        let library_arguments: Vec<&str> = library
            .arguments
            .iter()
            .map(|argument| argument.text.as_str())
            .collect();
        assert_eq!(library_arguments, ["core", "STATIC", "${SOURCES}"]);
    }

    #[test]
    fn quoted_and_empty_condition_arguments_keep_their_kind() {
        let commands = parse_commands("if(\"${VALUE}\" STREQUAL \"\")\nendif()\n").unwrap();
        let arguments = &commands[0].arguments;
        assert_eq!(arguments.len(), 3);
        assert_eq!(arguments[0].text, "${VALUE}");
        assert!(arguments[0].quoted);
        assert_eq!(arguments[1].text, "STREQUAL");
        assert!(!arguments[1].quoted);
        assert_eq!(arguments[2].text, "");
        assert!(arguments[2].quoted);
    }

    #[test]
    fn nested_parenthesis_arguments_keep_the_closing_parenthesis() {
        let commands = parse_commands("if( ( A OR B ) AND C )\nendif()\n").unwrap();
        let arguments: Vec<&str> = commands[0]
            .arguments
            .iter()
            .map(|argument| argument.text.as_str())
            .collect();
        assert_eq!(arguments, ["(", "A", "OR", "B", ")", "AND", "C"]);
    }

    #[test]
    fn unquoted_dollar_parenthesis_arguments_stay_whole() {
        let commands = parse_commands("f($(NAME))\n").unwrap();
        let arguments: Vec<(&str, bool)> = commands[0]
            .arguments
            .iter()
            .map(|argument| (argument.text.as_str(), argument.quoted))
            .collect();
        assert_eq!(arguments, [("$(NAME)", false)]);
    }

    #[test]
    fn parentheses_adjacent_to_quoted_operands_are_separate_unquoted_arguments() {
        let commands = parse_commands("if((\"ON\"))\nendif()\n").unwrap();
        let arguments: Vec<(&str, bool)> = commands[0]
            .arguments
            .iter()
            .map(|argument| (argument.text.as_str(), argument.quoted))
            .collect();
        assert_eq!(arguments, [("(", false), ("ON", true), (")", false)]);
    }
}
