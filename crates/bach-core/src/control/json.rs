use std::fmt::Write as _;

pub fn text(out: &mut String, value: &str) {
    out.push('"');
    for letter in value.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{2028}' | '\u{2029}' => {
                let _ = write!(out, "\\u{:04x}", u32::from(letter));
            }
            letter if letter.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(letter));
            }
            letter => out.push(letter),
        }
    }
    out.push('"');
}

pub struct Object<'a> {
    out: &'a mut String,
    more: bool,
}

pub struct List<'a> {
    out: &'a mut String,
    more: bool,
}

pub fn object(out: &mut String, fill: impl FnOnce(&mut Object<'_>)) {
    out.push('{');
    let mut object = Object { out, more: false };
    fill(&mut object);
    out.push('}');
}

pub fn list(out: &mut String, fill: impl FnOnce(&mut List<'_>)) {
    out.push('[');
    let mut list = List { out, more: false };
    fill(&mut list);
    out.push(']');
}

fn comma(out: &mut String, more: &mut bool) {
    if std::mem::replace(more, true) {
        out.push(',');
    }
}

impl Object<'_> {
    fn name(&mut self, name: &str) -> &mut String {
        comma(self.out, &mut self.more);
        text(self.out, name);
        self.out.push(':');
        self.out
    }

    pub fn text(&mut self, name: &str, value: Option<&str>) {
        let out = self.name(name);
        match value {
            Some(value) => text(out, value),
            None => out.push_str("null"),
        }
    }

    pub fn number<N: Into<i128>>(&mut self, name: &str, value: Option<N>) {
        let out = self.name(name);
        match value {
            Some(value) => {
                let _ = write!(out, "{}", value.into());
            }
            None => out.push_str("null"),
        }
    }

    pub fn count(&mut self, name: &str, value: usize) {
        self.number(name, u64::try_from(value).ok());
    }

    pub fn yes(&mut self, name: &str, value: bool) {
        self.name(name)
            .push_str(if value { "true" } else { "false" });
    }

    pub fn object(&mut self, name: &str, fill: impl FnOnce(&mut Object<'_>)) {
        object(self.name(name), fill);
    }

    pub fn maybe<T>(
        &mut self,
        name: &str,
        value: Option<T>,
        fill: impl FnOnce(&mut Object<'_>, T),
    ) {
        match value {
            Some(value) => self.object(name, |object| fill(object, value)),
            None => self.name(name).push_str("null"),
        }
    }

    pub fn list(&mut self, name: &str, fill: impl FnOnce(&mut List<'_>)) {
        list(self.name(name), fill);
    }
}

impl List<'_> {
    pub fn text(&mut self, value: &str) {
        comma(self.out, &mut self.more);
        text(self.out, value);
    }

    pub fn number<N: Into<i128>>(&mut self, value: N) {
        comma(self.out, &mut self.more);
        let _ = write!(self.out, "{}", value.into());
    }

    pub fn object(&mut self, fill: impl FnOnce(&mut Object<'_>)) {
        comma(self.out, &mut self.more);
        object(self.out, fill);
    }
}
