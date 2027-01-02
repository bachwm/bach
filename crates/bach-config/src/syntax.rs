use crate::MAX_DEPTH;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fault {
    pub at: usize,
    pub message: String,
}

impl Fault {
    fn new(at: usize, message: impl Into<String>) -> Fault {
        Fault {
            at,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    Word(String),
    Text(String),
    Number(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub key: Option<String>,
    pub value: Value,
    pub at: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Node {
    pub name: String,
    pub at: usize,
    pub entries: Vec<Entry>,
    pub children: Option<Vec<Node>>,
}

const WHOLE_DIGITS: usize = 18;
const FRACTION_DIGITS: usize = 9;

fn forbidden(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{8}'
            | '\u{B}'
            | '\u{C}'
            | '\u{E}'..='\u{1F}'
            | '\u{7F}'
            | '\u{85}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

pub(crate) fn in_quotes(text: &str) -> String {
    let mut written = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => written.extend(['\\', c]),
            _ if c.is_control() || forbidden(c) => {
                written.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
            }
            _ => written.push(c),
        }
    }
    written.push('"');
    written
}

fn wide_space(c: char) -> bool {
    matches!(
        c,
        '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

fn ends_a_run(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t'
            | '\n'
            | '\r'
            | '\\'
            | '/'
            | '('
            | ')'
            | '{'
            | '}'
            | ';'
            | '['
            | ']'
            | '"'
            | '#'
            | '='
    )
}

fn code(c: char) -> String {
    format!("U+{:04X}", u32::from(c))
}

fn check_characters(text: &str) -> Result<(), Fault> {
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c == '\u{FEFF}' && at == 0 {
            continue;
        }
        if forbidden(c) {
            return Err(Fault::new(
                at,
                format!("the character {} is not allowed in this file", code(c)),
            ));
        }
        if c == '\r' && !matches!(chars.peek(), Some((_, '\n'))) {
            return Err(Fault::new(
                at,
                "a carriage return (U+000D) must be followed by a line feed",
            ));
        }
    }
    Ok(())
}

pub(crate) fn is_number(run: &str) -> bool {
    let digits = run.strip_prefix('-').unwrap_or(run);
    let (whole, fraction) = match digits.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (digits, None),
    };
    let plain = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !plain(whole) || whole.len() > WHOLE_DIGITS {
        return false;
    }
    if whole.len() > 1 && whole.starts_with('0') {
        return false;
    }
    match fraction {
        Some(fraction) => plain(fraction) && fraction.len() <= FRACTION_DIGITS,
        None => true,
    }
}

fn looks_like_a_number(run: &str) -> bool {
    let unsigned = run.strip_prefix(['-', '+']).unwrap_or(run);
    let after_dot = unsigned.strip_prefix('.').unwrap_or(unsigned);
    after_dot.starts_with(|c: char| c.is_ascii_digit())
}

fn is_word(run: &str) -> bool {
    run.starts_with(|c: char| c.is_ascii_lowercase())
        && run.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Word(String),
    Text(String),
    Number(String),
    Equals,
    Open,
    Close,
    Semi,
    Newline,
    Off,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    kind: Kind,
    at: usize,
    spaced: bool,
    wrapped: Option<usize>,
}

fn on_one_line(token: &Token) -> Result<(), Fault> {
    match token.wrapped {
        Some(at) => Err(Fault::new(
            at,
            "a comment over several lines stands between settings or at the end of one; a setting cannot go on after it",
        )),
        None => Ok(()),
    }
}

struct Lexer<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Lexer<'a> {
        let pos = if text.starts_with('\u{FEFF}') {
            '\u{FEFF}'.len_utf8()
        } else {
            0
        };
        Lexer { text, pos }
    }

    fn rest(&self) -> &'a str {
        self.text.get(self.pos..).unwrap_or("")
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn skip(&mut self, prefix: &str) -> bool {
        if self.rest().starts_with(prefix) {
            self.pos += prefix.len();
            true
        } else {
            false
        }
    }

    fn at_equals(&self) -> bool {
        self.rest().starts_with('=')
    }

    fn next(&mut self) -> Result<Token, Fault> {
        let mut spaced = false;
        let mut wrapped = None;
        loop {
            let at = self.pos;
            let token = move |kind| {
                Ok(Token {
                    kind,
                    at,
                    spaced,
                    wrapped,
                })
            };
            let Some(c) = self.peek() else {
                return token(Kind::End);
            };
            match c {
                ' ' | '\t' => {
                    self.bump();
                    spaced = true;
                }
                '\n' => {
                    self.bump();
                    return token(Kind::Newline);
                }
                '\r' => {
                    self.bump();
                    self.bump();
                    return token(Kind::Newline);
                }
                '/' => {
                    if self.skip("//") {
                        while let Some(c) = self.bump() {
                            if c == '\n' {
                                break;
                            }
                        }
                        return token(Kind::Newline);
                    } else if self.skip("/*") {
                        if self.comment(at)? {
                            wrapped = wrapped.or(Some(at));
                        }
                        spaced = true;
                    } else if self.skip("/-") {
                        return token(Kind::Off);
                    } else {
                        return Err(Fault::new(
                            at,
                            "a `/` is only used in `//`, `/*` and `/-`; write other text in quotes",
                        ));
                    }
                }
                '"' => {
                    let text = self.quoted(at)?;
                    return token(Kind::Text(text));
                }
                '#' => {
                    let text = self.hashed(at)?;
                    return token(Kind::Text(text));
                }
                '=' => {
                    self.bump();
                    return token(Kind::Equals);
                }
                '{' => {
                    self.bump();
                    return token(Kind::Open);
                }
                '}' => {
                    self.bump();
                    return token(Kind::Close);
                }
                ';' => {
                    self.bump();
                    return token(Kind::Semi);
                }
                '(' | ')' => {
                    return Err(Fault::new(
                        at,
                        "type annotations such as `(u8)` are not used in Bach's settings",
                    ));
                }
                '[' | ']' => {
                    return Err(Fault::new(
                        at,
                        format!("`{c}` is not used in Bach's settings; write other text in quotes"),
                    ));
                }
                '\\' => {
                    return Err(Fault::new(
                        at,
                        "a setting is written on one line; `\\` cannot continue it on the next",
                    ));
                }
                _ => {
                    let kind = self.run(at)?;
                    return token(kind);
                }
            }
        }
    }

    fn comment(&mut self, at: usize) -> Result<bool, Fault> {
        let mut depth: usize = 1;
        while depth > 0 {
            if self.skip("/*") {
                depth = depth.saturating_add(1);
            } else if self.skip("*/") {
                depth -= 1;
            } else if self.bump().is_none() {
                return Err(Fault::new(
                    at,
                    "this comment is opened with `/*` and never closed with `*/`",
                ));
            }
        }
        let comment = self.text.get(at..self.pos).unwrap_or("");
        Ok(comment.contains('\n'))
    }

    fn quoted(&mut self, at: usize) -> Result<String, Fault> {
        if self.rest().starts_with("\"\"\"") {
            return Err(Fault::new(
                at,
                "texts over several lines (`\"\"\"`) are not used in Bach's settings",
            ));
        }
        self.bump();
        let mut text = String::new();
        loop {
            let here = self.pos;
            match self.bump() {
                None | Some('\n' | '\r') => {
                    return Err(Fault::new(
                        at,
                        "this text is not closed with `\"` on the line it starts on",
                    ));
                }
                Some('"') => return Ok(text),
                Some('\\') => text.push(self.escape(here)?),
                Some(c) => text.push(c),
            }
        }
    }

    fn escape(&mut self, at: usize) -> Result<char, Fault> {
        let unknown = |at| {
            Fault::new(
                at,
                "after `\\` in a text comes one of `n r t \\ \" b f s` or `u{...}`",
            )
        };
        match self.bump() {
            Some('n') => Ok('\n'),
            Some('r') => Ok('\r'),
            Some('t') => Ok('\t'),
            Some('\\') => Ok('\\'),
            Some('"') => Ok('"'),
            Some('b') => Ok('\u{8}'),
            Some('f') => Ok('\u{C}'),
            Some('s') => Ok(' '),
            Some('u') => {
                if !self.skip("{") {
                    return Err(unknown(at));
                }
                let mut value: u32 = 0;
                let mut digits = 0;
                loop {
                    match self.bump() {
                        Some('}') if digits > 0 => break,
                        Some(c) if digits < 6 => {
                            let digit = c.to_digit(16).ok_or_else(|| unknown(at))?;
                            value = value * 16 + digit;
                            digits += 1;
                        }
                        _ => return Err(unknown(at)),
                    }
                }
                char::from_u32(value)
                    .ok_or_else(|| Fault::new(at, "this `\\u{...}` does not name a character"))
            }
            _ => Err(unknown(at)),
        }
    }

    fn hashed(&mut self, at: usize) -> Result<String, Fault> {
        let mut hashes = 0;
        while self.skip("#") {
            hashes += 1;
        }
        if !self.rest().starts_with('"') {
            let start = self.pos;
            while self.peek().is_some_and(|c| !ends_a_run(c)) {
                self.bump();
            }
            let word = self.text.get(start..self.pos).unwrap_or("");
            return Err(match word {
                "true" | "false" => Fault::new(
                    at,
                    format!(
                        "`#{word}` is not used in Bach's settings; a switch is a word such as `on` or `off`"
                    ),
                ),
                _ => Fault::new(at, format!("`#{word}` is not used in Bach's settings")),
            });
        }
        if self.rest().starts_with("\"\"\"") {
            return Err(Fault::new(
                at,
                "texts over several lines (`\"\"\"`) are not used in Bach's settings",
            ));
        }
        self.bump();
        let mut text = String::new();
        loop {
            match self.bump() {
                None | Some('\n' | '\r') => {
                    return Err(Fault::new(
                        at,
                        "this text is not closed on the line it starts on",
                    ));
                }
                Some('"') => {
                    let closing = self
                        .rest()
                        .bytes()
                        .take(hashes)
                        .take_while(|b| *b == b'#')
                        .count();
                    if closing == hashes {
                        self.pos += hashes;
                        return Ok(text);
                    }
                    text.push('"');
                }
                Some(c) => text.push(c),
            }
        }
    }

    fn run(&mut self, at: usize) -> Result<Kind, Fault> {
        while self.peek().is_some_and(|c| !ends_a_run(c)) {
            self.bump();
        }
        let run = self.text.get(at..self.pos).unwrap_or("");
        if let Some(space) = run.chars().find(|c| wide_space(*c)) {
            return Err(Fault::new(
                at,
                format!(
                    "there is an unusual space ({}) here; use a plain space",
                    code(space)
                ),
            ));
        }
        if is_number(run) {
            return Ok(Kind::Number(run.to_string()));
        }
        if looks_like_a_number(run) {
            return Err(Fault::new(
                at,
                format!(
                    "`{run}` is not a number Bach reads; write plain digits such as `3000` or `1.5`, with at most {WHOLE_DIGITS} digits before the point and {FRACTION_DIGITS} after; a text goes in quotes"
                ),
            ));
        }
        if run == "r" && self.peek().is_some_and(|c| c == '"' || c == '#') {
            return Err(Fault::new(
                at,
                "a raw text written `r\"...\"` is KDL 1; Bach reads KDL 2, where it is written `#\"...\"#`",
            ));
        }
        match run {
            "true" | "false" | "null" => {
                return Err(Fault::new(
                    at,
                    format!(
                        "`{run}` is KDL 1; Bach reads KDL 2, and a switch is a word such as `on` or `off`"
                    ),
                ));
            }
            "inf" | "-inf" | "nan" => {
                return Err(Fault::new(
                    at,
                    format!("`{run}` is not used in Bach's settings"),
                ));
            }
            _ => {}
        }
        if is_word(run) {
            return Ok(Kind::Word(run.to_string()));
        }
        Err(Fault::new(
            at,
            format!(
                "`{run}` must be written in quotes; only lowercase words joined by dashes go without"
            ),
        ))
    }
}

struct Pending {
    node: Node,
    off: bool,
    blocks: bool,
    version: bool,
}

struct Frame {
    nodes: Vec<Node>,
    current: Option<Pending>,
    off: bool,
    at: usize,
}

impl Frame {
    fn new(off: bool, at: usize) -> Frame {
        Frame {
            nodes: Vec::new(),
            current: None,
            off,
            at,
        }
    }

    fn finish(&mut self, pending: Pending) -> Result<(), Fault> {
        if pending.off {
            let one = matches!(
                pending.node.entries.as_slice(),
                [Entry { key: None, value: Value::Number(number), .. }] if number == "1"
            );
            if pending.version && pending.node.name == "kdl-version" && one {
                return Err(Fault::new(
                    pending.node.at,
                    "this file says it is KDL 1; Bach reads KDL 2",
                ));
            }
        } else {
            self.nodes.push(pending.node);
        }
        Ok(())
    }
}

fn value(token: Token) -> Result<Value, Fault> {
    match token.kind {
        Kind::Word(word) => Ok(Value::Word(word)),
        Kind::Text(text) => Ok(Value::Text(text)),
        Kind::Number(number) => Ok(Value::Number(number)),
        _ => Err(Fault::new(token.at, "a value is expected here")),
    }
}

fn entry(lexer: &mut Lexer<'_>, first: Token) -> Result<Entry, Fault> {
    let at = first.at;
    if !lexer.at_equals() {
        return Ok(Entry {
            key: None,
            value: value(first)?,
            at,
        });
    }
    let Kind::Word(key) = first.kind else {
        return Err(Fault::new(
            at,
            "the name before `=` is a lowercase word without quotes",
        ));
    };
    lexer.next()?;
    let second = lexer.next()?;
    if second.spaced || !matches!(second.kind, Kind::Word(_) | Kind::Text(_) | Kind::Number(_)) {
        return Err(Fault::new(
            second.at,
            format!("a value comes right after `{key}=`, with no space"),
        ));
    }
    Ok(Entry {
        key: Some(key),
        value: value(second)?,
        at,
    })
}

fn open(frames: &mut Vec<Frame>, off: bool, at: usize) -> Result<(), Fault> {
    if frames.len() > MAX_DEPTH {
        return Err(Fault::new(
            at,
            format!("blocks are nested more than {MAX_DEPTH} deep"),
        ));
    }
    frames.push(Frame::new(off, at));
    Ok(())
}

fn close(frames: &mut Vec<Frame>, at: usize) -> Result<(), Fault> {
    let stray = || Fault::new(at, "this `}` has no `{` before it");
    if frames.len() < 2 {
        return Err(stray());
    }
    let block = frames.pop().ok_or_else(stray)?;
    let owner = frames
        .last_mut()
        .and_then(|frame| frame.current.as_mut())
        .ok_or_else(stray)?;
    if !block.off {
        owner.node.children = Some(block.nodes);
    }
    Ok(())
}

fn end(frames: Vec<Frame>) -> Result<Vec<Node>, Fault> {
    let mut frames = frames.into_iter();
    let document = frames.next();
    if let Some(block) = frames.next_back() {
        return Err(Fault::new(block.at, "this `{` is never closed with `}`"));
    }
    Ok(document.map(|frame| frame.nodes).unwrap_or_default())
}

pub(crate) fn after_the_value(text: &str, at: usize) -> usize {
    let mut lexer = Lexer { text, pos: at };
    let _ = lexer.next();
    lexer.pos
}

fn walk(text: &str, frames: &mut Vec<Frame>) -> Result<(), Fault> {
    check_characters(text)?;
    let mut lexer = Lexer::new(text);
    let mut started = false;
    loop {
        let token = lexer.next()?;
        let lost = || Fault::new(token.at, "the reader lost its place; please report this");
        let top = frames.len() == 1;
        let frame = frames.last_mut().ok_or_else(lost)?;
        let Some(mut pending) = frame.current.take() else {
            let (name, off) = match token.kind {
                Kind::Newline => continue,
                Kind::End => return Ok(()),
                Kind::Close => {
                    close(frames, token.at)?;
                    continue;
                }
                Kind::Off => {
                    let name = lexer.next()?;
                    on_one_line(&name)?;
                    match name.kind {
                        Kind::Word(word) => ((word, name.at), true),
                        _ => {
                            return Err(Fault::new(
                                token.at,
                                "`/-` switches off the setting, value or block that follows it on the same line",
                            ));
                        }
                    }
                }
                Kind::Word(word) => ((word, token.at), false),
                Kind::Text(_) => {
                    return Err(Fault::new(
                        token.at,
                        "the name of a setting is written without quotes",
                    ));
                }
                Kind::Semi => {
                    return Err(Fault::new(token.at, "this `;` has no setting before it"));
                }
                Kind::Open => {
                    return Err(Fault::new(token.at, "this `{` has no setting before it"));
                }
                Kind::Number(_) | Kind::Equals => {
                    return Err(Fault::new(
                        token.at,
                        "the name of a setting is expected here",
                    ));
                }
            };
            frame.current = Some(Pending {
                node: Node {
                    name: name.0,
                    at: name.1,
                    entries: Vec::new(),
                    children: None,
                },
                off,
                blocks: false,
                version: top && !started,
            });
            started = true;
            continue;
        };
        if !matches!(token.kind, Kind::Newline | Kind::End) {
            on_one_line(&token)?;
        }
        match token.kind {
            Kind::Semi if pending.off => {
                return Err(Fault::new(
                    token.at,
                    format!(
                        "`{}` is switched off with `/-` up to the end of its line; a `;` cannot end it",
                        pending.node.name
                    ),
                ));
            }
            Kind::Newline | Kind::Semi => frame.finish(pending)?,
            Kind::End => {
                frame.finish(pending)?;
                return Ok(());
            }
            Kind::Close => {
                frame.finish(pending)?;
                close(frames, token.at)?;
            }
            Kind::Off => {
                if !token.spaced {
                    return Err(Fault::new(token.at, "a space is missing before this `/-`"));
                }
                let target = lexer.next()?;
                on_one_line(&target)?;
                match target.kind {
                    Kind::Open => {
                        pending.blocks = true;
                        frame.current = Some(pending);
                        open(frames, true, target.at)?;
                    }
                    Kind::Word(_) | Kind::Text(_) | Kind::Number(_) if !pending.blocks => {
                        let read = entry(&mut lexer, target);
                        frame.current = Some(pending);
                        read?;
                    }
                    _ => {
                        return Err(Fault::new(
                            token.at,
                            "`/-` switches off the setting, value or block that follows it on the same line",
                        ));
                    }
                }
            }
            Kind::Open => {
                if pending.node.children.is_some() {
                    return Err(Fault::new(
                        token.at,
                        format!("`{}` already has a block", pending.node.name),
                    ));
                }
                pending.blocks = true;
                pending.node.children = Some(Vec::new());
                frame.current = Some(pending);
                open(frames, false, token.at)?;
            }
            Kind::Word(_) | Kind::Text(_) | Kind::Number(_) => {
                if pending.blocks {
                    return Err(Fault::new(
                        token.at,
                        format!(
                            "after the block of `{}` comes a new line or `;`",
                            pending.node.name
                        ),
                    ));
                }
                if !token.spaced {
                    return Err(Fault::new(token.at, "a space is missing before this value"));
                }
                let read = entry(&mut lexer, token);
                let read = read.map(|entry| pending.node.entries.push(entry));
                frame.current = Some(pending);
                read?;
            }
            Kind::Equals => {
                return Err(Fault::new(
                    token.at,
                    "a property is written `name=value`, with no space around `=`",
                ));
            }
        }
    }
}

pub(crate) fn parse(text: &str) -> Result<Vec<Node>, Fault> {
    let mut frames = vec![Frame::new(false, 0)];
    walk(text, &mut frames)?;
    end(frames)
}

pub(crate) fn nodes_before_a_fault(mut text: &str) -> Vec<Node> {
    let mut frames = vec![Frame::new(false, 0)];
    while let Err(fault) = walk(text, &mut frames)
        && fault.at < text.len()
    {
        text = text.get(..fault.at).unwrap_or("");
        frames = vec![Frame::new(false, 0)];
    }
    let mut inner = None;
    for frame in frames.into_iter().rev() {
        let mut nodes = frame.nodes;
        if let Some(Pending { mut node, .. }) = frame.current.filter(|pending| !pending.off) {
            node.children = inner.or(node.children);
            nodes.push(node);
        }
        inner = (!frame.off).then_some(nodes);
    }
    inner.unwrap_or_default()
}

#[cfg(test)]
mod tests;
