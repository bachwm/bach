/// Takes an `Option<&mut Vec<T>>` style buffer and gets its pointer.
macro_rules! map_ptr {
    ($buffer:expr) => {
        match $buffer {
            Some(b) => b.as_ptr() as _,
            None => 0 as _,
        }
    };
}

/// Takes an `Option<&mut Vec<T>>` style buffer and gets its allocated length.
macro_rules! map_len {
    ($buffer:expr) => {
        match $buffer {
            Some(b) => b.capacity() as _,
            None => 0,
        }
    };
}

/// Takes an `Option<&mut Vec<T>>` style buffer and reserves space.
macro_rules! map_reserve {
    ($buffer:expr, $size:expr) => {
        match $buffer {
            Some(ref mut b) => crate::utils::map_reserve_inner(b, $size),
            _ => (),
        }
    };
}

pub(crate) fn map_reserve_inner<T>(b: &mut Vec<T>, size: usize) {
    let old_len = b.len();
    if size > old_len {
        b.reserve_exact(size - old_len);
    }

    // `memset` to 0, at least so Valgrind doesn't complain
    unsafe {
        let ptr = b.as_mut_ptr().add(old_len) as *mut u8;
        ptr.write_bytes(0, (b.capacity() - old_len) * std::mem::size_of::<T>());
    }
}

/// Takes an `Option<&mut Vec<T>>` style buffer and shrinks it to the count the
/// kernel answered, refusing an answer bigger than the room it was asked to fill.
macro_rules! map_set {
    ($buffer:expr, $answered:expr, $asked:expr) => {
        match $buffer {
            Some(ref mut b) => {
                let answered = $answered as usize;
                if answered > $asked as usize || answered > b.capacity() {
                    return Err(crate::utils::changed_between_questions());
                }
                unsafe { b.set_len(answered) }
            }
            _ => (),
        }
    };
}

/// Like `map_set!`, for a question the kernel answers only when the room it was
/// given is exactly the size of the answer.
macro_rules! map_set_exact {
    ($buffer:expr, $answered:expr, $asked:expr) => {
        match $buffer {
            Some(ref mut b) => {
                let answered = $answered as usize;
                if answered != $asked as usize || answered > b.capacity() {
                    return Err(crate::utils::changed_between_questions());
                }
                unsafe { b.set_len(answered) }
            }
            _ => (),
        }
    };
}

pub(crate) fn changed_between_questions() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::Other,
        "the answer changed while it was read; ask again",
    )
}

/// The room two buffers filled through one shared count both have.
pub(crate) fn shared_room<A, B>(a: &Option<&mut Vec<A>>, b: &Option<&mut Vec<B>>) -> u32 {
    let room = match (a, b) {
        (Some(a), Some(b)) => a.capacity().min(b.capacity()),
        (Some(a), None) => a.capacity(),
        (None, Some(b)) => b.capacity(),
        (None, None) => 0,
    };
    u32::try_from(room).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    fn set(buffer: Option<&mut Vec<u32>>, answered: usize, asked: usize) -> std::io::Result<()> {
        let mut buffer = buffer;
        map_set!(buffer, answered, asked);
        Ok(())
    }

    fn set_exact(
        buffer: Option<&mut Vec<u8>>,
        answered: usize,
        asked: usize,
    ) -> std::io::Result<()> {
        let mut buffer = buffer;
        map_set_exact!(buffer, answered, asked);
        Ok(())
    }

    #[test]
    fn a_count_past_the_capacity_is_refused_and_leaves_the_buffer_alone() {
        let mut buffer = Vec::new();
        super::map_reserve_inner(&mut buffer, 4);
        let room = buffer.capacity();
        assert!(set(Some(&mut buffer), room + 1, usize::MAX).is_err());
        assert_eq!(buffer.len(), 0);
        assert!(set(Some(&mut buffer), room, room).is_ok());
        assert_eq!(buffer, vec![0; room]);
    }

    #[test]
    fn a_count_past_what_was_asked_is_refused_even_with_room_to_spare() {
        let mut buffer: Vec<u32> = Vec::with_capacity(64);
        super::map_reserve_inner(&mut buffer, 32);
        assert!(set(Some(&mut buffer), 48, 32).is_err());
        assert_eq!(buffer.len(), 0);
        assert!(set(Some(&mut buffer), 32, 32).is_ok());
        assert_eq!(buffer.len(), 32);
    }

    #[test]
    fn a_shorter_list_than_was_asked_is_taken() {
        let mut buffer = Vec::new();
        super::map_reserve_inner(&mut buffer, 8);
        assert!(set(Some(&mut buffer), 5, 8).is_ok());
        assert_eq!(buffer, vec![0; 5]);
    }

    #[test]
    fn a_blob_that_grew_or_shrank_is_refused() {
        let mut buffer = Vec::new();
        super::map_reserve_inner(&mut buffer, 256);
        assert!(set_exact(Some(&mut buffer), 128, 256).is_err());
        assert!(set_exact(Some(&mut buffer), 384, 256).is_err());
        assert_eq!(buffer.len(), 0);
        assert!(set_exact(Some(&mut buffer), 256, 256).is_ok());
        assert_eq!(buffer.len(), 256);
    }

    #[test]
    fn room_given_beyond_what_was_asked_is_zeroed_too() {
        let mut buffer: Vec<u32> = Vec::with_capacity(64);
        super::map_reserve_inner(&mut buffer, 4);
        assert!(set(Some(&mut buffer), 64, 64).is_ok());
        assert_eq!(buffer, vec![0; 64]);
    }

    #[test]
    fn no_buffer_takes_any_count() {
        assert!(set(None, usize::MAX, 0).is_ok());
        assert!(set_exact(None, usize::MAX, 0).is_ok());
    }

    #[test]
    fn two_buffers_filled_through_one_count_are_offered_only_the_smaller_room() {
        let mut ids: Vec<u32> = Vec::with_capacity(8);
        let mut values: Vec<u64> = Vec::with_capacity(4);
        assert_eq!(super::shared_room(&Some(&mut ids), &Some(&mut values)), 4);
        assert_eq!(super::shared_room(&Some(&mut values), &Some(&mut ids)), 4);
        assert_eq!(super::shared_room::<u32, u64>(&Some(&mut ids), &None), 8);
        assert_eq!(super::shared_room::<u32, u64>(&None, &None), 0);
    }
}
