use std::io::Write;
use std::os::unix::net::UnixStream;

use super::*;

#[test]
fn a_file_saved_before_the_programs_start_does_not_change_what_starts() {
    let program = |name: &str| vec![name.to_string()];
    let settings = |once: &str, always: &str| Settings {
        autostart: vec![program(once)],
        autostart_always: vec![program(always)],
        ..Settings::i3(program("true"))
    };
    let begins = |login: bool| {
        let (ours, mut bach) = UnixStream::pair().unwrap();
        let connection = Connection::from_socket(ours).unwrap();
        let mut queue = connection.new_event_queue();
        let handle = queue.handle();
        let mut shell = Shell::new(Wm::new(settings("bar", "script")), Standing::default());
        shell.begins = Begins::AfterRound { login };
        shell.take_settings(settings("late bar", "late script"), &handle);
        shell.asks_for_the_note(&connection, &handle);
        assert_eq!(shell.begins(), None);
        shell.take_settings(settings("later bar", "later script"), &handle);
        let done = [2_u32, 12 << 16, 0];
        let bytes: Vec<u8> = done.into_iter().flat_map(u32::to_ne_bytes).collect();
        bach.write_all(&bytes).unwrap();
        assert_eq!(queue.blocking_dispatch(&mut shell).unwrap(), 1);
        let begin = shell.begins().unwrap();
        assert_eq!(begin.login, login);
        assert_eq!(shell.begins(), None);
        begin.programs
    };
    assert_eq!(begins(true), [["bar"], ["script"]]);
    assert_eq!(begins(false), [["script"]]);
}
