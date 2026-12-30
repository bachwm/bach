use std::fs;
use std::os::unix::net::UnixListener;
use std::thread;

use super::*;

const PAGE: &str = include_str!("../../../../docs/interfaces.md");

fn example(begins: &str) -> String {
    let mut examples = PAGE.split("```json\n").skip(1);
    let example = examples.find(|example| example.starts_with(begins));
    let example = example.unwrap().split("```").next().unwrap();
    example.replace('\n', "")
}

fn answered(answer: String) -> Option<String> {
    let name = format!(
        "bach-screenshot-told-{}-{}",
        std::process::id(),
        answer.len()
    );
    let path = std::env::temp_dir().join(name);
    let listener = UnixListener::bind(&path).unwrap();
    let bach = thread::spawn(move || {
        let mut stream = listener.accept().unwrap().0;
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        assert_eq!(lines.next().unwrap().unwrap(), "bach-control 1");
        stream.write_all(b"{\"bach-control\":1}\n").unwrap();
        assert_eq!(lines.next().unwrap().unwrap(), "tablet keep");
        stream.write_all(answer.as_bytes()).unwrap();
    });
    let told = asked(&path, "tablet keep");
    bach.join().unwrap();
    fs::remove_file(path).unwrap();
    told
}

#[test]
fn a_request_goes_to_bach_and_its_answer_is_one_line() {
    let done = "{\"done\":{}}\n".to_owned();
    assert_eq!(answered(done.clone()), Some(done));
    assert_eq!(answered(String::new()), None);
    assert_eq!(asked(Path::new("/nowhere"), "windows"), None);
}

#[test]
fn the_windows_that_can_be_seen_are_read_as_the_page_of_interfaces_shows_them() {
    let notes = Window {
        area: Area {
            x: 0.0,
            y: 24.0,
            width: 960.0,
            height: 1056.0,
        },
        active: true,
    };
    assert_eq!(windows(&example("{\"windows\"")), Some(vec![notes]));
    assert_eq!(windows("{\"refused\":{}}"), None);
    assert_eq!(windows("nonsense"), None);
}

#[test]
fn the_state_is_read_as_the_page_of_interfaces_shows_it() {
    let shown = example("{\"state\"");
    let monitor = |dots| Monitor {
        id: 3,
        port: "DP-1".to_owned(),
        dots,
    };
    let part = Area {
        x: 320.0,
        y: 180.0,
        width: 640.0,
        height: 400.0,
    };
    let expected = State {
        monitors: vec![monitor((3840, 2160))],
        tablet: Some(Tablet {
            name: "Wacom Intuos S Pen".to_owned(),
            ratio: Some(1.6),
        }),
        area: Some((3, Some(part))),
    };
    assert_eq!(state(&shown).as_ref(), Some(&expected));
    let turned =
        |word: &str| shown.replace("\"turned\":\"upright\"", &format!("\"turned\":\"{word}\""));
    for (word, dots) in [
        ("left", (2160, 3840)),
        ("right", (2160, 3840)),
        ("upside-down", (3840, 2160)),
    ] {
        assert_eq!(state(&turned(word)).unwrap().monitors, [monitor(dots)]);
    }
    let began = shown.find("\"tablets\"").unwrap();
    let ended = shown.find("\"captured\"").unwrap();
    let tablets = |tablets: &str| {
        let all = format!(
            "{}\"tablets\":{tablets},{}",
            &shown[..began],
            &shown[ended..]
        );
        state(&all).unwrap()
    };
    let none = tablets("{\"all\":[],\"area\":null,\"kept\":true}");
    assert_eq!((none.tablet, none.area), (None, None));
    let waits = tablets(
        "{\"all\":[{\"name\":\"Pen\",\"width_um\":null,\"height_um\":null}],\
         \"area\":{\"monitor\":null,\"name\":\"DEL\",\"part\":null},\"kept\":true}",
    );
    assert_eq!(waits.area, None);
    assert_eq!(waits.tablet.unwrap().ratio, None);
    let whole = tablets("{\"all\":[],\"area\":{\"monitor\":3,\"part\":null},\"kept\":true}");
    assert_eq!(whole.area, Some((3, None)));
    assert_eq!(
        state(&format!("{}{}", &shown[..began], &shown[ended..])),
        None
    );
}

#[test]
fn only_a_refusal_and_silence_are_troubles() {
    assert_eq!(done(Some("{\"done\":{}}")), Ok(()));
    let refused = "{\"refused\":{\"code\":\"setting\",\"text\":\"not there\"}}";
    assert_eq!(done(Some(refused)), Err("not there".to_owned()));
    for silent in [None, Some("nonsense")] {
        assert_eq!(done(silent), Err("Bach does not answer".to_owned()));
    }
}
