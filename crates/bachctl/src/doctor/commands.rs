use super::machine::last_part;
use super::units::Started;

const AGETTY: &str = "agetty";
const LOGIN: &str = "login";
const KMSCON: &str = "kmscon";
const SHELLS: [&str; 11] = [
    "ash", "bash", "csh", "dash", "elvish", "fish", "ksh", "nu", "sh", "tcsh", "zsh",
];
const THE_TERMINAL: [&str; 2] = ["$TERM", "${TERM}"];
const NO_NEXT_WORD: char = 'L';

pub struct Options {
    pub with_a_value: &'static str,
    pub long: &'static [(&'static str, char)],
}

const OF_AGETTY: Options = Options {
    with_a_value: "aCdfHIlLoPrt",
    long: &[
        ("autologin", 'a'),
        ("chdir", 'C'),
        ("chroot", 'r'),
        ("delay", 'd'),
        ("erase-chars", 'e'),
        ("host", 'H'),
        ("init-string", 'I'),
        ("issue-file", 'f'),
        ("kill-chars", 'k'),
        ("login-options", 'o'),
        ("login-program", 'l'),
        ("nice", 'P'),
        ("timeout", 't'),
    ],
};
const OF_LOGIN: Options = Options {
    with_a_value: "dhrs",
    long: &[("shell", 's')],
};

impl Options {
    fn long_one<'a>(&self, long: &'a str) -> (Option<char>, Option<&'a str>) {
        let (name, value) = match long.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (long, None),
        };
        let mut known = self.long.iter();
        let known = known.find(|(whole, _)| whole.starts_with(name));
        (known.map(|(_, letter)| *letter), value)
    }

    fn read<'a>(&self, words: &[&'a str]) -> Vec<(char, &'a str)> {
        let mut words = words.iter().copied();
        let mut read = Vec::new();
        while let Some(word) = words.next().filter(|word| *word != "--") {
            let (option, attached) = if let Some(long) = word.strip_prefix("--") {
                self.long_one(long)
            } else {
                let letters = word.strip_prefix('-').unwrap_or_default();
                let at = letters.find(|letter| self.with_a_value.contains(letter));
                let (flags, option) = letters.split_at(at.unwrap_or(letters.len()));
                read.extend(flags.chars().map(|flag| (flag, "")));
                let mut letters = option.chars();
                let option = letters.next();
                (
                    option,
                    Some(letters.as_str()).filter(|value| !value.is_empty()),
                )
            };
            let Some(letter) = option else {
                continue;
            };
            let value = match attached {
                None if letter != NO_NEXT_WORD => words.next(),
                attached => attached,
            };
            read.push((letter, value.unwrap_or_default()));
        }
        read
    }

    pub fn last<'a>(&self, words: &[&'a str], wanted: char) -> Option<&'a str> {
        let mut read = self.read(words).into_iter().rev();
        read.find_map(|(letter, value)| (letter == wanted).then_some(value))
    }
}

pub fn is_a_waiting_shell(program: &str, options: &[&str]) -> bool {
    let is_work = |word: &&str| {
        !word.starts_with('-')
            || word.starts_with("--command")
            || (!word.starts_with("--") && word.contains('c'))
    };
    SHELLS.contains(&program) && !options.iter().any(is_work)
}

pub fn waiting_shell(words: &[String]) -> Option<&str> {
    let (shell, options) = words.split_first()?;
    let shell = last_part(shell.trim_start_matches('-'));
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    is_a_waiting_shell(shell, &options).then_some(shell)
}

pub fn with_a_variable(started: &Started) -> Option<&str> {
    let mut words = started.words.iter().map(String::as_str);
    words.find(|word| word.contains('$') && !THE_TERMINAL.contains(word))
}

type Command<'a> = (&'a str, Vec<&'a str>);

fn told_to_kmscon<'a>(options: &[&'a str]) -> Option<Command<'a>> {
    let end = options.iter().position(|word| *word == "--")?;
    let (own, login) = options.split_at(end);
    let is_told = own.iter().any(|word| ["--login", "-l"].contains(word));
    let (program, options) = login.get(1..).filter(|_| is_told)?.split_first()?;
    Some((last_part(program), options.to_vec()))
}

fn told_to_agetty<'a>(options: &[&'a str]) -> Command<'a> {
    let program = OF_AGETTY.last(options, 'l').unwrap_or(LOGIN);
    let logs_in = OF_AGETTY.last(options, 'a').is_some();
    let options = match OF_AGETTY.last(options, 'o') {
        Some(options) => options.split_ascii_whitespace().collect(),
        None if logs_in => vec!["-f"],
        None => Vec::new(),
    };
    (last_part(program), options)
}

pub fn asks_nothing(started: &Started) -> Result<bool, String> {
    let options = started.words.iter().skip(1).map(String::as_str);
    let mut runs: Command = (last_part(&started.program), options.collect());
    if runs.0 == KMSCON {
        runs = told_to_kmscon(&runs.1).unwrap_or(runs);
    }
    if runs.0 == AGETTY {
        runs = told_to_agetty(&runs.1);
    }
    let (program, options) = runs;
    let lets_in = is_a_waiting_shell(program, &options)
        || (program == LOGIN && OF_LOGIN.last(&options, 'f').is_some());
    if !lets_in && program != LOGIN {
        return Err(format!(
            "bachctl does not know `{program}`, which starts there"
        ));
    }
    match with_a_variable(started) {
        Some(word) => Err(format!("what `{word}` stands for there is not known")),
        None => Ok(lets_in),
    }
}
