use std::collections::BTreeSet;
use std::fmt::Write as _;

const HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];
const BASE_BLOCK: usize = 128;
const DESCRIPTORS: [usize; 4] = [54, 72, 90, 108];
const DESCRIPTOR: usize = 18;
const SERIAL_TEXT: u8 = 0xFF;
const PRODUCT_NAME: u8 = 0xFC;
const SERIAL_END: usize = 4;
const BY_PORT: &str = "port:";
const KINDS: [&str; 21] = [
    "Unknown",
    "VGA",
    "DVI-I",
    "DVI-D",
    "DVI-A",
    "Composite",
    "SVIDEO",
    "LVDS",
    "Component",
    "DIN",
    "DP",
    "HDMI-A",
    "HDMI-B",
    "TV",
    "eDP",
    "Virtual",
    "DSI",
    "DPI",
    "Writeback",
    "SPI",
    "USB",
];
const PLACEHOLDER_NUMBERS: [u32; 3] = [0, 1, 0x0101_0101];
const PLACEHOLDER_TEXTS: [&str; 2] = ["1", "01010101"];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Serial {
    Text(String),
    Number(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key {
    pub maker: [u8; 3],
    pub product: u16,
    pub serial: Option<Serial>,
    pub week: u8,
    pub year: u16,
}

impl Key {
    pub fn read(edid: &[u8]) -> Option<Key> {
        let base = edid.get(..BASE_BLOCK)?;
        if base.get(..HEADER.len())? != HEADER {
            return None;
        }
        let packed = u16::from_be_bytes([*base.get(8)?, *base.get(9)?]);
        if packed & 0x8000 != 0 {
            return None;
        }
        let mut maker = [0u8; 3];
        for (place, shift) in maker.iter_mut().zip([10u16, 5, 0]) {
            let letter = u8::try_from((packed >> shift) & 0x1F).ok()?;
            if !(1..=26).contains(&letter) {
                return None;
            }
            *place = b'A'.checked_add(letter.checked_sub(1)?)?;
        }
        let product = u16::from_le_bytes([*base.get(10)?, *base.get(11)?]);
        let number = u32::from_le_bytes([
            *base.get(12)?,
            *base.get(13)?,
            *base.get(14)?,
            *base.get(15)?,
        ]);
        let text = DESCRIPTORS
            .iter()
            .filter_map(|&at| base.get(at..at.checked_add(DESCRIPTOR)?))
            .find_map(serial_text);
        let serial = match text {
            Some(text) => Some(Serial::Text(text)),
            None if PLACEHOLDER_NUMBERS.contains(&number) => None,
            None => Some(Serial::Number(number)),
        };
        Some(Key {
            maker,
            product,
            serial,
            week: *base.get(16)?,
            year: 1990u16.checked_add(u16::from(*base.get(17)?))?,
        })
    }

    fn text_serial(&self) -> Option<(&[u8; 3], &str)> {
        match &self.serial {
            Some(Serial::Text(text)) => Some((&self.maker, text)),
            _ => None,
        }
    }
}

fn written(descriptor: &[u8], kind: u8) -> Option<&str> {
    if descriptor.get(..3)? != [0, 0, 0] || *descriptor.get(3)? != kind {
        return None;
    }
    let field = descriptor.get(5..)?;
    let end = field
        .iter()
        .position(|&b| b == b'\n')
        .unwrap_or(field.len());
    let written = field.get(..end)?;
    if !written.iter().all(|b| (0x20..0x7F).contains(b)) {
        return None;
    }
    Some(std::str::from_utf8(written).ok()?.trim_matches(' '))
}

fn serial_text(descriptor: &[u8]) -> Option<String> {
    let text = written(descriptor, SERIAL_TEXT)?;
    let placeholder = text.bytes().all(|b| b == b'0') || PLACEHOLDER_TEXTS.contains(&text);
    (!placeholder).then(|| text.to_string())
}

fn product_name(edid: &[u8]) -> Option<&str> {
    let base = edid.get(..BASE_BLOCK)?;
    DESCRIPTORS
        .iter()
        .filter_map(|&at| base.get(at..at.checked_add(DESCRIPTOR)?))
        .find_map(|descriptor| written(descriptor, PRODUCT_NAME))
}

fn tidy(text: &str) -> String {
    let mut tidy = String::new();
    for letter in text.chars() {
        if letter.is_ascii_alphanumeric() || matches!(letter, '.' | '_' | '+') {
            tidy.push(letter);
        } else if !tidy.is_empty() && !tidy.ends_with('-') {
            tidy.push('-');
        }
    }
    if tidy.ends_with('-') {
        tidy.pop();
    }
    tidy
}

fn repeats(word: &str, maker: &[u8; 3]) -> bool {
    word.as_bytes()
        .get(..maker.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(maker))
}

fn model(maker: &[u8; 3], product: u16, said: Option<&str>) -> String {
    let said = said.map(tidy).unwrap_or_default();
    let model = match said.split_once('-') {
        Some((first, rest)) if repeats(first, maker) => rest,
        _ => &said,
    };
    if model.chars().any(|letter| letter.is_ascii_alphanumeric()) {
        model.to_string()
    } else {
        format!("{product:04X}")
    }
}

fn end_of(serial: &Serial) -> Option<String> {
    let whole: String = match serial {
        Serial::Text(text) => text
            .chars()
            .filter(|letter| letter.is_ascii_alphanumeric())
            .collect(),
        Serial::Number(number) => number.to_string(),
    };
    let from = whole.len().saturating_sub(SERIAL_END);
    whole
        .get(from..)
        .filter(|end| !end.is_empty())
        .map(str::to_string)
}

fn by_what_it_says(key: &Key, said: Option<&str>) -> String {
    let mut name = String::new();
    name.extend(key.maker.iter().map(|&letter| char::from(letter)));
    name.push('-');
    name.push_str(&model(&key.maker, key.product, said));
    if let Some(end) = key.serial.as_ref().and_then(end_of) {
        name.push('-');
        name.push_str(&end);
    }
    name
}

pub fn connector(kind: u32, number: u32) -> String {
    match usize::try_from(kind).ok().and_then(|at| KINDS.get(at)) {
        Some(kind) => format!("{kind}-{number}"),
        None => format!("{kind}-{number}"),
    }
}

fn by_port(port: &Port) -> String {
    let mut name = format!("{BY_PORT}{}", connector(port.kind, port.number));
    for link in &port.chain {
        let _ = write!(name, "/{link}");
    }
    name
}

pub fn name(edid: Option<&[u8]>, port: &Port) -> String {
    match edid.and_then(|edid| Some((Key::read(edid)?, edid))) {
        Some((key, edid)) => by_what_it_says(&key, product_name(edid)),
        None => by_port(port),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Port {
    pub card: String,
    pub kind: u32,
    pub number: u32,
    pub chain: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remembered {
    pub key: Option<Key>,
    pub port: Port,
    pub seen: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connected {
    pub key: Option<Key>,
    pub port: Port,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Key,
    Serial,
    Port,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    Known { remembered: usize, by: By },
    New,
}

pub fn recognise(remembered: &[Remembered], connected: &[Connected]) -> Vec<Match> {
    let mut found: Vec<Option<(usize, By)>> = vec![None; connected.len()];
    let mut taken: BTreeSet<usize> = BTreeSet::new();

    let keys: BTreeSet<&Option<Key>> = connected.iter().map(|c| &c.key).collect();
    for key in keys {
        let here: Vec<usize> = indices(connected.iter().map(|c| &c.key), key);
        let known: Vec<usize> = indices(remembered.iter().map(|r| &r.key), key);
        if let (Some(_), [one], [only]) = (key, here.as_slice(), known.as_slice()) {
            give(&mut found, &mut taken, *one, *only, By::Key);
            continue;
        }
        let mut waiting = Vec::new();
        for &c in &here {
            let same_port = known
                .iter()
                .copied()
                .filter(|r| !taken.contains(r))
                .filter(|&r| port(remembered, r) == port_of(connected, c))
                .max_by_key(|&r| seen(remembered, r));
            match same_port {
                Some(r) => give(&mut found, &mut taken, c, r, By::Port),
                None => waiting.push(c),
            }
        }
        if key.is_none() {
            continue;
        }
        waiting.sort_by_key(|&c| port_of(connected, c));
        let mut free: Vec<usize> = known
            .iter()
            .copied()
            .filter(|r| !taken.contains(r))
            .collect();
        free.sort_by_key(|&r| (std::cmp::Reverse(seen(remembered, r)), port(remembered, r)));
        for (c, r) in waiting.into_iter().zip(free) {
            give(&mut found, &mut taken, c, r, By::Port);
        }
    }

    for (c, monitor) in connected.iter().enumerate() {
        if found.get(c).copied().flatten().is_some() {
            continue;
        }
        let Some(wanted) = monitor.key.as_ref().and_then(Key::text_serial) else {
            continue;
        };
        if remembered.iter().any(|r| r.key == monitor.key) {
            continue;
        }
        let alike = |key: &Option<Key>| key.as_ref().and_then(Key::text_serial) == Some(wanted);
        let others = connected.iter().filter(|o| alike(&o.key)).count();
        let known: Vec<usize> = remembered
            .iter()
            .enumerate()
            .filter(|(_, r)| alike(&r.key))
            .map(|(r, _)| r)
            .collect();
        if let (1, [only]) = (others, known.as_slice())
            && !taken.contains(only)
        {
            give(&mut found, &mut taken, c, *only, By::Serial);
        }
    }

    found
        .into_iter()
        .map(|f| match f {
            Some((remembered, by)) => Match::Known { remembered, by },
            None => Match::New,
        })
        .collect()
}

fn indices<'a>(keys: impl Iterator<Item = &'a Option<Key>>, wanted: &Option<Key>) -> Vec<usize> {
    keys.enumerate()
        .filter(|(_, key)| *key == wanted)
        .map(|(i, _)| i)
        .collect()
}

fn give(
    found: &mut [Option<(usize, By)>],
    taken: &mut BTreeSet<usize>,
    connected: usize,
    remembered: usize,
    by: By,
) {
    if let Some(place) = found.get_mut(connected) {
        *place = Some((remembered, by));
        taken.insert(remembered);
    }
}

fn port(remembered: &[Remembered], at: usize) -> Option<&Port> {
    remembered.get(at).map(|r| &r.port)
}

fn port_of(connected: &[Connected], at: usize) -> Option<&Port> {
    connected.get(at).map(|c| &c.port)
}

fn seen(remembered: &[Remembered], at: usize) -> u64 {
    remembered.get(at).map_or(0, |r| r.seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edid(
        maker: &str,
        product: u16,
        number: u32,
        week: u8,
        year: u8,
        text: Option<&str>,
    ) -> Vec<u8> {
        let mut bytes = vec![0u8; 128];
        bytes[..8].copy_from_slice(&HEADER);
        let letters: Vec<u16> = maker.bytes().map(|b| u16::from(b - b'A' + 1)).collect();
        let packed = (letters[0] << 10) | (letters[1] << 5) | letters[2];
        bytes[8..10].copy_from_slice(&packed.to_be_bytes());
        bytes[10..12].copy_from_slice(&product.to_le_bytes());
        bytes[12..16].copy_from_slice(&number.to_le_bytes());
        bytes[16] = week;
        bytes[17] = year;
        bytes[54..57].copy_from_slice(&[0x02, 0x3A, 0x80]);
        if let Some(text) = text {
            let mut field = [b' '; 13];
            field[..text.len()].copy_from_slice(text.as_bytes());
            if text.len() < 13 {
                field[text.len()] = b'\n';
            }
            bytes[72..77].copy_from_slice(&[0, 0, 0, SERIAL_TEXT, 0]);
            bytes[77..90].copy_from_slice(&field);
        }
        bytes
    }

    fn key(maker: &str, product: u16, serial: Option<Serial>) -> Option<Key> {
        let mut letters = [0u8; 3];
        letters.copy_from_slice(maker.as_bytes());
        Some(Key {
            maker: letters,
            product,
            serial,
            week: 20,
            year: 2021,
        })
    }

    fn text(serial: &str) -> Option<Serial> {
        Some(Serial::Text(serial.to_string()))
    }

    fn at(number: u32) -> Port {
        Port {
            card: "pci-0000:00:02.0".to_string(),
            kind: 10,
            number,
            chain: Vec::new(),
        }
    }

    fn behind(number: u32, chain: &[u32]) -> Port {
        Port {
            chain: chain.to_vec(),
            ..at(number)
        }
    }

    fn remembered(key: Option<Key>, port: Port, seen: u64) -> Remembered {
        Remembered { key, port, seen }
    }

    fn connected(key: Option<Key>, port: Port) -> Connected {
        Connected { key, port }
    }

    fn known(remembered: usize, by: By) -> Match {
        Match::Known { remembered, by }
    }

    #[test]
    fn a_key_is_read_from_an_edid() {
        let read = Key::read(&edid(
            "DEL",
            0xA0C5,
            0x1234_5678,
            20,
            31,
            Some("7MT0186S0ABC"),
        ))
        .unwrap();
        assert_eq!(read.maker, *b"DEL");
        assert_eq!(read.product, 0xA0C5);
        assert_eq!(read.serial, text("7MT0186S0ABC"));
        assert_eq!((read.week, read.year), (20, 2021));
    }

    #[test]
    fn a_text_serial_that_fills_its_field_is_read_whole() {
        let read = Key::read(&edid("DEL", 1, 7, 1, 30, Some("ABCDEFGHIJKLM"))).unwrap();
        assert_eq!(read.serial, text("ABCDEFGHIJKLM"));
    }

    #[test]
    fn without_a_text_serial_the_number_is_the_serial() {
        let read = Key::read(&edid("GSM", 0x5B09, 0x0003_91C2, 5, 29, None)).unwrap();
        assert_eq!(read.serial, Some(Serial::Number(0x0003_91C2)));
    }

    #[test]
    fn placeholder_serials_count_as_none() {
        for number in [0, 1, 0x0101_0101] {
            let read = Key::read(&edid("GSM", 1, number, 5, 29, None)).unwrap();
            assert_eq!(read.serial, None, "{number:#x}");
        }
        for placeholder in ["0", "0000000000000", "1", "01010101", ""] {
            let read = Key::read(&edid("GSM", 1, 0, 5, 29, Some(placeholder))).unwrap();
            assert_eq!(read.serial, None, "{placeholder:?}");
            let read = Key::read(&edid("GSM", 1, 77, 5, 29, Some(placeholder))).unwrap();
            assert_eq!(read.serial, Some(Serial::Number(77)), "{placeholder:?}");
        }
    }

    #[test]
    fn an_edid_that_does_not_look_sane_gives_no_key() {
        let good = edid("DEL", 1, 7, 1, 30, None);
        assert!(Key::read(&good).is_some());
        assert!(Key::read(&good[..127]).is_none());
        assert!(Key::read(&[]).is_none());
        let mut header = good.clone();
        header[0] = 1;
        assert!(Key::read(&header).is_none());
        let mut no_letter = good.clone();
        no_letter[8..10].copy_from_slice(&0u16.to_be_bytes());
        assert!(Key::read(&no_letter).is_none());
        let mut past_z = good.clone();
        past_z[8..10].copy_from_slice(&((27u16 << 10) | (1 << 5) | 1).to_be_bytes());
        assert!(Key::read(&past_z).is_none());
        let mut top_bit = good;
        top_bit[8] |= 0x80;
        assert!(Key::read(&top_bit).is_none());
    }

    #[test]
    fn a_serial_that_is_not_plain_text_is_not_used() {
        let mut bytes = edid("DEL", 1, 9, 1, 30, Some("AB"));
        bytes[77] = 0x07;
        assert_eq!(Key::read(&bytes).unwrap().serial, Some(Serial::Number(9)));
        bytes[77] = 0xC3;
        assert_eq!(Key::read(&bytes).unwrap().serial, Some(Serial::Number(9)));
    }

    #[test]
    fn a_known_monitor_is_recognised_on_any_port() {
        let dell = key("DEL", 1, text("A"));
        let lg = key("GSM", 2, text("B"));
        let before = [
            remembered(dell.clone(), at(1), 1),
            remembered(lg.clone(), at(2), 1),
        ];
        let now = [connected(lg, at(1)), connected(dell, at(3))];
        assert_eq!(
            recognise(&before, &now),
            [known(1, By::Key), known(0, By::Key)]
        );
    }

    #[test]
    fn a_monitor_never_seen_is_new() {
        let before = [remembered(key("DEL", 1, text("A")), at(1), 1)];
        let now = [connected(key("DEL", 1, text("Z")), at(1))];
        assert_eq!(recognise(&before, &now), [Match::New]);
        assert_eq!(recognise(&[], &now), [Match::New]);
        assert_eq!(recognise(&before, &[]), []);
    }

    #[test]
    fn one_monitor_then_two_identical_ones_then_one_again() {
        let twin = key("DEL", 1, None);
        let alone = [remembered(twin.clone(), at(1), 1)];
        let two = [
            connected(twin.clone(), at(1)),
            connected(twin.clone(), at(2)),
        ];
        assert_eq!(recognise(&alone, &two), [known(0, By::Port), Match::New]);

        let both = [
            remembered(twin.clone(), at(1), 2),
            remembered(twin.clone(), at(2), 2),
        ];
        let second_left = [connected(twin.clone(), at(2))];
        assert_eq!(recognise(&both, &second_left), [known(1, By::Port)]);
        let first_left = [connected(twin, at(1))];
        assert_eq!(recognise(&both, &first_left), [known(0, By::Port)]);
    }

    #[test]
    fn identical_monitors_follow_their_ports_through_a_cable_swap() {
        let twin = key("DEL", 1, text("SAME"));
        let before = [
            remembered(twin.clone(), at(1), 1),
            remembered(twin.clone(), at(2), 1),
        ];
        let listed_the_other_way = [connected(twin.clone(), at(2)), connected(twin, at(1))];
        assert_eq!(
            recognise(&before, &listed_the_other_way),
            [known(1, By::Port), known(0, By::Port)]
        );
    }

    #[test]
    fn a_text_serial_with_anything_but_printable_letters_is_no_text_serial() {
        for odd in ["\tABC", "ABC\r", "AB\u{a0}C", "\u{2003}ABC", "A\u{7f}C"] {
            let read = Key::read(&edid("DEL", 0x4242, 77, 20, 31, Some(odd)));
            assert_eq!(
                read.and_then(|key| key.serial),
                Some(Serial::Number(77)),
                "{odd:?}"
            );
        }
        let padded = Key::read(&edid("DEL", 0x4242, 77, 20, 31, Some(" ABC  ")));
        assert_eq!(padded.and_then(|key| key.serial), text("ABC"));
    }

    #[test]
    fn equally_recent_twins_are_given_out_in_the_order_of_their_old_ports() {
        let twin = || key("DEL", 0x4242, None);
        let old = vec![remembered(twin(), at(1), 9), remembered(twin(), at(2), 9)];
        let now = [connected(twin(), at(4)), connected(twin(), at(3))];
        let chosen = |list: &[Remembered]| -> Vec<Option<Port>> {
            recognise(list, &now)
                .into_iter()
                .map(|found| match found {
                    Match::Known { remembered, .. } => list.get(remembered).map(|r| r.port.clone()),
                    Match::New => None,
                })
                .collect()
        };
        let reversed: Vec<Remembered> = old.iter().rev().cloned().collect();
        assert_eq!(chosen(&old), vec![Some(at(2)), Some(at(1))]);
        assert_eq!(chosen(&reversed), chosen(&old));
    }

    #[test]
    fn identical_monitors_on_unused_ports_take_the_most_recently_seen_in_port_order() {
        let twin = key("DEL", 1, None);
        let before = [
            remembered(twin.clone(), at(1), 5),
            remembered(twin.clone(), at(2), 9),
        ];
        let moved = [
            connected(twin.clone(), at(4)),
            connected(twin.clone(), at(3)),
        ];
        assert_eq!(
            recognise(&before, &moved),
            [known(0, By::Port), known(1, By::Port)]
        );
        let three = [
            connected(twin.clone(), at(5)),
            connected(twin.clone(), at(4)),
            connected(twin.clone(), at(3)),
        ];
        assert_eq!(
            recognise(&before, &three),
            [Match::New, known(0, By::Port), known(1, By::Port)]
        );
        let one_stayed = [connected(twin.clone(), at(2)), connected(twin, at(3))];
        assert_eq!(
            recognise(&before, &one_stayed),
            [known(1, By::Port), known(0, By::Port)]
        );
    }

    #[test]
    fn two_identical_screens_behind_a_hub_are_the_same_in_either_order() {
        let twin = key("DEL", 1, None);
        let before = [
            remembered(twin.clone(), behind(1, &[1, 8]), 1),
            remembered(twin.clone(), behind(1, &[1, 9]), 1),
        ];
        let one_way = [
            connected(twin.clone(), behind(1, &[1, 8])),
            connected(twin.clone(), behind(1, &[1, 9])),
        ];
        let other_way = [
            connected(twin.clone(), behind(1, &[1, 9])),
            connected(twin, behind(1, &[1, 8])),
        ];
        assert_eq!(
            recognise(&before, &one_way),
            [known(0, By::Port), known(1, By::Port)]
        );
        assert_eq!(
            recognise(&before, &other_way),
            [known(1, By::Port), known(0, By::Port)]
        );
    }

    #[test]
    fn the_same_chain_behind_another_connector_is_another_port() {
        let twin = key("DEL", 1, None);
        let before = [
            remembered(twin.clone(), behind(1, &[1, 8]), 1),
            remembered(twin.clone(), behind(2, &[1, 8]), 1),
        ];
        let second_hub_only = [connected(twin.clone(), behind(2, &[1, 8]))];
        assert_eq!(recognise(&before, &second_hub_only), [known(1, By::Port)]);
        let first_hub_only = [connected(twin, behind(1, &[1, 8]))];
        assert_eq!(recognise(&before, &first_hub_only), [known(0, By::Port)]);
    }

    #[test]
    fn a_changed_product_code_with_the_same_text_serial_is_the_same_monitor() {
        let before = [
            remembered(key("DEL", 1, text("7MT0186S")), at(1), 1),
            remembered(key("GSM", 2, text("OTHER")), at(2), 1),
        ];
        let now = [connected(key("DEL", 99, text("7MT0186S")), at(3))];
        assert_eq!(recognise(&before, &now), [known(0, By::Serial)]);
    }

    #[test]
    fn a_number_alone_does_not_carry_a_monitor_through_a_changed_edid() {
        let before = [remembered(
            key("DEL", 1, Some(Serial::Number(4242))),
            at(1),
            1,
        )];
        let now = [connected(key("DEL", 99, Some(Serial::Number(4242))), at(1))];
        assert_eq!(recognise(&before, &now), [Match::New]);
    }

    #[test]
    fn a_text_serial_shared_by_several_carries_nobody() {
        let before = [remembered(key("DEL", 1, text("S")), at(1), 1)];
        let two_claim_it = [
            connected(key("DEL", 98, text("S")), at(1)),
            connected(key("DEL", 99, text("S")), at(2)),
        ];
        assert_eq!(recognise(&before, &two_claim_it), [Match::New, Match::New]);

        let two_remembered = [
            remembered(key("DEL", 1, text("S")), at(1), 1),
            remembered(key("DEL", 2, text("S")), at(2), 1),
        ];
        let one = [connected(key("DEL", 99, text("S")), at(1))];
        assert_eq!(recognise(&two_remembered, &one), [Match::New]);

        let another_maker = [connected(key("GSM", 99, text("S")), at(1))];
        assert_eq!(recognise(&before, &another_maker), [Match::New]);
    }

    #[test]
    fn the_owner_of_a_key_keeps_it_when_another_monitor_shows_its_serial() {
        let before = [remembered(key("DEL", 1, text("S")), at(1), 1)];
        let now = [
            connected(key("DEL", 99, text("S")), at(1)),
            connected(key("DEL", 1, text("S")), at(2)),
        ];
        assert_eq!(recognise(&before, &now), [Match::New, known(0, By::Key)]);
    }

    #[test]
    fn a_monitor_without_an_edid_is_known_by_its_port_alone() {
        let before = [
            remembered(None, at(1), 1),
            remembered(key("DEL", 1, text("A")), at(2), 1),
        ];
        assert_eq!(
            recognise(&before, &[connected(None, at(1))]),
            [known(0, By::Port)]
        );
        assert_eq!(recognise(&before, &[connected(None, at(2))]), [Match::New]);
        assert_eq!(recognise(&before, &[connected(None, at(3))]), [Match::New]);
    }

    #[test]
    fn each_remembered_monitor_is_given_to_at_most_one_connected_monitor() {
        let twin = key("DEL", 1, None);
        let before = [
            remembered(twin.clone(), at(1), 1),
            remembered(None, at(7), 1),
            remembered(key("GSM", 2, text("B")), at(2), 1),
        ];
        let now = [
            connected(twin.clone(), at(1)),
            connected(twin.clone(), at(2)),
            connected(twin, at(3)),
            connected(None, at(7)),
            connected(key("GSM", 3, text("B")), at(9)),
        ];
        let matches = recognise(&before, &now);
        let mut given: Vec<usize> = matches
            .iter()
            .filter_map(|m| match m {
                Match::Known { remembered, .. } => Some(*remembered),
                Match::New => None,
            })
            .collect();
        given.sort_unstable();
        assert_eq!(given, [0, 1, 2]);
        assert_eq!(matches.len(), now.len());
    }

    fn saying(mut edid: Vec<u8>, name: &str) -> Vec<u8> {
        let mut field = [b' '; 13];
        field[..name.len()].copy_from_slice(name.as_bytes());
        if name.len() < 13 {
            field[name.len()] = b'\n';
        }
        edid[90..95].copy_from_slice(&[0, 0, 0, PRODUCT_NAME, 0]);
        edid[95..108].copy_from_slice(&field);
        edid
    }

    fn called(maker: &str, said: Option<&str>, number: u32, serial: Option<&str>) -> String {
        let edid = edid(maker, 0x0A1B, number, 20, 31, serial);
        let edid = match said {
            Some(said) => saying(edid, said),
            None => edid,
        };
        name(Some(&edid), &at(1))
    }

    fn socket(kind: u32, number: u32, chain: &[u32]) -> Port {
        Port {
            kind,
            ..behind(number, chain)
        }
    }

    #[test]
    fn a_monitor_is_named_by_its_maker_its_model_and_the_end_of_its_serial() {
        assert_eq!(
            called("DEL", Some("DELL U2720Q"), 0, Some("7XYZ123")),
            "DEL-U2720Q-Z123"
        );
    }

    #[test]
    fn a_first_word_that_only_repeats_the_maker_is_left_out_of_the_model() {
        for (maker, said, model) in [
            ("DEL", "DELL P2419H", "P2419H"),
            ("LEN", "LEN T27q-20", "T27q-20"),
            ("PHL", "phl 276E8V", "276E8V"),
            ("GSM", "LG ULTRAGEAR", "LG-ULTRAGEAR"),
            ("BNQ", "BenQ GW2480", "BenQ-GW2480"),
            ("SAM", "SAMSUNG", "SAMSUNG"),
            ("AUS", "VG27A", "VG27A"),
            ("DEL", "DE U2720Q", "DE-U2720Q"),
            ("DEL", "DELL DELL X", "DELL-X"),
        ] {
            assert_eq!(
                called(maker, Some(said), 0, None),
                format!("{maker}-{model}")
            );
        }
    }

    #[test]
    fn a_model_keeps_letters_digits_and_three_marks_and_joins_the_rest_with_one_dash() {
        for (said, model) in [
            ("Color LCD", "Color-LCD"),
            ("a/b  c\"d", "a-b-c-d"),
            ("X_1.5+", "X_1.5+"),
            ("-- 27GL850 --", "27GL850"),
            ("T27q-20", "T27q-20"),
        ] {
            assert_eq!(called("APP", Some(said), 0, None), format!("APP-{model}"));
        }
    }

    #[test]
    fn a_monitor_that_says_no_model_is_named_by_the_number_of_its_product() {
        assert_eq!(called("BOE", None, 0, None), "BOE-0A1B");
        assert_eq!(called("BOE", Some(""), 0, None), "BOE-0A1B");
        assert_eq!(called("BOE", Some("/ : /"), 0, None), "BOE-0A1B");
        assert_eq!(called("BOE", Some("._+"), 0, None), "BOE-0A1B");
        assert_eq!(called("BOE", Some("+ . _"), 0, None), "BOE-0A1B");
        assert_eq!(called("BOE", Some("BOE ._+"), 0, None), "BOE-0A1B");
        assert_eq!(called("BOE", Some("boe-e +"), 0, None), "BOE-e-+");
        assert_eq!(called("BOE", Some("._+7"), 0, None), "BOE-._+7");
        assert_eq!(called("BOE", Some("BOE"), 0, None), "BOE-BOE");
        let mut unreadable = saying(edid("BOE", 0x0A1B, 0, 20, 31, None), "NV140");
        unreadable[97] = 0xE9;
        assert_eq!(name(Some(&unreadable), &at(1)), "BOE-0A1B");
    }

    #[test]
    fn the_end_of_the_serial_is_its_last_four_letters_and_digits() {
        for (number, text, end) in [
            (0, Some("7XYZ123"), "-Z123"),
            (0, Some("AB-12/3"), "-B123"),
            (0, Some("K9"), "-K9"),
            (0, Some("-/-"), ""),
            (99, Some("7XYZ123"), "-Z123"),
            (1_234_567, None, "-4567"),
            (42, None, "-42"),
            (0, None, ""),
            (1, None, ""),
            (0, Some("0000000"), ""),
        ] {
            assert_eq!(
                called("DEL", Some("DELL U2720Q"), number, text),
                format!("DEL-U2720Q{end}"),
                "{number} {text:?}"
            );
        }
    }

    #[test]
    fn a_monitor_that_does_not_say_who_it_is_is_named_by_its_port() {
        for (port, name_of_it) in [
            (socket(11, 1, &[]), "port:HDMI-A-1"),
            (socket(10, 2, &[1, 3]), "port:DP-2/1/3"),
            (socket(15, 2, &[]), "port:Virtual-2"),
            (socket(14, 1, &[]), "port:eDP-1"),
            (socket(0, 4, &[]), "port:Unknown-4"),
            (socket(21, 1, &[]), "port:21-1"),
            (
                socket(u32::MAX, u32::MAX, &[u32::MAX]),
                "port:4294967295-4294967295/4294967295",
            ),
        ] {
            assert_eq!(name(None, &port), name_of_it);
            assert_eq!(name(Some(&[]), &port), name_of_it);
            assert_eq!(name(Some(&[0u8; 128]), &port), name_of_it);
        }
    }

    #[test]
    fn the_card_is_no_part_of_the_name_of_a_port() {
        let other = Port {
            card: "pci-0000:05:00.0".to_string(),
            ..at(3)
        };
        assert_eq!(name(None, &at(3)), name(None, &other));
    }

    #[test]
    fn a_monitor_that_says_who_it_is_keeps_its_name_in_every_port() {
        let edid = saying(edid("DEL", 7, 0, 20, 31, Some("7XYZ123")), "DELL U2720Q");
        assert_eq!(
            name(Some(&edid), &socket(11, 1, &[])),
            name(Some(&edid), &socket(10, 7, &[2, 1]))
        );
    }

    #[test]
    fn the_kinds_of_port_that_are_built_in_carry_the_names_the_kernel_gives_them() {
        assert_eq!(
            [
                KINDS[7], KINDS[14], KINDS[16], KINDS[10], KINDS[11], KINDS[15]
            ],
            ["LVDS", "eDP", "DSI", "DP", "HDMI-A", "Virtual"]
        );
    }

    #[test]
    fn a_connector_is_called_as_the_kernel_calls_it() {
        assert_eq!(connector(10, 1), "DP-1");
        assert_eq!(connector(14, 1), "eDP-1");
        assert_eq!(connector(11, 2), "HDMI-A-2");
        assert_eq!(connector(99, 3), "99-3");
    }

    #[test]
    fn whatever_a_monitor_says_its_name_is_short_and_made_of_plain_letters() {
        let marks: Vec<u8> = (0x20..0x7F).collect();
        for (turn, &mark) in marks.iter().enumerate() {
            let other = marks[(turn * 7 + 3) % marks.len()];
            let said: String = [mark, b'A', other, other, mark, b'9', mark]
                .iter()
                .map(|&b| char::from(b))
                .collect();
            let serial: String = [other, mark, b'Z', mark, other, b'1']
                .iter()
                .map(|&b| char::from(b))
                .collect();
            let name = called("DEL", Some(&said), 0, Some(&serial));
            assert!((5..=22).contains(&name.len()), "{name}");
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-')),
                "{name}"
            );
            assert!(!name.contains("--") && !name.ends_with('-'), "{name}");
            let model = model(b"DEL", 0x0A1B, Some(&said));
            assert!(model.chars().any(|c| c.is_ascii_alphanumeric()), "{name}");
            assert!(name.starts_with(&format!("DEL-{model}")), "{name}");
            assert!(name.starts_with("DEL-") && !name.starts_with(BY_PORT));
        }
    }
}
