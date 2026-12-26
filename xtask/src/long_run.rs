use std::time::Duration;

pub const EVERY: u64 = 60;
pub const LATE: u64 = EVERY / 2;
pub const GAP_ALLOWED: u64 = 2 * EVERY + LATE;
pub const SHORTEST_MINUTES: u64 = 15;
pub const LONGEST_MINUTES: u64 = 24 * 60;
pub const GROWTH_ALLOWED_KB: u64 = 1024;
pub const FRAMES_A_SECOND_AT_LEAST: u64 = 30;
pub const STARTS_AND_STOPS_WITHIN: Duration = Duration::from_secs(600);
const FRAMES: &str = "frames per screen now: ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    pub at: u64,
    pub memory_kb: u64,
    pub files: u64,
    pub threads: u64,
}

pub fn asked(words: &[String]) -> Result<u64, String> {
    let usage = || {
        format!(
            "say how many minutes the long run takes, from {SHORTEST_MINUTES} to {LONGEST_MINUTES}: cargo xtask long-run 480"
        )
    };
    match words {
        [minutes] => match minutes.parse::<u64>() {
            Ok(minutes) if (SHORTEST_MINUTES..=LONGEST_MINUTES).contains(&minutes) => Ok(minutes),
            _ => Err(usage()),
        },
        _ => Err(usage()),
    }
}

pub fn sample(at: u64, status: &str, files: u64) -> Result<Sample, String> {
    let number = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|digits| digits.parse::<u64>().ok())
            .ok_or_else(|| format!("the status of bach does not tell its {name}"))
    };
    Ok(Sample {
        at,
        memory_kb: number("VmRSS:")?,
        files,
        threads: number("Threads:")?,
    })
}

pub fn clock(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub fn line(sample: &Sample) -> String {
    format!(
        "vm-guest: long run {}: memory {} kB, open files {}, threads {}",
        clock(sample.at),
        sample.memory_kb,
        sample.files,
        sample.threads
    )
}

pub fn looks(seconds: u64) -> impl Iterator<Item = u64> {
    (1..)
        .map(|look| look * EVERY)
        .take_while(move |at| at + LATE <= seconds)
}

pub fn in_time(due: u64, taken: u64) -> bool {
    taken < due.saturating_add(LATE)
}

pub fn window(seconds: u64) -> u64 {
    (seconds / 10).max(2 * EVERY)
}

struct Lowest {
    memory_kb: u64,
    files: u64,
    threads: u64,
}

fn lowest(samples: &[Sample], from: u64, to: u64) -> Option<Lowest> {
    let inside = || {
        samples
            .iter()
            .filter(move |sample| sample.at >= from && sample.at < to)
    };
    Some(Lowest {
        memory_kb: inside().map(|sample| sample.memory_kb).min()?,
        files: inside().map(|sample| sample.files).min()?,
        threads: inside().map(|sample| sample.threads).min()?,
    })
}

pub fn verdict(samples: &[Sample], seconds: u64) -> Result<String, String> {
    let window = window(seconds);
    let last = samples.last().map_or(0, |sample| sample.at);
    if last + 2 * EVERY < seconds {
        return Err(format!(
            "the last look at bach was at {}, long before the end at {}",
            clock(last),
            clock(seconds)
        ));
    }
    let mut before = 0;
    for sample in samples {
        if sample.at < before {
            return Err(format!(
                "the looks at bach are out of order: {} came after {}",
                clock(sample.at),
                clock(before)
            ));
        }
        if sample.at - before > GAP_ALLOWED {
            return Err(format!(
                "there was no look at bach between {} and {}",
                clock(before),
                clock(sample.at)
            ));
        }
        before = sample.at;
    }
    let early = lowest(samples, window, 2 * window).ok_or_else(|| {
        format!(
            "there is no look at bach between {} and {}",
            clock(window),
            clock(2 * window)
        )
    })?;
    let late = lowest(samples, seconds.saturating_sub(window), u64::MAX)
        .ok_or_else(|| format!("there is no look at bach in the last {} seconds", window))?;
    let mut problems = Vec::new();
    if late.memory_kb > early.memory_kb.saturating_add(GROWTH_ALLOWED_KB) {
        problems.push(format!(
            "memory grew from {} kB to {} kB, more than the {GROWTH_ALLOWED_KB} kB allowed",
            early.memory_kb, late.memory_kb
        ));
    }
    if late.files > early.files {
        problems.push(format!(
            "open files grew from {} to {}",
            early.files, late.files
        ));
    }
    if late.threads > early.threads {
        problems.push(format!(
            "threads grew from {} to {}",
            early.threads, late.threads
        ));
    }
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let highest = samples
        .iter()
        .map(|sample| sample.memory_kb)
        .max()
        .unwrap_or(late.memory_kb);
    Ok(format!(
        "memory {} kB early, {} kB at the end, {} kB at most; open files {} early, {} at the end; threads {} early, {} at the end; {} looks",
        early.memory_kb,
        late.memory_kb,
        highest,
        early.files,
        late.files,
        early.threads,
        late.threads,
        samples.len()
    ))
}

pub fn drew(printed: &str, seconds: u64, screens: usize) -> Result<(), String> {
    let told = printed
        .lines()
        .rev()
        .find_map(|line| line.split_once(FRAMES))
        .map(|(_, rest)| rest.split(';').next().unwrap_or_default())
        .ok_or("bach did not tell its frames per screen")?;
    let frames: Vec<&str> = told.split(", ").filter(|one| !one.is_empty()).collect();
    if frames.len() != screens {
        return Err(format!(
            "{screens} screens were lit and bach drew on {} at the end",
            frames.len()
        ));
    }
    let least = seconds.saturating_mul(FRAMES_A_SECOND_AT_LEAST);
    for one in frames {
        match one.parse::<u64>() {
            Ok(count) if count >= least => {}
            _ => {
                return Err(format!(
                    "a screen showed {one} frames in {seconds} seconds, fewer than the {least} of a screen that is drawn all the time"
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str =
        "Name:\tbach\nVmPeak:\t  300000 kB\nVmRSS:\t   41234 kB\nRssAnon:\t 9000 kB\nThreads:\t3\n";

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    fn flat(seconds: u64) -> Vec<Sample> {
        (1..=seconds / EVERY)
            .map(|minute| Sample {
                at: minute * EVERY,
                memory_kb: 40_000,
                files: 20,
                threads: 3,
            })
            .collect()
    }

    #[test]
    fn the_length_is_given_in_minutes_and_bounded() {
        assert_eq!(asked(&words(&["480"])), Ok(480));
        assert_eq!(asked(&words(&["15"])), Ok(15));
        assert_eq!(asked(&words(&["1440"])), Ok(1440));
        for bad in [
            &["14"][..],
            &["1441"],
            &["0"],
            &["-5"],
            &["8h"],
            &[""],
            &[],
            &["480", "480"],
        ] {
            let refused = asked(&words(bad)).unwrap_err();
            assert!(refused.contains("from 15 to 1440"), "{bad:?}: {refused}");
        }
    }

    #[test]
    fn a_look_reads_memory_and_threads_from_the_kernel_s_words() {
        assert_eq!(
            sample(120, STATUS, 17),
            Ok(Sample {
                at: 120,
                memory_kb: 41_234,
                files: 17,
                threads: 3
            })
        );
        assert!(sample(120, "Name:\tbach\nThreads:\t3\n", 17).is_err());
        assert!(sample(120, "VmRSS:\t   41234 kB\n", 17).is_err());
        assert!(sample(120, "VmRSS:\t   many kB\nThreads:\t3\n", 17).is_err());
        assert_eq!(
            line(&sample(86_340, STATUS, 17).unwrap()),
            "vm-guest: long run 23:59:00: memory 41234 kB, open files 17, threads 3"
        );
        assert_eq!(clock(3_725), "01:02:05");
    }

    #[test]
    fn the_looks_come_every_minute_and_end_before_bach_stops() {
        assert_eq!(looks(900).count(), 14);
        assert_eq!(looks(900).next(), Some(60));
        assert_eq!(looks(900).last(), Some(840));
        assert_eq!(looks(930).last(), Some(900));
        assert_eq!(looks(929).last(), Some(840));
        assert_eq!(looks(86_400).count(), 1_439);
        assert_eq!(looks(89).count(), 0);
        for seconds in [900, 930, 3_600, 86_400] {
            let seen: Vec<Sample> = looks(seconds)
                .map(|at| Sample {
                    at,
                    memory_kb: 40_000,
                    files: 20,
                    threads: 3,
                })
                .collect();
            assert!(verdict(&seen, seconds).is_ok(), "{seconds}");
        }
    }

    #[test]
    fn a_look_that_comes_late_does_not_count_as_the_earlier_one() {
        assert!(in_time(120, 120));
        assert!(in_time(120, 149));
        assert!(!in_time(120, 150));
        assert!(!in_time(120, 300));
        assert!(in_time(u64::MAX, u64::MAX - 1));
        let leaking = |at: u64| Sample {
            at,
            memory_kb: if at < 240 { 40_000 } else { 90_000 },
            files: 20,
            threads: 3,
        };
        let stalled = |due: u64| if (120..300).contains(&due) { 300 } else { due };
        let backfilled: Vec<Sample> = looks(900)
            .map(|due| Sample {
                at: due,
                ..leaking(stalled(due))
            })
            .collect();
        assert!(verdict(&backfilled, 900).is_ok());
        let honest: Vec<Sample> = looks(900)
            .filter(|due| in_time(*due, stalled(*due)))
            .map(|due| leaking(stalled(due)))
            .collect();
        assert_eq!(honest.len(), 11);
        assert_eq!(
            verdict(&honest, 900),
            Err("there was no look at bach between 00:01:00 and 00:05:00".to_string())
        );
    }

    #[test]
    fn one_missed_look_is_borne_and_two_in_a_row_are_not() {
        let without = |missed: &[u64]| {
            let mut samples = flat(3_600);
            samples.retain(|sample| !missed.contains(&sample.at));
            verdict(&samples, 3_600)
        };
        assert!(without(&[1_800]).is_ok());
        assert!(without(&[600, 1_800, 3_000]).is_ok());
        assert_eq!(
            without(&[1_800, 1_860]),
            Err("there was no look at bach between 00:29:00 and 00:32:00".to_string())
        );
        assert_eq!(
            without(&[60, 120]),
            Err("there was no look at bach between 00:00:00 and 00:03:00".to_string())
        );
        let mut late = flat(3_600);
        for sample in late.iter_mut().filter(|sample| sample.at == 1_800) {
            sample.at = 1_829;
        }
        assert!(verdict(&late, 3_600).is_ok());
        for sample in late.iter_mut().filter(|sample| sample.at == 1_920) {
            sample.at = 1_980;
        }
        late.retain(|sample| sample.at != 1_860);
        assert!(verdict(&late, 3_600).is_err());
        let mut exact = flat(3_600);
        exact.retain(|sample| sample.at != 1_860);
        for sample in exact.iter_mut().filter(|sample| sample.at == 1_800) {
            sample.at = 1_770;
        }
        assert!(verdict(&exact, 3_600).is_ok());
        for sample in exact.iter_mut().filter(|sample| sample.at == 1_770) {
            sample.at = 1_769;
        }
        assert!(verdict(&exact, 3_600).is_err());
        let mut disordered = flat(3_600);
        disordered.swap(10, 11);
        let failed = verdict(&disordered, 3_600).unwrap_err();
        assert!(failed.contains("out of order"), "{failed}");
    }

    #[test]
    fn a_run_whose_numbers_stay_flat_passes() {
        for seconds in [900, 3_600, 28_800, 86_400] {
            let told = verdict(&flat(seconds), seconds).unwrap();
            assert!(
                told.starts_with("memory 40000 kB early, 40000 kB at the end, 40000 kB at most; open files 20 early, 20 at the end; threads 3 early, 3 at the end; "),
                "{told}"
            );
        }
        assert_eq!(window(900), 120);
        assert_eq!(window(86_400), 8_640);
    }

    #[test]
    fn what_bach_takes_while_it_starts_does_not_count() {
        let mut samples = flat(3_600);
        for sample in samples.iter_mut().filter(|sample| sample.at < 360) {
            sample.memory_kb = 10_000;
            sample.files = 5;
            sample.threads = 1;
        }
        assert!(verdict(&samples, 3_600).is_ok());
    }

    #[test]
    fn memory_that_keeps_growing_fails_the_run() {
        let grow = |by: u64| {
            let mut samples = flat(28_800);
            for sample in &mut samples {
                sample.memory_kb += sample.at * by / 28_800;
            }
            verdict(&samples, 28_800)
        };
        assert!(grow(1_200).is_ok());
        let failed = grow(1_400).unwrap_err();
        assert!(failed.contains("memory grew from 40"), "{failed}");
        assert!(failed.contains("more than the 1024 kB allowed"), "{failed}");
    }

    #[test]
    fn the_allowance_for_memory_is_exact() {
        let end_at = |memory_kb: u64| {
            let mut samples = flat(3_600);
            for sample in samples.iter_mut().filter(|sample| sample.at >= 3_240) {
                sample.memory_kb = memory_kb;
            }
            verdict(&samples, 3_600)
        };
        assert!(end_at(40_000 + GROWTH_ALLOWED_KB).is_ok());
        assert!(end_at(40_000 + GROWTH_ALLOWED_KB + 1).is_err());
    }

    #[test]
    fn a_stretch_begins_with_the_look_at_its_first_second() {
        let with = |at: u64, memory_kb: u64| {
            let mut samples = flat(3_600);
            for sample in samples.iter_mut().filter(|sample| sample.at == at) {
                sample.memory_kb = memory_kb;
            }
            samples
        };
        let failed = verdict(&with(360, 38_000), 3_600).unwrap_err();
        assert!(
            failed.contains("memory grew from 38000 kB to 40000 kB"),
            "{failed}"
        );
        assert!(verdict(&with(300, 38_000), 3_600).is_ok());
        assert!(verdict(&with(720, 38_000), 3_600).is_ok());
        let mut low_at_the_end = flat(3_600);
        for sample in &mut low_at_the_end {
            sample.memory_kb = if sample.at == 3_240 { 40_000 } else { 42_000 };
        }
        for sample in low_at_the_end.iter_mut().filter(|sample| sample.at < 720) {
            sample.memory_kb = 40_000;
        }
        assert!(verdict(&low_at_the_end, 3_600).is_ok());
    }

    #[test]
    fn one_more_open_file_or_thread_at_the_end_fails_the_run() {
        let mut files = flat(3_600);
        for sample in files.iter_mut().filter(|sample| sample.at >= 1_800) {
            sample.files = 21;
        }
        assert_eq!(
            verdict(&files, 3_600),
            Err("open files grew from 20 to 21".to_string())
        );
        let mut threads = flat(3_600);
        for sample in threads.iter_mut().filter(|sample| sample.at >= 1_800) {
            sample.threads = 4;
        }
        assert_eq!(
            verdict(&threads, 3_600),
            Err("threads grew from 3 to 4".to_string())
        );
        let mut all = flat(3_600);
        for sample in all.iter_mut().filter(|sample| sample.at >= 1_800) {
            sample.memory_kb = 90_000;
            sample.files = 21;
            sample.threads = 4;
        }
        let failed = verdict(&all, 3_600).unwrap_err();
        assert_eq!(failed.matches("grew").count(), 3, "{failed}");
    }

    #[test]
    fn a_peak_that_goes_away_again_is_no_growth() {
        let mut samples = flat(3_600);
        for sample in samples
            .iter_mut()
            .filter(|sample| sample.at == 1_800 || sample.at == 3_480)
        {
            sample.memory_kb = 90_000;
            sample.files = 30;
            sample.threads = 9;
        }
        let told = verdict(&samples, 3_600).unwrap();
        assert!(told.contains("90000 kB at most"), "{told}");
        let mut shrunk = flat(3_600);
        for sample in shrunk.iter_mut().filter(|sample| sample.at >= 1_800) {
            sample.memory_kb = 30_000;
            sample.files = 18;
            sample.threads = 2;
        }
        assert!(verdict(&shrunk, 3_600).is_ok());
    }

    #[test]
    fn looks_that_stop_early_or_are_missing_fail_the_run() {
        let mut early: Vec<Sample> = flat(3_600);
        early.retain(|sample| sample.at <= 3_420);
        let failed = verdict(&early, 3_600).unwrap_err();
        assert!(
            failed.contains("the last look at bach was at 00:57:00"),
            "{failed}"
        );
        early.push(Sample {
            at: 3_480,
            memory_kb: 40_000,
            files: 20,
            threads: 3,
        });
        assert!(verdict(&early, 3_600).is_ok());
        assert!(verdict(&[], 3_600).is_err());
        let mut gap = flat(3_600);
        gap.retain(|sample| sample.at < 360 || sample.at >= 720);
        let failed = verdict(&gap, 3_600).unwrap_err();
        assert!(
            failed.contains("no look at bach between 00:05:00 and 00:12:00"),
            "{failed}"
        );
        let only_the_end = [Sample {
            at: 3_600,
            memory_kb: 1,
            files: 1,
            threads: 1,
        }];
        assert!(verdict(&only_the_end, 3_600).is_err());
    }

    #[test]
    fn every_lit_screen_must_have_been_drawn_all_the_time() {
        let ending = |frames: &str| {
            format!(
                "bach: listening\nbach: stopped cleanly by the time limit; screens lit since the start: 2; frames per screen now: {frames}; stalled screens: 0; display errors: 0; places given: 1 2\n"
            )
        };
        assert_eq!(drew(&ending("216000, 215990"), 3_600, 2), Ok(()));
        assert_eq!(drew(&ending("108000, 108000"), 3_600, 2), Ok(()));
        let slow = drew(&ending("216000, 107999"), 3_600, 2).unwrap_err();
        assert!(
            slow.contains("107999 frames in 3600 seconds, fewer than the 108000"),
            "{slow}"
        );
        let fewer = drew(&ending("216000"), 3_600, 2).unwrap_err();
        assert!(fewer.contains("2 screens were lit"), "{fewer}");
        assert!(drew(&ending("216000, 216000, 216000"), 3_600, 2).is_err());
        assert!(drew(&ending(""), 3_600, 2).is_err());
        assert!(drew(&ending("many, 216000"), 3_600, 2).is_err());
        assert!(drew("bach: listening\n", 3_600, 2).is_err());
        let twice = format!("{}{}", ending("216000, 216000"), ending("5, 5"));
        assert!(drew(&twice, 3_600, 2).is_err());
    }
}
