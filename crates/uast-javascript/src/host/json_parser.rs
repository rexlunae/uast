use uast_eval::{Map, Value};

/// `JSON.parse(text)`.
pub(crate) fn parse(text: &str) -> Result<Value, String> {
    let mut parser = Parser {
        bytes: text.as_bytes(),
        at: 0,
    };
    let value = parser.value()?;
    parser.space();
    if parser.at < parser.bytes.len() {
        return Err("trailing characters after JSON value".into());
    }
    Ok(value)
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.at < self.bytes.len() && self.bytes[self.at].is_ascii_whitespace() {
            self.at += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn value(&mut self) -> Result<Value, String> {
        self.space();
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => Ok(Value::str(self.string()?)),
            Some(b't') => {
                self.word("true")?;
                Ok(Value::Bool(true))
            }
            Some(b'f') => {
                self.word("false")?;
                Ok(Value::Bool(false))
            }
            Some(b'n') => {
                self.word("null")?;
                Ok(Value::None)
            }
            Some(_) => self.number(),
            None => Err("unexpected end of JSON".into()),
        }
    }

    fn word(&mut self, word: &str) -> Result<(), String> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(())
        } else {
            Err(format!("expected {word}"))
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.at += 1;
        let mut out = String::new();
        while let Some(byte) = self.peek() {
            match byte {
                b'"' => {
                    self.at += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.at += 1;
                    let escaped = self
                        .peek()
                        .ok_or_else(|| "unterminated escape".to_string())?;
                    self.at += 1;
                    match escaped {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let first = self.hex4()?;
                            let code = if is_high_surrogate(first) {
                                if self.peek() == Some(b'\\')
                                    && self.bytes.get(self.at + 1) == Some(&b'u')
                                {
                                    let start = self.at;
                                    self.at += 2;
                                    let second = self.hex4()?;
                                    if is_low_surrogate(second) {
                                        combine_surrogates(first, second)
                                    } else {
                                        self.at = start;
                                        0xfffd
                                    }
                                } else {
                                    0xfffd
                                }
                            } else if is_low_surrogate(first) {
                                0xfffd
                            } else {
                                first as u32
                            };
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        other => {
                            return Err(format!("invalid escape \\{}", char::from(other)));
                        }
                    }
                }
                other if other < 0x80 => {
                    out.push(char::from(other));
                    self.at += 1;
                }
                _ => {
                    let rest = std::str::from_utf8(&self.bytes[self.at..])
                        .map_err(|_| "invalid UTF-8 in JSON string".to_string())?;
                    let character = rest
                        .chars()
                        .next()
                        .ok_or_else(|| "unterminated string".to_string())?;
                    out.push(character);
                    self.at += character.len_utf8();
                }
            }
        }
        Err("unterminated string".into())
    }

    fn hex4(&mut self) -> Result<u16, String> {
        let digits = self
            .bytes
            .get(self.at..self.at + 4)
            .ok_or_else(|| "short unicode escape".to_string())?;
        let text = std::str::from_utf8(digits).map_err(|_| "bad unicode escape".to_string())?;
        let code = u16::from_str_radix(text, 16).map_err(|_| "bad unicode escape".to_string())?;
        self.at += 4;
        Ok(code)
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.at;
        while let Some(byte) = self.peek() {
            if byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E') {
                self.at += 1;
            } else {
                break;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.at])
            .map_err(|_| "bad number".to_string())?;
        if text.is_empty() {
            return Err("expected a JSON value".into());
        }
        if text.contains(['.', 'e', 'E']) {
            text.parse::<f64>()
                .map(Value::Float)
                .map_err(|_| format!("bad number {text}"))
        } else {
            text.parse::<i128>()
                .map(Value::Int)
                .or_else(|_| text.parse::<f64>().map(Value::Float))
                .map_err(|_| format!("bad number {text}"))
        }
    }

    fn array(&mut self) -> Result<Value, String> {
        self.at += 1;
        let mut elements = Vec::new();
        self.space();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Value::list(elements));
        }
        loop {
            elements.push(self.value()?);
            self.space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(Value::list(elements));
                }
                _ => return Err("expected , or ]".into()),
            }
        }
    }

    fn object(&mut self) -> Result<Value, String> {
        self.at += 1;
        let mut map = Map::new();
        self.space();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Value::map(map));
        }
        loop {
            self.space();
            if self.peek() != Some(b'"') {
                return Err("expected an object key".into());
            }
            let key = self.string()?;
            self.space();
            if self.peek() != Some(b':') {
                return Err("expected :".into());
            }
            self.at += 1;
            let value = self.value()?;
            map.insert_str(&key, value);
            self.space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Value::map(map));
                }
                _ => return Err("expected , or }".into()),
            }
        }
    }
}

fn is_high_surrogate(code: u16) -> bool {
    (0xd800..=0xdbff).contains(&code)
}

fn is_low_surrogate(code: u16) -> bool {
    (0xdc00..=0xdfff).contains(&code)
}

fn combine_surrogates(high: u16, low: u16) -> u32 {
    0x10000 + (((high as u32) - 0xd800) << 10) + ((low as u32) - 0xdc00)
}
