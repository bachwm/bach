#![allow(unsafe_code)]

use std::os::fd::AsFd;
use std::ptr;
use std::sync::atomic::{Ordering, compiler_fence};

use rustix::io::Errno;
use rustix::mm::mlock;

pub const LONGEST: usize = 511;
const ROOM: usize = 1_025;

pub struct Secret {
    bytes: Box<[u8; ROOM]>,
    length: usize,
}

impl Secret {
    pub fn empty() -> Secret {
        Secret::new().0
    }

    pub fn new() -> (Secret, Result<(), Errno>) {
        let mut bytes = Box::new([0; ROOM]);
        let stays = unsafe { mlock(bytes.as_mut_ptr().cast(), bytes.len()) };
        (Secret { bytes, length: 0 }, stays)
    }

    pub fn read_from(from: impl AsFd) -> Result<Secret, String> {
        let mut secret = Secret::empty();
        while let Some(room) = secret.bytes.get_mut(secret.length..=LONGEST)
            && !room.is_empty()
        {
            match rustix::io::read(from.as_fd(), room) {
                Ok(0) => return secret.checked(),
                Ok(read) => secret.length += read,
                Err(Errno::INTR) => {}
                Err(error) => return Err(format!("the password could not be read: {error}")),
            }
        }
        Err(format!("a password has at most {LONGEST} bytes"))
    }

    fn checked(self) -> Result<Secret, String> {
        match self.bytes() {
            [] => Err("no password came".to_string()),
            bytes if bytes.contains(&0) => Err("a password holds no zero byte".to_string()),
            _ => Ok(self),
        }
    }

    pub fn filled<E>(
        &mut self,
        fill: impl FnOnce(&mut [u8]) -> Result<usize, E>,
    ) -> Result<usize, E> {
        self.wipe();
        let came = fill(&mut self.bytes[..])?;
        self.length = came.min(ROOM);
        Ok(came)
    }

    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or_default()
    }

    pub fn letters(&self) -> usize {
        self.bytes().iter().filter(|byte| begins(**byte)).count()
    }

    #[must_use]
    pub fn takes(&mut self, letter: char) -> bool {
        let mut coded = [0; 4];
        let bytes = letter.encode_utf8(&mut coded).as_bytes();
        let end = self.length + bytes.len();
        let room = self.bytes.get_mut(self.length..end);
        let fits = end <= LONGEST && room.is_some();
        if fits && let Some(room) = room {
            room.copy_from_slice(bytes);
            self.length = end;
        }
        wiped(&mut coded);
        fits
    }

    pub fn loses_the_last_letter(&mut self) {
        let from = self.bytes().iter().rposition(|byte| begins(*byte));
        let from = from.unwrap_or_default();
        if let Some(gone) = self.bytes.get_mut(from..self.length) {
            wiped(gone);
        }
        self.length = from;
    }

    pub fn wipe(&mut self) {
        wiped(&mut self.bytes[..]);
        self.length = 0;
    }
}

fn begins(byte: u8) -> bool {
    byte & 0b1100_0000 != 0b1000_0000
}

pub fn wiped(bytes: &mut [u8]) {
    for byte in bytes {
        unsafe { ptr::write_volatile(byte, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.wipe();
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Write, pipe};

    use super::*;

    fn read(typed: &[u8]) -> Result<Secret, String> {
        let (reads, mut writes) = pipe().expect("a pipe");
        writes.write_all(typed).expect("room in the pipe");
        drop(writes);
        Secret::read_from(reads)
    }

    fn secret(password: &str) -> Secret {
        read(password.as_bytes()).expect("a password")
    }

    #[test]
    fn a_password_is_all_that_came_until_the_end() {
        assert_eq!(secret("two words\n").bytes(), b"two words\n");
        assert_eq!(secret(&"x".repeat(LONGEST)).bytes().len(), LONGEST);
    }

    #[test]
    fn nothing_too_much_and_a_zero_byte_are_no_password() {
        for typed in [
            &b""[..],
            &[b'x'; LONGEST + 1],
            &[b'x'; 4 * LONGEST],
            b"a\0b",
        ] {
            assert!(read(typed).is_err(), "{} bytes", typed.len());
        }
    }

    #[test]
    fn what_was_there_before_is_wiped() {
        let mut secret = secret("something long");
        let came = secret.filled(|room| {
            assert!(room.iter().all(|byte| *byte == 0));
            room[..2].copy_from_slice(b"ab");
            Ok::<_, ()>(2)
        });
        assert_eq!((came, secret.bytes()), (Ok(2), &b"ab"[..]));
        secret.wipe();
        assert!(secret.bytes().is_empty() && secret.bytes.iter().all(|byte| *byte == 0));
        assert_eq!(secret.filled(|_| Ok::<_, ()>(9_000)), Ok(9_000));
        assert_eq!(secret.bytes().len(), ROOM);
    }

    fn typed(word: &str) -> Secret {
        let mut secret = Secret::empty();
        for letter in word.chars() {
            assert!(secret.takes(letter));
        }
        secret
    }

    #[test]
    fn letters_of_every_length_come_and_go_one_by_one() {
        let word = "aж€𝄞z";
        let mut secret = typed(word);
        assert_eq!(secret.bytes(), word.as_bytes());
        let mut left = word;
        for letters in (0..5).rev() {
            secret.loses_the_last_letter();
            left = &left[..left.char_indices().next_back().unwrap().0];
            assert_eq!(
                (secret.letters(), secret.bytes()),
                (letters, left.as_bytes())
            );
            let after = &secret.bytes[left.len()..];
            assert!(after.iter().all(|byte| *byte == 0));
        }
        secret.loses_the_last_letter();
        assert!(secret.bytes().is_empty());
    }

    #[test]
    fn a_letter_that_does_not_fit_whole_is_not_taken_at_all() {
        for (letter, fit) in [('x', 511), ('ж', 255), ('€', 170), ('𝄞', 127)] {
            let mut secret = typed(&letter.to_string().repeat(fit));
            assert!(!secret.takes(letter), "{letter}");
            assert_eq!(secret.letters(), fit);
            assert!(secret.bytes().len() <= LONGEST);
        }
        let mut secret = typed(&"x".repeat(LONGEST - 1));
        assert!(!secret.takes('ж'));
        assert!(secret.takes('y'));
        assert!(!secret.takes('z'));
    }
}
