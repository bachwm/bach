const DEEPEST: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    Text(String),
    Number(i64),
    Truth(bool),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
    Other,
}

impl Json {
    pub fn read(text: &str) -> Option<Json> {
        let (value, rest) = value(text, 0)?;
        rest.trim_start().is_empty().then_some(value)
    }

    pub fn get(&self, name: &str) -> Option<&Json> {
        let Json::Object(members) = self else {
            return None;
        };
        let mut members = members.iter();
        members
            .find(|(known, _)| known == name)
            .map(|(_, value)| value)
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Json::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<i64> {
        match self {
            Json::Number(number) => Some(*number),
            _ => None,
        }
    }

    pub fn truth(&self) -> Option<bool> {
        match self {
            Json::Truth(truth) => Some(*truth),
            _ => None,
        }
    }

    pub fn list(&self) -> &[Json] {
        match self {
            Json::List(list) => list,
            _ => &[],
        }
    }
}

fn value(text: &str, depth: usize) -> Option<(Json, &str)> {
    let text = text.trim_start();
    if depth > DEEPEST {
        return None;
    }
    if text.starts_with('"') {
        let (read, rest) = string(text)?;
        return Some((Json::Text(read), rest));
    }
    if let Some(mut rest) = text.strip_prefix('[') {
        let mut list = Vec::new();
        if let Some(rest) = rest.trim_start().strip_prefix(']') {
            return Some((Json::List(list), rest));
        }
        loop {
            let (one, after) = value(rest, depth + 1)?;
            list.push(one);
            let after = after.trim_start();
            if let Some(after) = after.strip_prefix(']') {
                return Some((Json::List(list), after));
            }
            rest = after.strip_prefix(',')?;
        }
    }
    if let Some(mut rest) = text.strip_prefix('{') {
        let mut members = Vec::new();
        if let Some(rest) = rest.trim_start().strip_prefix('}') {
            return Some((Json::Object(members), rest));
        }
        loop {
            let (name, after) = string(rest.trim_start())?;
            let after = after.trim_start().strip_prefix(':')?;
            let (one, after) = value(after, depth + 1)?;
            members.push((name, one));
            let after = after.trim_start();
            if let Some(after) = after.strip_prefix('}') {
                return Some((Json::Object(members), after));
            }
            rest = after.strip_prefix(',')?;
        }
    }
    let words = [
        ("null", Json::Other),
        ("true", Json::Truth(true)),
        ("false", Json::Truth(false)),
    ];
    for (word, meant) in words {
        if let Some(rest) = text.strip_prefix(word) {
            return Some((meant, rest));
        }
    }
    let plain = |letter: char| letter.is_ascii_digit() || "+-.eE".contains(letter);
    let end = text
        .find(|letter: char| !plain(letter))
        .unwrap_or(text.len());
    let (number, rest) = text.split_at_checked(end)?;
    let number = match number.parse() {
        Ok(number) => Json::Number(number),
        Err(_) => number.parse::<f64>().ok().map(|_| Json::Other)?,
    };
    Some((number, rest))
}

fn string(text: &str) -> Option<(String, &str)> {
    let text = text.strip_prefix('"')?;
    let mut read = String::new();
    let mut letters = text.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '"' => return Some((read, text.get(at + 1..)?)),
            '\\' => {
                let (_, escaped) = letters.next()?;
                read.push(match escaped {
                    '"' | '\\' | '/' => escaped,
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'u' => {
                        let mut code = 0;
                        for _ in 0..4 {
                            let (_, digit) = letters.next()?;
                            code = code * 16 + digit.to_digit(16)?;
                        }
                        char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
                    }
                    _ => return None,
                });
            }
            letter => read.push(letter),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_bach_writes_is_read() {
        let read = Json::read(
            r#" {"windows":[{"title":"a \"b\" \u00e9\\", "seen":{"x":-5}},{"seen":null}],"more":0,"scale":1.5,"yes":true,"none":[],"empty":{}} "#,
        )
        .unwrap();
        let windows = read.get("windows").unwrap().list();
        let title = windows[0].get("title").and_then(Json::text);
        assert_eq!(title, Some("a \"b\" é\\"));
        let seen = windows[0].get("seen").unwrap();
        assert_eq!(seen.get("x").and_then(Json::number), Some(-5));
        assert_eq!(windows[1].get("seen"), Some(&Json::Other));
        assert_eq!(read.get("scale"), Some(&Json::Other));
        assert_eq!(read.get("yes").and_then(Json::truth), Some(true));
        assert_eq!(read.get("more").and_then(Json::truth), None);
        assert_eq!(read.get("title"), None);
    }

    #[test]
    fn what_is_broken_or_too_deep_is_refused() {
        let deep = format!("{}{}", "[".repeat(40), "]".repeat(40));
        let broken = [
            "", "{", "[1", "[1 2]", "{\"a\"}", "\"a", "\"\\x\"", "nul", "1 2", "{1:2}", &deep,
        ];
        for text in broken {
            assert_eq!(Json::read(text), None, "{text}");
        }
    }
}
