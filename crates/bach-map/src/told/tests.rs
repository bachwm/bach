use super::*;

const LINE: &str = r##"{"windows":[
{"id":7,"workspace":3,"focused":true,"urgent":false,"floating":false,"fullscreen":false,"maximized":false,"rect":{"x":-20,"y":40,"width":600,"height":500}},
{"id":8,"app_id":"kitty","title":"vim notes","process":77,"workspace":4,"focused":false,"urgent":true,"behind":null,"rect":null,"spot":{"x":5,"y":6,"width":7,"height":8}},
{"id":11,"app_id":"foot","workspace":4,"behind":8,"rect":null,"spot":{"x":5,"y":6,"width":7,"height":8}},
{"id":null,"workspace":3,"rect":{"x":0,"y":0,"width":1,"height":1}},
{"id":9,"workspace":null,"rect":{"x":0,"y":0,"width":1,"height":1}},
{"id":10,"workspace":3,"urgent":true,"floating":true,"maximized":true,"rect":{"x":1,"y":2,"width":3,"height":4},"stack":5}],
"workspaces":[
{"number":3,"name":"3 kitty","given_name":null,"monitor":"desk","monitor_index":1,"shown":true,"focused":true,"urgent":false,"layout":"dwindle"},
{"number":4,"name":"mail","given_name":"mail","monitor":null,"monitor_index":null,"shown":false,"focused":false,"urgent":true,"layout":"scrolling"},
{"name":"none"}],
"monitors":[
{"held":true,"workspace":3,"rect":{"x":0,"y":0,"width":1,"height":1},"free":{"x":0,"y":0,"width":1,"height":1}},
{"name":"desk","held":false,"workspace":3,"rect":{"x":100,"y":0,"width":800,"height":600},"free":{"x":100,"y":30,"width":800,"height":570}}]}"##;

fn at(x: f64, y: f64, width: f64, height: f64) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn windows_that_are_seen_and_monitors_that_are_there_are_read() {
    let told = Told::read(&LINE.replace('\n', "")).unwrap();
    let ids: Vec<u64> = told.windows.iter().map(|window| window.id).collect();
    assert_eq!(ids, [7, 10]);
    let first = &told.windows[0];
    assert_eq!(first.area, at(-20.0, 40.0, 600.0, 500.0));
    assert!(first.focused && !first.urgent && !first.floating && !first.covers);
    let last = &told.windows[1];
    assert!(!last.focused && last.urgent && last.floating && last.covers);
    assert_eq!((first.stack, last.stack), (0, 5));
    let monitor = Monitor {
        index: 1,
        area: at(100.0, 0.0, 800.0, 600.0),
        free: at(100.0, 30.0, 800.0, 570.0),
        workspace: 3,
    };
    assert_eq!(told.monitors, [monitor]);
}

#[test]
fn what_is_no_answer_of_bach_wm_is_nothing() {
    for line in [
        "",
        "{}",
        "[]",
        "{\"windows\":[]}",
        "{\"windows\":3,\"monitors\":[]}",
    ] {
        assert_eq!(Told::read(line), None, "{line}");
    }
}

#[test]
fn the_colours_of_the_border_are_the_colours_of_the_focus() {
    let line = "{\"border\":{\"focused\":\"#33ccff\",\"focused_to\":\"#00ff9980\"}}";
    let wanted = [[0x33, 0xcc, 0xff, 0xff], [0x00, 0xff, 0x99, 0x80]];
    assert_eq!(shades(line), Some(wanted));
    for wrong in ["33ccff", "#33cc", "#zzzzzz", ""] {
        assert_eq!(shades(&line.replace("#33ccff", wrong)), None, "{wrong}");
    }
}

#[test]
fn windows_out_of_view_are_told_by_their_spot_and_workspaces_with_the_name_they_were_given() {
    let told = Told::read(&LINE.replace('\n', "")).unwrap();
    let away = Tenant {
        id: 8,
        workspace: 4,
        app: "kitty".to_string(),
        title: "vim notes".to_string(),
        process: Some(77),
        runs: Vec::new(),
        sign: Sign::default(),
        spot: at(5.0, 6.0, 7.0, 8.0),
        focused: false,
        urgent: true,
        floating: false,
    };
    assert_eq!(told.tenants, [away]);
    let here = Workspace {
        number: 3,
        name: None,
        monitor: Some(1),
        shown: true,
        focused: true,
        urgent: false,
        scrolls: false,
    };
    let mail = Workspace {
        number: 4,
        name: Some("mail".to_string()),
        monitor: None,
        shown: false,
        focused: false,
        urgent: true,
        scrolls: true,
    };
    assert_eq!(told.workspaces, [here, mail]);
}
