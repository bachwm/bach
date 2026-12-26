use std::fs;

const FAR: usize = 64;

pub(crate) fn started_by(process: u32) -> Vec<u32> {
    climb(process, |process| {
        fs::read(format!("/proc/{process}/stat")).ok()
    })
}

fn climb(process: u32, stat: impl Fn(u32) -> Option<Vec<u8>>) -> Vec<u32> {
    let mut line = Vec::new();
    let mut at = process;
    while line.len() < FAR {
        let Some(parent) = stat(at).and_then(|stat| parent_in(&stat)) else {
            break;
        };
        if parent <= 1 || parent == process || line.contains(&parent) {
            break;
        }
        line.push(parent);
        at = parent;
    }
    line
}

fn parent_in(stat: &[u8]) -> Option<u32> {
    let name_ends = stat.iter().rposition(|byte| *byte == b')')?;
    let after = std::str::from_utf8(stat.get(name_ends + 1..)?).ok()?;
    after.split_ascii_whitespace().nth(1)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_was_started_by_its_parents_up_to_the_first_one() {
        let line = climb(40, |process| match process {
            40 => Some(b"40 (gimp) S 30 40 40 0".to_vec()),
            30 => Some(b"30 (a (b) c) S 20 30 30 0".to_vec()),
            20 => Some(b"20 (\xff kitty) S 1 20 20 0".to_vec()),
            _ => None,
        });
        assert_eq!(line, [30, 20]);
    }

    #[test]
    fn a_circle_and_a_process_that_is_gone_end_the_climb() {
        let line = climb(2, |process| {
            let next = if process == 2 { 3 } else { 2 };
            Some(format!("{process} (x) S {next} 0").into_bytes())
        });
        assert_eq!(line, [3]);
        assert!(climb(7, |_| None).is_empty());
        assert!(climb(7, |_| Some(b"7 (x".to_vec())).is_empty());
    }

    #[test]
    fn the_kernel_tells_the_parent_of_this_process() {
        let line = started_by(std::process::id());
        assert_eq!(
            line.first().copied(),
            Some(std::os::unix::process::parent_id()).filter(|parent| *parent > 1)
        );
    }
}
