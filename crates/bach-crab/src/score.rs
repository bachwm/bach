pub const LENGTH: u32 = 144;
pub const TURN: u32 = 72;
pub const SECONDS: f64 = 60.0;
pub const EIGHTHS_A_SECOND: f64 = LENGTH as f64 / SECONDS;

const REST: u8 = 0;

const WRITTEN: [(u8, u32); 90] = [
    (60, 4),
    (63, 4),
    (67, 4),
    (68, 4),
    (59, 4),
    (REST, 2),
    (67, 4),
    (66, 4),
    (65, 4),
    (64, 4),
    (63, 4),
    (62, 2),
    (61, 2),
    (60, 2),
    (59, 2),
    (55, 2),
    (60, 2),
    (65, 2),
    (63, 4),
    (62, 4),
    (60, 4),
    (63, 4),
    (67, 1),
    (65, 1),
    (67, 1),
    (72, 1),
    (67, 1),
    (63, 1),
    (62, 1),
    (63, 1),
    (65, 1),
    (67, 1),
    (69, 1),
    (71, 1),
    (72, 1),
    (63, 1),
    (65, 1),
    (67, 1),
    (68, 1),
    (62, 1),
    (63, 1),
    (65, 1),
    (67, 1),
    (65, 1),
    (63, 1),
    (62, 1),
    (63, 1),
    (65, 1),
    (67, 1),
    (68, 1),
    (70, 1),
    (68, 1),
    (67, 1),
    (65, 1),
    (67, 1),
    (68, 1),
    (70, 1),
    (72, 1),
    (73, 1),
    (70, 1),
    (68, 1),
    (67, 1),
    (69, 1),
    (71, 1),
    (72, 1),
    (74, 1),
    (75, 1),
    (72, 1),
    (71, 1),
    (69, 1),
    (71, 1),
    (72, 1),
    (74, 1),
    (75, 1),
    (77, 1),
    (74, 1),
    (67, 1),
    (74, 1),
    (72, 1),
    (74, 1),
    (75, 1),
    (77, 1),
    (75, 1),
    (74, 1),
    (72, 1),
    (71, 1),
    (72, 2),
    (67, 2),
    (63, 2),
    (60, 2),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    pub pitch: u8,
    pub start: u32,
    pub length: u32,
}

impl Note {
    pub fn end(&self) -> u32 {
        self.start.saturating_add(self.length)
    }

    pub fn backwards(&self) -> Note {
        Note {
            start: LENGTH.saturating_sub(self.end()),
            ..*self
        }
    }
}

pub fn notes() -> Vec<Note> {
    let mut start = 0_u32;
    let mut notes = Vec::new();
    for (pitch, length) in WRITTEN {
        if pitch != REST {
            notes.push(Note {
                pitch,
                start,
                length,
            });
        }
        start = start.saturating_add(length);
    }
    notes
}

pub fn theme() -> Vec<Note> {
    notes()
        .into_iter()
        .filter(|note| note.start < TURN)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voice {
    First,
    Second,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sounding {
    pub voice: Voice,
    pub note: Note,
    pub theme: Option<usize>,
}

pub fn both_voices() -> Vec<Sounding> {
    let mut all: Vec<Sounding> = notes()
        .into_iter()
        .enumerate()
        .flat_map(|(number, note)| {
            let theme = (note.start < TURN).then_some(number);
            [
                Sounding {
                    voice: Voice::First,
                    note,
                    theme,
                },
                Sounding {
                    voice: Voice::Second,
                    note: note.backwards(),
                    theme,
                },
            ]
        })
        .collect();
    all.sort_by_key(|sounding| sounding.note.start);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_canon_is_eighteen_bars_and_the_theme_fills_the_first_half() {
        assert_eq!(WRITTEN.iter().map(|(_, length)| length).sum::<u32>(), 144);
        assert_eq!(notes().last().map(Note::end), Some(LENGTH));
        assert_eq!(theme().last().map(Note::end), Some(TURN));
        assert_eq!(theme().len(), 21);
    }

    #[test]
    fn the_second_voice_is_the_first_one_read_from_its_end() {
        let of = |voice| -> Vec<Note> {
            both_voices()
                .into_iter()
                .filter(|sounding| sounding.voice == voice)
                .map(|sounding| sounding.note)
                .collect()
        };
        let (first, second) = (of(Voice::First), of(Voice::Second));
        assert_eq!(first, notes());
        let turned: Vec<Note> = second.iter().rev().map(Note::backwards).collect();
        assert_eq!(turned, first);
        assert!(
            second
                .iter()
                .map(|note| note.pitch)
                .eq(first.iter().rev().map(|note| note.pitch))
        );
    }

    #[test]
    fn exactly_the_theme_can_be_silenced_and_each_voice_has_it_once() {
        let numbers = |voice| -> Vec<usize> {
            both_voices()
                .into_iter()
                .filter(|sounding| sounding.voice == voice)
                .filter_map(|sounding| sounding.theme)
                .collect()
        };
        let first = numbers(Voice::First);
        assert_eq!(first, (0..theme().len()).collect::<Vec<_>>());
        assert!(numbers(Voice::Second).into_iter().rev().eq(first));
    }
}
