#![allow(unsafe_code)]

use std::fs;
use std::os::fd::BorrowedFd;

use rustix::io::{FdFlags, fcntl_getfd, fcntl_setfd};

use super::serve::bare;

pub fn mark_every_handle() -> Result<(), String> {
    let status = fs::read_to_string("/proc/self/status")
        .map_err(|error| format!("the starter cannot read its own status: {error}"))?;
    if !alone(&status) {
        return Err("the starter marks its handles only while it runs one thread".to_string());
    }
    let found =
        bare(None).map_err(|error| format!("the starter cannot look at its handles: {error}"))?;
    for fd in found.into_iter().filter(|fd| *fd > 2) {
        let file = unsafe { BorrowedFd::borrow_raw(fd) };
        let flags = fcntl_getfd(file)
            .map_err(|error| format!("the starter cannot read handle {fd}: {error}"))?;
        fcntl_setfd(file, flags | FdFlags::CLOEXEC)
            .map_err(|error| format!("the starter cannot mark handle {fd}: {error}"))?;
    }
    Ok(())
}

fn alone(status: &str) -> bool {
    status
        .lines()
        .find_map(|line| line.strip_prefix("Threads:"))
        .is_some_and(|threads| threads.trim() == "1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_are_marked_only_by_a_process_with_one_thread() {
        assert!(alone("Name:\tbach\nThreads:\t1\nSigQ:\t0/1\n"));
        assert!(!alone("Name:\tbach\nThreads:\t2\n"));
        assert!(!alone("Name:\tbach\n"));
    }

    #[test]
    fn a_test_process_with_threads_marks_nothing() {
        let error = std::thread::scope(|scope| {
            let other = scope.spawn(|| std::thread::sleep(std::time::Duration::from_millis(200)));
            let error = mark_every_handle().unwrap_err();
            other.join().unwrap();
            error
        });
        assert!(error.contains("one thread"), "{error}");
    }
}
