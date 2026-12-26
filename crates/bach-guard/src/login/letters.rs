#![allow(unsafe_code)]

use std::os::fd::AsFd;

use rustix::io;
use rustix::ioctl::{IntegerSetter, Opcode, ioctl};

const DISPLAY: Opcode = 0x4b3a;
const LETTERS: usize = 0;
const KEYBOARD: Opcode = 0x4b45;
const UNICODE: usize = 3;

pub fn shows_letters(console: impl AsFd) -> io::Result<()> {
    unsafe {
        ioctl(&console, IntegerSetter::<KEYBOARD>::new_usize(UNICODE))?;
        ioctl(&console, IntegerSetter::<DISPLAY>::new_usize(LETTERS))
    }
}

#[cfg(test)]
mod tests {
    use rustix::io::Errno;
    use rustix::pty::{OpenptFlags, openpt};

    use super::*;

    #[test]
    fn what_is_no_console_of_the_machine_says_so_and_stays_as_it_is() {
        let terminal = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        assert_eq!(shows_letters(&terminal), Err(Errno::NOTTY));
    }
}
