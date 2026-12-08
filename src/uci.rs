//! Minimal reader of /etc/config files (committed state only).

#[derive(Default, Debug)]
pub struct Section {
    pub kind: String,
    pub name: String,
    pub options: Vec<(String, String)>,
}

impl Section {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.options.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// All values of a `list`, or the space separated words of an `option`.
    pub fn list(&self, key: &str) -> Vec<&str> {
        self.options.iter().filter(|(k, _)| k == key).flat_map(|(_, v)| v.split_whitespace()).collect()
    }
}

/// Splits a line into words, honouring quotes, backslashes and comments.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('\''), c) => word.push(c),
            (_, '\\') => {
                if let Some(next) = chars.next() {
                    word.push(next);
                    started = true;
                }
            }
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, '#') if !started => break,
            (None, c) if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(word);
    }
    out
}

pub fn parse(text: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for line in text.lines() {
        let w = words(line);
        match (w.first().map(String::as_str), w.get(1), w.get(2)) {
            (Some("config"), Some(kind), name) => sections.push(Section {
                kind: kind.clone(),
                name: name.cloned().unwrap_or_default(),
                options: Vec::new(),
            }),
            (Some("option" | "list"), Some(key), Some(value)) => {
                if let Some(s) = sections.last_mut() {
                    s.options.push((key.clone(), value.clone()));
                }
            }
            _ => {}
        }
    }
    sections
}
