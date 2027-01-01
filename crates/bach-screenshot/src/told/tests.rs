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

#[test]
fn each_request_names_the_run_that_the_first_one_was_told_and_gets_one_line() {
    let name = format!("bach-screenshot-told-{}", std::process::id());
    let path = std::env::temp_dir().join(name);
    let listener = UnixListener::bind(&path).unwrap();
    let answers = ["{\"state\":{}}\n", "{\"done\":{}}\n", ""];
    let greeting = example("{\"bach-control\"") + "\n";
    let bach = thread::spawn(move || {
        let mut heard = Vec::new();
        for answer in answers {
            let mut stream = listener.accept().unwrap().0;
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            for says in [&greeting, answer] {
                heard.push(lines.next().unwrap().unwrap());
                stream.write_all(says.as_bytes()).unwrap();
            }
        }
        heard
    });
    let mut asks = Bach::at(path.clone());
    let told = ["state", "tablet keep", "tablet revert"].map(|request| asks.asked(request));
    let whole = |answer: &str| Some(answer.to_owned()).filter(|answer| !answer.is_empty());
    assert_eq!(told, answers.map(whole));
    let first = "bach-control 1";
    let again = "bach-control 1 9f2c61d07be4a853";
    assert_eq!(
        bach.join().unwrap(),
        [first, "state", again, "tablet keep", again, "tablet revert"]
    );
    fs::remove_file(path).unwrap();
    assert_eq!(Bach::at("/nowhere".into()).asked("windows"), None);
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
        quarters: 0,
        area: Some((3, Some(part))),
    };
    assert_eq!(state(&shown).as_ref(), Some(&expected));
    let turned =
        |word: &str| shown.replace("\"turned\":\"upright\"", &format!("\"turned\":\"{word}\""));
    for (word, quarters, dots) in [
        ("right", 1, (2160, 3840)),
        ("upside-down", 2, (3840, 2160)),
        ("left", 3, (2160, 3840)),
    ] {
        let told = state(&turned(word)).unwrap();
        assert_eq!(
            (told.quarters, told.monitors),
            (quarters, vec![monitor(dots)])
        );
    }
    let endless = shown.replace("\"width\":3840", "\"width\":4294967295");
    assert_eq!(state(&endless).unwrap().monitors, []);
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
fn everything_but_done_is_trouble() {
    assert_eq!(done(Some("{\"done\":{}}")), Ok(()));
    let refused = "{\"refused\":{\"code\":\"setting\",\"text\":\"not there\"}}";
    assert_eq!(done(Some(refused)), Err("not there".to_owned()));
    for strange in [
        None,
        Some("nonsense"),
        Some("null"),
        Some("{\"refused\":{}}"),
    ] {
        assert_eq!(done(strange), Err("Bach does not answer".to_owned()));
    }
}
