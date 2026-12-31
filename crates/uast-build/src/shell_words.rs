use crate::BuildError;

/// Splits one shell command line into words without running a shell.
///
/// Quotes group words and backslash escapes the next character, as a POSIX
/// shell does for simple commands. A line with an unbalanced quote is
/// refused rather than guessed at.
pub fn split_words(line: &str) -> Result<Vec<String>, BuildError> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(character) = chars.next() {
        match quote {
            Some(delimiter) => {
                if character == delimiter {
                    quote = None;
                } else if character == '\\' && delimiter == '"' {
                    match chars.next() {
                        Some(escaped) => current.push(escaped),
                        None => {
                            return Err(BuildError::new(format!(
                                "unfinished escape in command line: {line}"
                            )));
                        }
                    }
                } else {
                    current.push(character);
                }
            }
            None => match character {
                '\'' | '"' => {
                    quote = Some(character);
                    started = true;
                }
                '\\' => match chars.next() {
                    Some(escaped) => {
                        current.push(escaped);
                        started = true;
                    }
                    None => {
                        return Err(BuildError::new(format!(
                            "unfinished escape in command line: {line}"
                        )));
                    }
                },
                character if character.is_whitespace() => {
                    if started {
                        words.push(std::mem::take(&mut current));
                        started = false;
                    }
                }
                character => {
                    current.push(character);
                    started = true;
                }
            },
        }
    }
    if quote.is_some() {
        return Err(BuildError::new(format!(
            "unbalanced quote in command line: {line}"
        )));
    }
    if started {
        words.push(current);
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::split_words;

    #[test]
    fn words_follow_shell_quoting() {
        assert_eq!(
            split_words("cc -DMSG=\"hello world\" -I include 'a b.c'").unwrap(),
            ["cc", "-DMSG=hello world", "-I", "include", "a b.c"]
        );
        assert_eq!(split_words("   ").unwrap(), Vec::<String>::new());
        assert!(split_words("cc \"unfinished").is_err());
        assert!(split_words("cc trailing\\").is_err());
    }
}
