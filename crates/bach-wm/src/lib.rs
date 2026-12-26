pub mod autoname;
pub mod config;
pub mod json;
pub mod kept;
mod labels;
mod later;
mod lineage;
pub mod naming;
pub mod protocol;
pub mod reload;
pub mod session;
pub mod shell;
pub mod start;
pub mod talk;
pub mod tell;
pub mod usual;
pub mod watch;

use std::collections::VecDeque;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Duration;

use bach_signs::icons::Places;
use bach_wm_model::{Order, Settings, Wm};
use wayland_client::Connection;
use wayland_client::backend::{ReadEventsGuard, WaylandError};

use bach_theme::{Followed, Part};
use kept::{HOMES, Keeper, Kind, PLACES};
use labels::Labels;
use later::Later;
use naming::Names;
use reload::{Source, Watcher};
use session::Session;
use shell::{Due, GLOBAL, Shell};
use start::Starter;
use talk::{Answered, Answering, Ask, Door};
use tell::Standing;
use watch::Board;

pub const SAYS: &str = "bach-wm: ";
pub const MAX_UNSAID: usize = 256;
pub const LAST_WORDS_WAIT: Duration = Duration::from_secs(1);

enum Said {
    Line(String),
    Settled(SyncSender<()>),
}

static SAYING: OnceLock<Option<SyncSender<Said>>> = OnceLock::new();

fn saying() -> Option<&'static SyncSender<Said>> {
    SAYING
        .get_or_init(|| {
            let (says, heard) = sync_channel::<Said>(MAX_UNSAID);
            std::thread::Builder::new()
                .name("bach-wm-says".to_string())
                .spawn(move || {
                    for said in heard {
                        match said {
                            Said::Line(line) => {
                                let _ = writeln!(std::io::stderr().lock(), "{SAYS}{line}");
                            }
                            Said::Settled(done) => {
                                let _ = done.try_send(());
                            }
                        }
                    }
                })
                .ok()
                .map(|_| says)
        })
        .as_ref()
}

pub fn say(line: &str) {
    if let Some(says) = saying() {
        let _ = says.try_send(Said::Line(line.to_string()));
    }
}

pub fn say_last(line: &str) {
    say(line);
    let Some(says) = saying() else {
        return;
    };
    let (done, settled) = sync_channel(1);
    if says.try_send(Said::Settled(done)).is_ok() {
        let _ = settled.recv_timeout(LAST_WORDS_WAIT);
    }
}

#[derive(Default)]
pub struct Beside {
    pub state: Option<PathBuf>,
    pub source: Option<Source>,
    pub socket: Option<PathBuf>,
    pub session: Option<Session>,
    pub standing: Standing,
    pub icons: Places,
    pub theme: Option<Followed>,
}

struct Batch {
    after: u64,
    orders: Vec<Order>,
    asked: Option<Ask>,
}

fn carry_out(shell: &mut Shell, starter: &Starter, orders: Vec<Order>) -> Result<(), String> {
    let mut all = Ok(());
    for order in orders {
        match order {
            Order::Spawn(argv) => all = all.and(starter.start(argv)),
            Order::SpawnWhileLocked(argv) => all = all.and(starter.start_while_locked(argv)),
            Order::SpawnForPad(pad, argv) => {
                let started = starter.start(argv);
                if started.is_err() {
                    shell.wm.not_started(&pad);
                }
                all = all.and(started);
            }
            Order::Close(id) => shell.close(id),
            Order::Kill(id) => shell.kill(id),
            Order::Mode(name) => say(&format!("mode {name}")),
        }
    }
    all
}

fn done(all: Result<(), String>) -> Answered<Answering> {
    all.map(|()| Answering::Text(Box::new(|| Ok(String::new()))))
}

fn put_off(shell: &mut Shell, batches: &mut VecDeque<Batch>, asked: Option<(Ask, Vec<Order>)>) {
    let after = shell.default_told;
    if !shell.wm.default_waits() && !shell.orders.is_empty() {
        batches.push_back(Batch {
            after,
            orders: std::mem::take(&mut shell.orders),
            asked: None,
        });
    }
    match asked {
        Some((ask, orders)) if orders.is_empty() => ask.answer(done(Ok(()))),
        Some((ask, orders)) => batches.push_back(Batch {
            after,
            orders,
            asked: Some(ask),
        }),
        None => {}
    }
}

fn carry_out_what_can_be(shell: &mut Shell, starter: &Starter, batches: &mut VecDeque<Batch>) {
    while let Some(batch) = batches.pop_front_if(|batch| batch.after <= shell.default_heard) {
        let all = carry_out(shell, starter, batch.orders);
        match batch.asked {
            Some(ask) => ask.answer(done(all)),
            None => all.unwrap_or_else(|error| say(&error)),
        }
    }
}

fn is_a_question(shell: &Shell, words: &[String]) -> bool {
    watch::asks_to_watch(words) || naming::asks_to_name(words) || shell.question(words).is_some()
}

fn tells(shell: &Shell, board: &Board, names: &Names, words: &[String]) -> Answered<Answering> {
    if let Some((question, json)) = shell.question(words) {
        return Ok(Answering::Text(shell.tells(question, json)));
    }
    if naming::asks_to_name(words) {
        let naming = names.naming(|| board.watch(Vec::new(), shell.wm.state()));
        return naming.map(Answering::Name);
    }
    let topics = watch::topics(words)?;
    board.watch(topics, shell.wm.state()).map(Answering::Watch)
}

pub fn run(settings: Settings, beside: Beside) -> Result<(), String> {
    let connection = Connection::connect_to_env().map_err(|e| format!("cannot reach Bach: {e}"))?;
    serve(&connection, settings, beside)
}

pub fn serve(connection: &Connection, settings: Settings, beside: Beside) -> Result<(), String> {
    let Beside {
        state,
        source,
        mut socket,
        mut session,
        standing,
        icons,
        theme,
    } = beside;
    let mut settings = settings;
    let colours = theme.as_ref().map(|theme| theme.colours_of(Part::Windows));
    let mut dress = colours.map(config::dress);
    if let Some(dress) = dress {
        settings.wears(dress);
    }
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    let mut wm = Wm::new(settings);
    let folder = state.as_deref();
    let homes = folder
        .is_some_and(|folder| kept::taken(HOMES, folder, |text| wm.homes_read(text)))
        .then(|| wm.homes_changed());
    let places = folder
        .is_some_and(|folder| kept::taken(PLACES, folder, |text| wm.places_read(text)))
        .then(|| wm.places_changed());
    let mut shell = Shell::new(wm, standing);
    shell.labels = Labels::with(icons);
    if let Some(colours) = colours {
        shell.labels.wears(colours);
    }
    connection.display().get_registry(&handle, ());
    queue
        .roundtrip(&mut shell)
        .map_err(|e| format!("Bach did not answer: {e}"))?;
    let Some(manager) = shell.manager.clone() else {
        return Err(format!(
            "Bach offers no {GLOBAL} here; let Bach start bach-wm by itself, or start it with `bachctl wm take`"
        ));
    };
    shell.labels.begins(connection, &handle);
    let starter = Starter::new()?;
    let keeps = |kind: Kind, known: Option<String>| {
        Keeper::new(kind, folder?, known?)
            .map_err(|error| say(&error))
            .ok()
    };
    let mut keeps_homes = keeps(HOMES, homes);
    let mut keeps_places = keeps(PLACES, places);
    let asks = connection.clone();
    let wake = move || {
        manager.manage_dirty();
        let _ = asks.flush();
    };
    let watches = source.is_some() || theme.is_some();
    let watcher = watches.then(|| Watcher::new(source, theme, wake.clone()));
    let watcher = watcher.transpose().unwrap_or_else(|error| {
        say(&error);
        None
    });
    let mut door: Option<Door> = None;
    let mut batches = VecDeque::new();
    let board = Board::default();
    let names = Names::new(wake.clone());
    let mut later = Later::new(wake.clone());
    say("waiting for Bach to hand over control");
    loop {
        queue
            .blocking_dispatch(&mut shell)
            .map_err(|e| format!("lost Bach: {e}"))?;
        if shell.unavailable {
            return Err("Bach has another window manager in control".to_string());
        }
        if shell.finished {
            say("Bach took control back");
            return Ok(());
        }
        if shell.due == Some(Due::Manage) {
            shell.old_bindings_go();
            let news = watcher.as_ref().map(Watcher::news).unwrap_or_default();
            if let Some(standing) = news.standing {
                shell.standing = standing;
            }
            if let Some(colours) = news.colours {
                shell.labels.wears(colours);
            }
            let new_dress = news.colours.map(config::dress);
            dress = new_dress.or(dress);
            if let Some(mut settings) = news.settings {
                if let Some(dress) = dress {
                    settings.wears(dress);
                }
                shell.take_settings(settings, &handle);
            } else if let Some(dress) = new_dress {
                shell.wm.wears(dress);
            }
            if let Some(names) = names.news() {
                shell.wm.names_given(&names);
            }
            shell.takes_what_was_typed();
        }
        let mut question = None;
        let mut asked = None;
        if shell.due == Some(Due::Manage)
            && let Some(door) = &mut door
        {
            if !shell.acted
                && let Some(ask) = door.one()
            {
                if is_a_question(&shell, &ask.words) {
                    question = Some(ask);
                } else {
                    match shell.asked(&ask.words) {
                        Ok(orders) => asked = Some((ask, orders)),
                        Err(why) => ask.answer(Err(why)),
                    }
                }
            }
            if door.waits() {
                wake();
            }
        }
        match shell.due.take() {
            Some(Due::Manage) => {
                shell.manage(connection, &handle);
                if let Some(ask) = question {
                    let answer = tells(&shell, &board, &names, &ask.words);
                    ask.answer(answer);
                }
                if let Some(path) = socket.take() {
                    door = Door::open(path, wake.clone())
                        .map_err(|error| say(&error))
                        .ok();
                }
            }
            Some(Due::Render) => {
                shell.render(&handle);
                if let Some(at) = shell.lingers_until() {
                    later.wakes_at(at);
                }
                shell.asks_for_the_note(connection, &handle);
                board.post(|| shell.wm.state());
                if let Some(keeper) = &mut keeps_homes {
                    keeper.keep(shell.wm.homes_changed());
                }
                if let Some(keeper) = &mut keeps_places {
                    keeper.keep(shell.wm.places_changed());
                }
            }
            None => {}
        }
        connection.flush().map_err(|e| format!("lost Bach: {e}"))?;
        put_off(&mut shell, &mut batches, asked);
        carry_out_what_can_be(&mut shell, &starter, &mut batches);
        let opened = door.as_mut().map(|door| door.publish(|| quiet(connection)));
        if let Some(Err(why)) = opened {
            say(&why);
            door = None;
        }
        if let Some(begin) = shell.begins() {
            session::begin(begin, session.take(), starter.clone())
                .unwrap_or_else(|error| say(&error));
        }
    }
}

fn quiet(connection: &Connection) -> bool {
    match connection.prepare_read().map(ReadEventsGuard::read) {
        Some(Ok(events)) => events == 0,
        Some(Err(WaylandError::Io(error))) => error.kind() == ErrorKind::WouldBlock,
        Some(Err(_)) | None => false,
    }
}

#[cfg(test)]
mod tests {
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc::Receiver;

    use super::*;
    use crate::start::Start;
    use crate::tell::Question;
    use bach_wm_model::Settings;

    #[test]
    fn bach_wm_opens_its_socket_only_while_bach_is_there_and_all_it_said_is_heard() {
        let (ours, mut bach) = UnixStream::pair().unwrap();
        let connection = Connection::from_socket(ours).unwrap();
        let mut queue = connection.new_event_queue();
        let wm = Wm::new(Settings::i3(vec!["true".to_string()]));
        let mut shell = Shell::new(wm, Standing::default());
        connection.display().get_registry(&queue.handle(), ());
        assert!(quiet(&connection));
        let global = [2_u32, 28 << 16, 1, 5, u32::from_ne_bytes(*b"some"), 0, 1];
        let bytes: Vec<u8> = global.into_iter().flat_map(u32::to_ne_bytes).collect();
        bach.write_all(&bytes).unwrap();
        assert!(!quiet(&connection));
        assert_eq!(queue.dispatch_pending(&mut shell).unwrap(), 1);
        assert!(quiet(&connection));
        let _held_by_a_program_being_started = bach.try_clone().unwrap();
        bach.shutdown(Shutdown::Both).unwrap();
        assert!(!quiet(&connection));
        assert!(queue.blocking_dispatch(&mut shell).is_err());
    }

    #[test]
    fn a_mode_whose_name_looks_like_a_question_can_still_be_entered() {
        let words =
            |line: &str| -> Vec<String> { line.split(' ').map(ToString::to_string).collect() };
        let shell = |file: &str| {
            let settings = config::from_bytes(file.as_bytes(), vec!["true".to_string()]).unwrap();
            Shell::new(Wm::new(settings), Standing::default())
        };
        let asks = Some((Question::Mode, true));
        let i3 = shell("version 1\n");
        assert_eq!(i3.question(&words("mode --json")), asks);
        assert_eq!(i3.question(&words("--json mode")), asks);
        let mut odd =
            shell("version 1\nmode \"--json\" {\n  bind \"Escape\" mode \"default\"\n}\n");
        assert_eq!(odd.question(&words("mode --json")), None);
        let entered = vec![Order::Mode("--json".to_string())];
        assert_eq!(odd.asked(&words("mode --json")), Ok(entered));
        assert_eq!(odd.wm.mode(), "--json");
        assert_eq!(odd.question(&words("--json mode")), asks);
        assert_eq!(odd.question(&words("mode")), Some((Question::Mode, false)));
    }

    fn named(heard: &Receiver<Start>) -> Vec<Vec<String>> {
        heard.try_iter().map(|start| start.argv).collect()
    }

    #[test]
    fn a_program_that_cannot_be_started_is_refused_to_who_asked_for_it() {
        let mut settings = Settings::i3(vec!["true".to_string()]);
        let kitty = vec!["kitty".to_string()];
        settings.scratchpads.insert("term".to_string(), kitty);
        let mut shell = Shell::new(Wm::new(settings), Standing::default());
        let (asks, heard) = sync_channel(1);
        let starter = Starter::asking(asks);
        let run = ["run", "touch", "a"].map(ToString::to_string);
        let does = |shell: &mut Shell, words: &[String]| {
            let orders = shell.asked(words)?;
            carry_out(shell, &starter, orders)
        };
        assert!(does(&mut shell, &run).is_ok());
        let why = does(&mut shell, &run).err().unwrap();
        assert!(why.contains("already wait to be started"), "{why}");
        let call = ["scratchpad", "term"].map(ToString::to_string);
        assert!(does(&mut shell, &call).is_err());
        assert_eq!(named(&heard), [["touch", "a"]]);
        assert!(does(&mut shell, &call).is_ok());
        assert_eq!(named(&heard), [["kitty"]]);
        assert!(does(&mut shell, &run).is_ok());
        assert!(shell.orders.is_empty());
    }

    #[test]
    fn programs_start_once_bach_knows_their_screen_and_each_command_hears_of_its_own() {
        let mut shell = Shell::new(
            Wm::new(Settings::i3(vec!["true".to_string()])),
            Standing::default(),
        );
        let (asks, starts) = sync_channel(1);
        let starter = Starter::asking(asks);
        let mut batches = VecDeque::new();
        let spawn = |name: &str| vec![Order::Spawn(vec![name.to_string()])];
        let (first, first_hears) = sync_channel(1);
        let (second, second_hears) = sync_channel(1);
        let (moves, moves_hears) = sync_channel(1);

        shell.default_told = 1;
        let asked = Some((Ask::heard_by(first), spawn("first")));
        put_off(&mut shell, &mut batches, asked);
        shell.default_told = 2;
        shell.orders = spawn("key");
        let asked = Some((Ask::heard_by(second), spawn("second")));
        put_off(&mut shell, &mut batches, asked);
        let asked = Some((Ask::heard_by(moves), Vec::new()));
        put_off(&mut shell, &mut batches, asked);
        assert!(moves_hears.try_recv().unwrap().is_ok());

        carry_out_what_can_be(&mut shell, &starter, &mut batches);
        assert!(starts.try_recv().is_err());
        assert!(first_hears.try_recv().is_err());

        shell.default_heard = 1;
        carry_out_what_can_be(&mut shell, &starter, &mut batches);
        assert!(first_hears.try_recv().unwrap().is_ok());
        assert!(second_hears.try_recv().is_err());
        assert_eq!(named(&starts), [["first"]]);

        shell.default_heard = 2;
        carry_out_what_can_be(&mut shell, &starter, &mut batches);
        assert_eq!(named(&starts), [["key"]]);
        assert!(second_hears.try_recv().unwrap().is_err());
        assert!(batches.is_empty());
    }
}
