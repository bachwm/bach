use crate::control::{Holder, Why};

pub const WORD: usize = 480;
const HEARS: &str = "hears";
const NO_BUS: &str = "no-bus";
const ANOTHER: &str = "another";
const ASKS: &str = "asks";
const STOPS: &str = "stops";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Hears,
    NoBus(String),
    Another {
        name: Option<String>,
        process: Option<i32>,
    },
    Asks(u32, Holder),
    Stops(u32),
}

impl Notice {
    pub fn written(&self) -> String {
        match self {
            Notice::Hears => HEARS.to_string(),
            Notice::NoBus(why) => together([NO_BUS, &on_one_line(why)]),
            Notice::Another { name, process } => {
                together([ANOTHER, &number(*process), &named(name.as_deref())])
            }
            Notice::Asks(cookie, who) => together([
                ASKS,
                &cookie.to_string(),
                &number(who.process),
                &named(who.name.as_deref()),
                &named(who.program.as_deref()),
            ]),
            Notice::Stops(cookie) => together([STOPS, &cookie.to_string()]),
        }
    }

    pub fn read(text: &str) -> Option<Notice> {
        let words: Vec<&str> = text.split('\n').collect();
        Some(match *words.as_slice() {
            [HEARS] => Notice::Hears,
            [NO_BUS, why] => Notice::NoBus(why.to_string()),
            [ANOTHER, process, name] => Notice::Another {
                name: name_of(name),
                process: process_of(process)?,
            },
            [ASKS, cookie, process, name, program] => {
                let who = Holder {
                    name: name_of(name),
                    program: name_of(program),
                    process: process_of(process)?,
                    why: Why::Asks,
                };
                Notice::Asks(cookie.parse().ok()?, who)
            }
            [STOPS, cookie] => Notice::Stops(cookie.parse().ok()?),
            _ => return None,
        })
    }
}

fn together<const N: usize>(words: [&str; N]) -> String {
    words.join("\n")
}

fn on_one_line(text: &str) -> String {
    let fits = text.floor_char_boundary(WORD);
    let letters = text.get(..fits).unwrap_or_default().chars();
    letters
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect()
}

fn named(name: Option<&str>) -> String {
    on_one_line(name.unwrap_or_default())
}

fn number(process: Option<i32>) -> String {
    process
        .map(|process| process.to_string())
        .unwrap_or_default()
}

fn name_of(word: &str) -> Option<String> {
    Some(word.to_string()).filter(|name| !name.is_empty())
}

fn process_of(word: &str) -> Option<Option<i32>> {
    if word.is_empty() {
        return Some(None);
    }
    let process: i32 = word.parse().ok()?;
    (process > 0).then_some(Some(process))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asks(name: Option<&str>, program: Option<&str>, process: Option<i32>) -> Notice {
        let who = Holder {
            name: name.map(str::to_string),
            program: program.map(str::to_string),
            process,
            why: Why::Asks,
        };
        Notice::Asks(u32::MAX, who)
    }

    #[test]
    fn every_notice_comes_back_as_it_went() {
        for notice in [
            Notice::Hears,
            Notice::NoBus("cannot connect to the session bus: no such file".to_string()),
            Notice::Another {
                name: Some("hypridle".to_string()),
                process: Some(7),
            },
            Notice::Another {
                name: None,
                process: None,
            },
            asks(Some("Плеер 'x' \"y\" `z`"), Some("vlc"), Some(i32::MAX)),
            asks(Some("chrome"), None, None),
            asks(None, None, Some(1)),
            Notice::Stops(0),
        ] {
            assert_eq!(Notice::read(&notice.written()), Some(notice));
        }
    }

    #[test]
    fn the_name_of_an_app_is_told_whole_as_long_as_a_name_may_be() {
        let id = format!("org.example.{}", "x".repeat(243));
        assert_eq!(id.len(), 255);
        let notice = asks(Some(&id), Some(&id), Some(7));
        assert_eq!(Notice::read(&notice.written()), Some(notice));
    }

    #[test]
    fn a_name_cannot_begin_a_word_of_its_own_and_everything_fits_into_one_message() {
        let bad = asks(Some("a\nstops\n1\u{1b}[2J"), Some("b\r\n"), Some(3));
        let told = asks(Some("a stops 1 [2J"), Some("b  "), Some(3));
        assert_eq!(Notice::read(&bad.written()), Some(told));
        let long = "\u{1f980}".repeat(5_000);
        let long = Some(long.as_str());
        let longest = asks(long, long, Some(i32::MAX)).written();
        assert!(longest.len() <= 1_024, "{}", longest.len());
        assert!(Notice::read(&longest).is_some());
        let why = Notice::NoBus("\u{1f980}".repeat(5_000)).written();
        assert!(why.len() <= 1_024, "{}", why.len());
    }

    #[test]
    fn what_has_another_form_is_no_notice() {
        for text in [
            "",
            "Hears",
            "hears\n",
            "no-bus",
            "another\n5",
            "another\n0\nx",
            "another\nx\nx",
            "asks\n1\n5\nname",
            "asks\n-1\n5\nname\n",
            "asks\n4294967296\n5\nname\n",
            "asks\n1\n-5\nname\n",
            "asks\n1\n5\nname\nprogram\nmore",
            "stops",
            "stops\n",
            "stops\n1\n",
        ] {
            assert_eq!(Notice::read(text), None, "{text:?}");
        }
    }
}
