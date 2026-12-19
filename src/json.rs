//! A small JSON reader: enough for rpcd arguments and the status answers of
//! tailscaled and dockerd.

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.members().iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn members(&self) -> &[(String, Value)] {
        match self {
            Value::Object(m) => m,
            _ => &[],
        }
    }

    pub fn items(&self) -> &[Value] {
        match self {
            Value::Array(a) => a,
            _ => &[],
        }
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn is_true(&self) -> bool {
        *self == Value::Bool(true)
    }
}

/// Deeper nesting than any real answer: refuse rather than overflow the stack.
const DEPTH: u8 = 32;

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<char> {
        let rest = &self.text[self.at..];
        let trimmed = rest.trim_start();
        self.at += rest.len() - trimmed.len();
        trimmed.chars().next()
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.at += c.len_utf8();
        }
        found
    }

    fn raw(&mut self) -> Option<char> {
        let c = self.text[self.at..].chars().next()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn hex(&mut self) -> Option<u32> {
        let digits = self.text.get(self.at..self.at + 4)?;
        self.at += 4;
        u32::from_str_radix(digits, 16).ok()
    }

    fn string(&mut self) -> Option<String> {
        if !self.eat('"') {
            return None;
        }
        let mut out = String::new();
        loop {
            match self.raw()? {
                '"' => return Some(out),
                '\\' => match self.raw()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' | 'b' | 'f' => {}
                    'u' => {
                        let mut code = self.hex()?;
                        // A surrogate pair: names with emoji.
                        if (0xd800..0xdc00).contains(&code) && self.text[self.at..].starts_with("\\u") {
                            self.at += 2;
                            let low = self.hex()?;
                            code = 0x10000 + ((code - 0xd800) << 10) + (low.wrapping_sub(0xdc00) & 0x3ff);
                        }
                        out.extend(char::from_u32(code));
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
    }

    fn value(&mut self, depth: u8) -> Option<Value> {
        let depth = depth.checked_sub(1)?;
        match self.peek()? {
            '"' => self.string().map(Value::String),
            '{' => {
                self.eat('{');
                let mut members = Vec::new();
                while !self.eat('}') {
                    let key = self.string()?;
                    if !self.eat(':') {
                        return None;
                    }
                    members.push((key, self.value(depth)?));
                    if !self.eat(',') {
                        return self.eat('}').then_some(Value::Object(members));
                    }
                }
                Some(Value::Object(members))
            }
            '[' => {
                self.eat('[');
                let mut items = Vec::new();
                while !self.eat(']') {
                    items.push(self.value(depth)?);
                    if !self.eat(',') {
                        return self.eat(']').then_some(Value::Array(items));
                    }
                }
                Some(Value::Array(items))
            }
            _ => {
                let rest = &self.text[self.at..];
                let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || "+-.".contains(c))).unwrap_or(rest.len());
                let word = &rest[..end];
                self.at += end;
                match word {
                    "true" => Some(Value::Bool(true)),
                    "false" => Some(Value::Bool(false)),
                    "null" => Some(Value::Null),
                    _ => word.parse().ok().map(Value::Number),
                }
            }
        }
    }
}

pub fn parse(text: &str) -> Option<Value> {
    Reader { text, at: 0 }.value(DEPTH)
}
