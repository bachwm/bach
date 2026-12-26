use bach_model::{Point, Turn};

use super::heads::{
    HEADS, Head, HeadAsk, HeadMode, HeadShown, HeadWish, MODES, settings_wished, turn_of,
};
use super::lifecycle::server;
use super::outputs::told_turn;
use super::toplevels::events;
use super::wire::{Wire, answers, bind, error, globals, word, words};
use super::*;
use bach_model::{Scale, Setting, Wanted};

const MANAGER: &str = "zwlr_output_manager_v1";
const HEAD: u32 = 0;
const DONE: u32 = 1;
const FINISHED_MANAGER: u32 = 2;
const NAME: u32 = 0;
const DESCRIPTION: u32 = 1;
const MODE: u32 = 3;
const ENABLED: u32 = 4;
const CURRENT: u32 = 5;
const POSITION: u32 = 6;
const SCALE: u32 = 8;
const FINISHED_HEAD: u32 = 9;
const SIZE: u32 = 0;
const SUCCEEDED: u32 = 0;
const FAILED: u32 = 1;
const CANCELLED: u32 = 2;

type Heard = Vec<(u32, u32, Vec<u8>)>;

fn full_hd() -> HeadMode {
    HeadMode {
        width: 1920,
        height: 1080,
        refresh: 60_000,
    }
}

fn small() -> HeadMode {
    HeadMode {
        width: 1280,
        height: 720,
        refresh: 60_000,
    }
}

fn lit(port: &str, x: i32) -> Head {
    Head {
        port: port.to_owned(),
        called: format!("DEL-U2720Q-{port}"),
        millimetres: (600, 340),
        modes: vec![full_hd(), small()],
        shown: Some(HeadShown {
            mode: small(),
            at: Point { x, y: 0 },
            scale: 180,
            turn: Turn::Upright,
            flipped: false,
        }),
    }
}

fn dark(port: &str) -> Head {
    Head {
        shown: None,
        ..lit(port, 0)
    }
}

fn text_of(body: &[u8]) -> String {
    let length = word(body, 0) as usize;
    String::from_utf8(body[4..4 + length.saturating_sub(1)].to_vec()).unwrap()
}

struct Tool {
    wire: Wire,
    manager: u32,
}

impl Tool {
    fn new(server: &mut Server) -> (Tool, Heard) {
        Tool::bound(server, 4)
    }

    fn bound(server: &mut Server, version: u32) -> (Tool, Heard) {
        let mut wire = Wire::new(server);
        let registry = wire.id();
        wire.send(1, 1, &words(&[registry]));
        let found = globals(&wire.read(server), registry);
        let (name, _) = found
            .iter()
            .find(|(_, interface)| interface == MANAGER)
            .unwrap();
        let manager = wire.id();
        wire.send(registry, 0, &bind(*name, MANAGER, version, manager));
        let heard = events(&wire.read(server));
        (Tool { wire, manager }, heard)
    }

    fn heard(&mut self, server: &mut Server) -> Heard {
        events(&self.wire.read(server))
    }

    fn heads(&self, heard: &Heard) -> Vec<u32> {
        heard
            .iter()
            .filter(|(from, opcode, _)| *from == self.manager && *opcode == HEAD)
            .map(|(_, _, body)| word(body, 0))
            .collect()
    }

    fn serials(&self, heard: &Heard) -> Vec<u32> {
        heard
            .iter()
            .filter(|(from, opcode, _)| *from == self.manager && *opcode == DONE)
            .map(|(_, _, body)| word(body, 0))
            .collect()
    }

    fn configuration(&mut self, serial: u32) -> u32 {
        let configuration = self.wire.id();
        self.wire
            .send(self.manager, 0, &words(&[configuration, serial]));
        configuration
    }

    fn tries(&mut self, server: &mut Server, serial: u32, opcode: u32, heads: &[u32]) -> Vec<u32> {
        let configuration = self.configuration(serial);
        for head in heads {
            self.wire.send(configuration, 1, &words(&[*head]));
        }
        self.wire.send(configuration, opcode, &[]);
        self.heard(server)
            .iter()
            .filter(|(from, _, _)| *from == configuration)
            .map(|(_, opcode, _)| *opcode)
            .collect()
    }
}

fn of(heard: &Heard, object: u32, opcode: u32) -> Vec<Vec<u8>> {
    heard
        .iter()
        .filter(|(from, code, _)| *from == object && *code == opcode)
        .map(|(_, _, body)| body.clone())
        .collect()
}

fn offering(heads: Vec<Head>) -> Server {
    let mut server = server();
    server.offers_heads();
    server.heads(heads);
    server
}

#[test]
fn a_screen_tool_hears_every_monitor_with_its_modes_and_where_the_lit_ones_stand() {
    let mut server = offering(vec![lit("DP-1", 1280), dark("HDMI-A-1")]);
    let (tool, heard) = Tool::new(&mut server);
    let heads = tool.heads(&heard);
    assert_eq!(heads.len(), 2);
    assert_eq!(tool.serials(&heard).len(), 1);
    let (first, second) = (heads[0], heads[1]);
    assert_eq!(text_of(&of(&heard, first, NAME)[0]), "DP-1");
    assert_eq!(
        text_of(&of(&heard, first, DESCRIPTION)[0]),
        "DEL-U2720Q-DP-1 (DP-1)"
    );
    let modes: Vec<u32> = of(&heard, first, MODE)
        .iter()
        .map(|body| word(body, 0))
        .collect();
    assert_eq!(modes.len(), 2);
    assert_eq!(
        of(&heard, modes[1], SIZE)
            .iter()
            .map(|body| (word(body, 0), word(body, 4)))
            .collect::<Vec<_>>(),
        [(1280, 720)]
    );
    assert_eq!(word(&of(&heard, first, ENABLED)[0], 0), 1);
    assert_eq!(word(&of(&heard, first, CURRENT)[0], 0), modes[1]);
    let position = &of(&heard, first, POSITION)[0];
    assert_eq!((word(position, 0), word(position, 4)), (1280, 0));
    let scale = &of(&heard, first, SCALE)[0];
    assert_eq!(word(scale, 0), 384);
    assert_eq!(word(&of(&heard, second, ENABLED)[0], 0), 0);
    assert!(of(&heard, second, CURRENT).is_empty());
    assert!(of(&heard, second, POSITION).is_empty());
}

#[test]
fn a_changed_monitor_is_told_anew_under_a_new_serial_and_the_others_are_left_alone() {
    let mut server = offering(vec![lit("DP-1", 0), lit("DP-2", 1280)]);
    let (mut tool, heard) = Tool::new(&mut server);
    let before = tool.heads(&heard);
    let first_serial = tool.serials(&heard)[0];
    assert!(!server.heads(vec![lit("DP-1", 0), lit("DP-2", 1280)]));
    assert!(server.heads(vec![lit("DP-1", 0), dark("DP-2")]));
    server.flush().unwrap();
    let heard = tool.heard(&mut server);
    assert!(of(&heard, before[0], FINISHED_HEAD).is_empty());
    assert_eq!(of(&heard, before[1], FINISHED_HEAD).len(), 1);
    let fresh = tool.heads(&heard);
    assert_eq!(fresh.len(), 1);
    assert_eq!(word(&of(&heard, fresh[0], ENABLED)[0], 0), 0);
    let serials = tool.serials(&heard);
    assert_eq!(serials.len(), 1);
    assert_ne!(serials[0], first_serial);
    assert!(server.heads(vec![lit("DP-1", 0)]));
    server.flush().unwrap();
    let heard = tool.heard(&mut server);
    assert_eq!(of(&heard, fresh[0], FINISHED_HEAD).len(), 1);
    assert!(tool.heads(&heard).is_empty());
}

#[test]
fn a_change_asked_on_the_screens_told_waits_for_bach_s_answer_and_one_on_older_screens_is_cancelled()
 {
    let mut server = offering(vec![lit("DP-1", 0)]);
    let (mut tool, heard) = Tool::new(&mut server);
    let serial = tool.serials(&heard)[0];
    let heads = tool.heads(&heard);
    assert!(!server.screens_waiting());
    assert_eq!(
        tool.tries(&mut server, serial, 2, &heads),
        Vec::<u32>::new()
    );
    assert!(server.screens_waiting());
    let asked = server.screens_asked(vec![lit("DP-1", 0)]).unwrap();
    assert!(!server.screens_waiting());
    assert!(!asked.test);
    assert_eq!(
        asked.heads,
        [HeadAsk {
            port: "DP-1".to_string(),
            wish: None
        }]
    );
    assert!(server.screens_asked(vec![lit("DP-1", 0)]).is_none());
    asked.answer(true);
    server.flush().unwrap();
    let heard = tool.heard(&mut server);
    assert_eq!(
        heard
            .iter()
            .filter(|(_, opcode, _)| *opcode == SUCCEEDED)
            .count(),
        1
    );
    assert_eq!(
        tool.tries(&mut server, serial, 3, &heads),
        Vec::<u32>::new()
    );
    assert_eq!(tool.tries(&mut server, serial, 2, &heads), [FAILED]);
    let asked = server.screens_asked(vec![lit("DP-1", 0)]).unwrap();
    assert!(asked.test);
    asked.answer(false);
    server.flush().unwrap();
    let heard = tool.heard(&mut server);
    assert_eq!(
        heard
            .iter()
            .filter(|(_, opcode, _)| *opcode == FAILED)
            .count(),
        1
    );
    assert!(server.heads(vec![dark("DP-1")]));
    server.flush().unwrap();
    tool.heard(&mut server);
    assert_eq!(tool.tries(&mut server, serial, 2, &[]), [CANCELLED]);
    assert_eq!(tool.tries(&mut server, serial, 3, &heads), [CANCELLED]);
}

#[test]
fn a_change_asked_just_before_a_monitor_is_replaced_on_its_port_is_cancelled() {
    let mut server = offering(vec![lit("DP-1", 0)]);
    let (mut tool, heard) = Tool::new(&mut server);
    let serial = tool.serials(&heard)[0];
    let head = tool.heads(&heard)[0];
    let configuration = tool.configuration(serial);
    tool.wire.send(configuration, 1, &words(&[head]));
    tool.wire.send(configuration, 2, &[]);
    assert!(tool.heard(&mut server).is_empty());
    let other = Head {
        called: "Other Maker 2".to_string(),
        ..lit("DP-1", 0)
    };
    assert!(server.screens_asked(vec![other.clone()]).is_none());
    server.flush().unwrap();
    let answers: Vec<u32> = tool
        .heard(&mut server)
        .iter()
        .filter(|(from, _, _)| *from == configuration)
        .map(|(_, opcode, _)| *opcode)
        .collect();
    assert_eq!(answers, [CANCELLED]);
    assert!(server.screens_asked(vec![other]).is_none());
}

#[test]
fn a_screen_tool_that_stops_is_told_it_is_finished_and_hears_no_more() {
    let mut server = offering(vec![lit("DP-1", 0)]);
    let (mut tool, heard) = Tool::new(&mut server);
    let head = tool.heads(&heard)[0];
    tool.wire.send(tool.manager, 1, &[]);
    let heard = tool.heard(&mut server);
    assert_eq!(of(&heard, head, FINISHED_HEAD).len(), 1);
    assert_eq!(of(&heard, tool.manager, FINISHED_MANAGER).len(), 1);
    assert!(server.heads(vec![dark("DP-1")]));
    server.flush().unwrap();
    assert!(tool.heard(&mut server).is_empty());
}

#[test]
fn at_most_so_many_monitors_and_modes_are_told() {
    let mut many: Vec<Head> = (0..=HEADS).map(|at| dark(&format!("DP-{at}"))).collect();
    many[0].modes = (0..=MODES)
        .map(|at| HeadMode {
            width: 640 + i32::try_from(at).unwrap(),
            height: 480,
            refresh: 60_000,
        })
        .collect();
    let mut server = offering(many);
    let (tool, heard) = Tool::new(&mut server);
    let heads = tool.heads(&heard);
    assert_eq!(heads.len(), HEADS);
    assert_eq!(of(&heard, heads[0], MODE).len(), MODES);
}

fn with_modes(count: usize, lit_at: Option<usize>) -> Head {
    let modes: Vec<HeadMode> = (0..count)
        .map(|at| HeadMode {
            width: 640 + i32::try_from(at).unwrap(),
            height: 480,
            refresh: 60_000,
        })
        .collect();
    Head {
        shown: lit_at.map(|at| HeadShown {
            mode: modes[at],
            ..lit("DP-1", 0).shown.unwrap()
        }),
        modes,
        ..dark("DP-1")
    }
}

#[test]
fn the_mode_a_lit_monitor_shows_is_told_even_past_the_limit_of_modes() {
    let mut server = offering(vec![with_modes(MODES + 1, Some(MODES))]);
    let (tool, heard) = Tool::new(&mut server);
    let head = tool.heads(&heard)[0];
    let modes: Vec<u32> = of(&heard, head, MODE)
        .iter()
        .map(|body| word(body, 0))
        .collect();
    assert_eq!(modes.len(), MODES);
    let current = word(&of(&heard, head, CURRENT)[0], 0);
    assert!(modes.contains(&current));
    let size = &of(&heard, current, SIZE)[0];
    assert_eq!(
        (word(size, 0), word(size, 4)),
        (640 + u32::try_from(MODES).unwrap(), 480)
    );
    let mut inside = offering(vec![with_modes(MODES + 1, Some(1))]);
    let (tool, heard) = Tool::new(&mut inside);
    let head = tool.heads(&heard)[0];
    let current = word(&of(&heard, head, CURRENT)[0], 0);
    let size = &of(&heard, current, SIZE)[0];
    assert_eq!((word(size, 0), word(size, 4)), (641, 480));
}

#[test]
fn bach_lets_go_of_the_finished_monitors_of_a_tool_too_old_to_let_go_of_them_itself() {
    let mut server = offering(vec![with_modes(MODES, None)]);
    let (mut tool, _) = Tool::bound(&mut server, 2);
    for round in 1..=70 {
        let mut head = with_modes(MODES, None);
        head.millimetres = (600 + round, 340);
        assert!(server.heads(vec![head]));
        server.flush().unwrap();
        tool.heard(&mut server);
    }
    assert!(answers(&mut tool.wire, &mut server));
    for round in 1..=130 {
        let heads = (0..HEADS)
            .map(|at| Head {
                modes: Vec::new(),
                millimetres: (600 + round, 340),
                ..dark(&format!("DP-{at}"))
            })
            .collect();
        assert!(server.heads(heads));
        server.flush().unwrap();
        tool.heard(&mut server);
    }
    assert!(answers(&mut tool.wire, &mut server));
}

#[test]
fn a_tool_that_can_let_go_of_a_finished_monitor_lets_go_of_it_itself() {
    let mut server = offering(vec![lit("DP-1", 0)]);
    let (mut tool, heard) = Tool::new(&mut server);
    let head = tool.heads(&heard)[0];
    let modes: Vec<u32> = of(&heard, head, MODE)
        .iter()
        .map(|body| word(body, 0))
        .collect();
    assert!(server.heads(vec![dark("DP-1")]));
    server.flush().unwrap();
    let heard = tool.heard(&mut server);
    let fresh = tool.heads(&heard)[0];
    assert!(fresh != head && !modes.contains(&fresh));
    for mode in of(&heard, fresh, MODE) {
        assert!(!modes.contains(&word(&mode, 0)) && word(&mode, 0) != head);
    }
    for mode in modes {
        tool.wire.send(mode, 0, &[]);
    }
    tool.wire.send(head, 0, &[]);
    let heard = tool.wire.read(&mut server);
    assert_eq!(error(&heard), None);
    assert!(answers(&mut tool.wire, &mut server));
}

#[test]
fn the_monitors_enabled_in_a_configuration_go_with_it() {
    let mut server = offering(vec![lit("DP-1", 0)]);
    let (mut tool, heard) = Tool::new(&mut server);
    let head = tool.heads(&heard)[0];
    let serial = tool.serials(&heard)[0];
    for _ in 0..40 {
        let configuration = tool.configuration(serial);
        let enabled = tool.wire.id();
        tool.wire.send(configuration, 0, &words(&[enabled, head]));
        tool.wire.send(configuration, 3, &[]);
        tool.wire.send(configuration, 4, &[]);
        tool.heard(&mut server);
    }
    assert!(answers(&mut tool.wire, &mut server));
}

#[test]
fn a_configuration_is_used_once_and_names_each_monitor_once() {
    for (first, older) in [(3, false), (2, false), (3, true)] {
        let mut server = offering(vec![lit("DP-1", 0)]);
        let (mut tool, heard) = Tool::new(&mut server);
        let serial = tool.serials(&heard)[0];
        let asked = if older {
            serial.wrapping_sub(1)
        } else {
            serial
        };
        let head = tool.heads(&heard)[0];
        let configuration = tool.configuration(asked);
        tool.wire.send(configuration, 1, &words(&[head]));
        tool.wire.send(configuration, first, &[]);
        tool.wire.send(configuration, 2, &[]);
        let heard = tool.wire.read(&mut server);
        assert_eq!(
            error(&heard).map(|(code, _)| code),
            Some(3),
            "{first} {older}"
        );
    }
    for twice in [0, 1] {
        let mut server = offering(vec![lit("DP-1", 0)]);
        let (mut tool, heard) = Tool::new(&mut server);
        let head = tool.heads(&heard)[0];
        let serial = tool.serials(&heard)[0];
        let configuration = tool.configuration(serial);
        tool.wire.send(configuration, 1, &words(&[head]));
        if twice == 0 {
            let enabled = tool.wire.id();
            tool.wire.send(configuration, 0, &words(&[enabled, head]));
        } else {
            tool.wire.send(configuration, 1, &words(&[head]));
        }
        let heard = tool.wire.read(&mut server);
        assert_eq!(error(&heard).map(|(code, _)| code), Some(1), "{twice}");
    }
}

#[test]
fn a_change_that_leaves_a_monitor_out_is_an_error_unless_the_monitors_changed_since() {
    let mut server = offering(vec![lit("DP-1", 0), lit("DP-2", 1280)]);
    let (mut tool, heard) = Tool::new(&mut server);
    let heads = tool.heads(&heard);
    let serial = tool.serials(&heard)[0];
    let configuration = tool.configuration(serial);
    tool.wire.send(configuration, 1, &words(&[heads[0]]));
    tool.wire.send(configuration, 3, &[]);
    let heard = tool.wire.read(&mut server);
    assert_eq!(error(&heard).map(|(code, _)| code), Some(2));
    let mut later = offering(vec![lit("DP-1", 0), lit("DP-2", 1280)]);
    let (mut tool, heard) = Tool::new(&mut later);
    let heads = tool.heads(&heard);
    let serial = tool.serials(&heard)[0];
    let configuration = tool.configuration(serial);
    tool.wire.send(configuration, 1, &words(&[heads[0]]));
    assert!(later.heads(vec![lit("DP-1", 0)]));
    later.flush().unwrap();
    tool.heard(&mut later);
    tool.wire.send(configuration, 3, &[]);
    let heard = tool.wire.read(&mut later);
    assert_eq!(error(&heard), None);
    assert!(of(&events(&heard), configuration, CANCELLED).len() == 1);
}

#[test]
fn a_configuration_keeps_only_the_monitors_its_own_manager_told() {
    let mut server = offering(vec![lit("DP-1", 0)]);
    let (mut tool, heard) = Tool::new(&mut server);
    let head = tool.heads(&heard)[0];
    let serial = tool.serials(&heard)[0];
    let configuration = tool.configuration(serial);
    let registry = tool.wire.id();
    tool.wire.send(1, 1, &words(&[registry]));
    let found = globals(&tool.wire.read(&mut server), registry);
    let (name, _) = found
        .iter()
        .find(|(_, interface)| interface == MANAGER)
        .unwrap();
    for _ in 0..50 {
        let other = tool.wire.id();
        tool.wire.send(registry, 0, &bind(*name, MANAGER, 2, other));
        let heard = tool.heard(&mut server);
        let foreign = heard
            .iter()
            .find(|(from, opcode, _)| *from == other && *opcode == HEAD)
            .map(|(_, _, body)| word(body, 0))
            .unwrap();
        tool.wire.send(configuration, 1, &words(&[foreign]));
        tool.wire.send(configuration, 1, &words(&[foreign]));
        tool.wire.send(other, 1, &[]);
        let heard = tool.wire.read(&mut server);
        assert_eq!(error(&heard), None);
    }
    tool.wire.send(configuration, 1, &words(&[head]));
    tool.wire.send(configuration, 3, &[]);
    let heard = tool.wire.read(&mut server);
    assert_eq!(error(&heard), None);
    assert_eq!(
        server.screens_asked(vec![lit("DP-1", 0)]).unwrap().heads,
        [HeadAsk {
            port: "DP-1".to_string(),
            wish: None
        }]
    );
}

#[test]
fn a_screen_tool_s_wishes_for_a_monitor_reach_bach_as_it_set_them() {
    let mut server = offering(vec![lit("DP-1", 0), dark("DP-2")]);
    let (mut tool, heard) = Tool::new(&mut server);
    let heads = tool.heads(&heard);
    let serial = tool.serials(&heard)[0];
    let first_modes: Vec<u32> = of(&heard, heads[0], MODE)
        .iter()
        .map(|body| word(body, 0))
        .collect();
    let configuration = tool.configuration(serial);
    let first = tool.wire.id();
    tool.wire.send(configuration, 0, &words(&[first, heads[0]]));
    tool.wire.send(first, 0, &words(&[first_modes[0]]));
    tool.wire.send(first, 2, &words(&[1920, 0]));
    tool.wire.send(first, 3, &words(&[4]));
    tool.wire.send(first, 4, &words(&[384]));
    let second = tool.wire.id();
    tool.wire
        .send(configuration, 0, &words(&[second, heads[1]]));
    tool.wire.send(second, 1, &words(&[1280, 720, 0]));
    tool.wire.send(configuration, 2, &[]);
    let heard = tool.wire.read(&mut server);
    assert_eq!(error(&heard), None);
    let asked = server
        .screens_asked(vec![lit("DP-1", 0), dark("DP-2")])
        .unwrap();
    assert_eq!(
        asked.heads,
        [
            HeadAsk {
                port: "DP-1".to_string(),
                wish: Some(HeadWish {
                    mode: Some(full_hd()),
                    at: Some(Point { x: 1920, y: 0 }),
                    turn: Some((Turn::Upright, true)),
                    scale_256ths: Some(384),
                    sync: None,
                }),
            },
            HeadAsk {
                port: "DP-2".to_string(),
                wish: Some(HeadWish {
                    mode: Some(HeadMode {
                        width: 1280,
                        height: 720,
                        refresh: 0
                    }),
                    ..HeadWish::default()
                }),
            },
        ]
    );
}

#[test]
fn a_setting_given_twice_or_a_mode_of_another_monitor_is_an_error() {
    for (opcode, args, code) in [
        (2, vec![0, 0], 1),
        (3, vec![9], 4),
        (4, vec![0], 5),
        (1, vec![0, 720, 0], 3),
    ] {
        let mut server = offering(vec![lit("DP-1", 0), lit("DP-2", 1280)]);
        let (mut tool, heard) = Tool::new(&mut server);
        let heads = tool.heads(&heard);
        let serial = tool.serials(&heard)[0];
        let configuration = tool.configuration(serial);
        let first = tool.wire.id();
        tool.wire.send(configuration, 0, &words(&[first, heads[0]]));
        if opcode == 2 {
            tool.wire.send(first, 2, &words(&[0, 0]));
        }
        tool.wire.send(first, opcode, &words(&args));
        let heard = tool.wire.read(&mut server);
        assert_eq!(error(&heard).map(|(code, _)| code), Some(code), "{opcode}");
    }
    let mut server = offering(vec![lit("DP-1", 0), lit("DP-2", 1280)]);
    let (mut tool, heard) = Tool::new(&mut server);
    let heads = tool.heads(&heard);
    let other_mode = word(&of(&heard, heads[1], MODE)[0], 0);
    let serial = tool.serials(&heard)[0];
    let configuration = tool.configuration(serial);
    let first = tool.wire.id();
    tool.wire.send(configuration, 0, &words(&[first, heads[0]]));
    tool.wire.send(first, 0, &words(&[other_mode]));
    let heard = tool.wire.read(&mut server);
    assert_eq!(error(&heard).map(|(code, _)| code), Some(2));
}

#[test]
fn a_mode_is_set_once_whether_from_the_list_or_as_a_custom_mode() {
    for second in [0, 1] {
        let mut server = offering(vec![lit("DP-1", 0)]);
        let (mut tool, heard) = Tool::new(&mut server);
        let head = tool.heads(&heard)[0];
        let mode = word(&of(&heard, head, MODE)[0], 0);
        let serial = tool.serials(&heard)[0];
        let configuration = tool.configuration(serial);
        let first = tool.wire.id();
        tool.wire.send(configuration, 0, &words(&[first, head]));
        tool.wire.send(first, 0, &words(&[mode]));
        assert_eq!(error(&tool.wire.read(&mut server)), None);
        if second == 0 {
            tool.wire.send(first, 0, &words(&[mode]));
        } else {
            tool.wire.send(first, 1, &words(&[1280, 720, 0]));
        }
        let heard = tool.wire.read(&mut server);
        assert_eq!(error(&heard).map(|(code, _)| code), Some(1), "{second}");
    }
}

#[test]
fn only_what_differs_from_what_a_monitor_shows_becomes_a_setting() {
    let shown = lit("DP-1", 0).shown;
    let same = HeadWish {
        mode: Some(small()),
        at: Some(Point { x: 0, y: 0 }),
        turn: Some((Turn::Upright, false)),
        scale_256ths: Some(384),
        sync: Some(false),
    };
    assert_eq!(settings_wished(shown, Some(same)), Ok(Vec::new()));
    assert_eq!(
        settings_wished(shown, Some(HeadWish::default())),
        Ok(Vec::new())
    );
    assert_eq!(settings_wished(shown, None), Ok(vec![Setting::Off(true)]));
    assert_eq!(settings_wished(None, None), Ok(Vec::new()));
    let changed = HeadWish {
        mode: Some(full_hd()),
        at: Some(Point { x: 1920, y: 0 }),
        turn: Some((Turn::Right, true)),
        scale_256ths: Some(512),
        sync: None,
    };
    assert_eq!(
        settings_wished(shown, Some(changed)),
        Ok(vec![
            Setting::Mode(Wanted {
                width: 1920,
                height: 1080,
                refresh_mhz: Some(60_000)
            }),
            Setting::Position(Point { x: 1920, y: 0 }),
            Setting::Turn(Turn::Right),
            Setting::Flip(true),
            Setting::Scale(Scale::new(240).unwrap()),
        ])
    );
    let lit_again = HeadWish {
        mode: Some(HeadMode {
            refresh: 0,
            ..small()
        }),
        ..HeadWish::default()
    };
    assert_eq!(
        settings_wished(None, Some(lit_again)),
        Ok(vec![
            Setting::Off(false),
            Setting::Mode(Wanted {
                width: 1280,
                height: 720,
                refresh_mhz: None
            }),
        ])
    );
    for wired in [257, 383, 385, 128, 832] {
        let odd = HeadWish {
            scale_256ths: Some(wired),
            ..HeadWish::default()
        };
        assert!(settings_wished(shown, Some(odd)).is_err(), "{wired}");
        let upright = Some(HeadShown {
            scale: 120,
            ..shown.unwrap()
        });
        assert!(settings_wished(upright, Some(odd)).is_err(), "{wired}");
    }
    let quarter = HeadWish {
        scale_256ths: Some(320),
        ..HeadWish::default()
    };
    assert_eq!(
        settings_wished(shown, Some(quarter)),
        Ok(vec![Setting::Scale(Scale::new(150).unwrap())])
    );
    let synced = HeadWish {
        sync: Some(true),
        ..HeadWish::default()
    };
    assert!(settings_wished(shown, Some(synced)).is_err());
}

#[test]
fn every_transform_a_tool_sets_is_the_turn_and_flip_bach_tells() {
    for turn in [Turn::Upright, Turn::Right, Turn::Left, Turn::UpsideDown] {
        for flipped in [false, true] {
            assert_eq!(
                turn_of(told_turn(turn, flipped).into()),
                Some((turn, flipped))
            );
        }
    }
}
