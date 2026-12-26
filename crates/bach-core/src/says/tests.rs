use std::sync::mpsc;

use super::*;

fn collecting() -> (Says, mpsc::Receiver<String>) {
    let (print, printed) = mpsc::channel();
    let says = Says::with(ROOM, move |_, line| {
        print.send(line.to_string()).map_err(io::Error::other)
    });
    (says, printed)
}

#[test]
fn lines_are_printed_in_the_order_they_were_said() {
    let (says, printed) = collecting();
    for line in ["one", "two", "three"] {
        says.line(line);
    }
    assert!(says.finish(Duration::from_secs(5)));
    assert_eq!(
        printed.try_iter().collect::<Vec<_>>(),
        ["one", "two", "three"]
    );
}

#[test]
fn a_reader_that_is_gone_stops_nothing() {
    let tried = Arc::new(AtomicU64::new(0));
    let count = Arc::clone(&tried);
    let says = Says::with(ROOM, move |_, _| {
        count.fetch_add(1, Ordering::SeqCst);
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    });
    for _ in 0..3 {
        says.line("nobody hears this");
    }
    assert!(says.finish(Duration::from_secs(5)));
    assert_eq!(tried.load(Ordering::SeqCst), 3);
    says.line("nor this");
    assert!(says.finish(Duration::from_secs(5)));
    assert_eq!(tried.load(Ordering::SeqCst), 4);
}

#[test]
fn a_reader_that_stopped_reading_holds_nobody_up_and_the_lost_lines_are_counted() {
    let (reach, reached) = mpsc::channel();
    let (open, opened) = mpsc::channel::<()>();
    let (print, printed) = mpsc::channel();
    let says = Says::with(2, move |_, line| {
        let _ = reach.send(());
        let _ = opened.recv();
        print.send(line.to_string()).map_err(io::Error::other)
    });
    says.line("first");
    reached.recv_timeout(Duration::from_secs(5)).unwrap();
    let before = Instant::now();
    for line in ["second", "third", "fourth", "fifth", "sixth"] {
        says.line(line);
    }
    assert!(!says.finish(Duration::from_millis(50)));
    assert!(before.elapsed() < Duration::from_secs(2));
    drop(open);
    assert!(says.finish(Duration::from_secs(5)));
    assert_eq!(
        printed.try_iter().collect::<Vec<_>>(),
        ["first", &not_printed(3), "second", "third"]
    );
}

struct Gone;

impl Write for Gone {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    }
}

#[test]
fn a_line_for_a_pipe_that_is_closed_is_an_error_and_ends_nothing() {
    assert_eq!(
        put(Gone, "nobody hears this").map_err(|error| error.kind()),
        Err(io::ErrorKind::BrokenPipe)
    );
    let mut heard = Vec::new();
    assert!(put(&mut heard, "somebody hears this").is_ok());
    assert_eq!(heard, b"somebody hears this\n");
}

#[test]
fn the_last_words_wait_for_nobody_who_holds_what_they_are_printed_on() {
    let held = io::stderr().lock();
    let begun = Instant::now();
    let says = std::thread::spawn(|| at_last("the end", STEP));
    while !says.is_finished() {
        assert!(begun.elapsed() < Duration::from_secs(5), "it waits");
        std::thread::sleep(STEP);
    }
    drop(held);
}
