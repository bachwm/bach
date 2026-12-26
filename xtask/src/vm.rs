use std::fs::{self, File, TryLockError};
use std::io::ErrorKind;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant, SystemTime};

use crate::guest::{MARKER, Part};

pub const KERNEL_TAG: &str = "v7.3";
pub const KERNEL_COMMIT: &str = "c03c1a14507dfaf8b856c2608f9ac216021fc222";
pub const KERNEL_REPO: &str = "https://github.com/torvalds/linux";
const KEEP_IMAGES: usize = 4;
const FRAGMENT: &str = "bach.config";
const CHECKED: &[u8] = b"built from this file alone, and checked\n";
const CLAIM: &str = ".bach-vm-cache";
const VM_TIME_LIMIT: Duration = Duration::from_secs(480);
const STOP_LIMIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(100);
const REPORT_NAMES: u32 = 16;
pub const VMS_AT_ONCE: usize = 5;
const SLOT_WAIT: Duration = Duration::from_secs(1800);
const OWN_KERNEL: &str = "long-run-kernel/bzImage";

pub fn cache_dir() -> Result<PathBuf, String> {
    let named = |name| std::env::var_os(name).map(PathBuf::from);
    cached_in(named("BACH_VM_CACHE"), named("HOME"))
}

fn cached_in(told: Option<PathBuf>, home: Option<PathBuf>) -> Result<PathBuf, String> {
    let folder = told
        .or_else(|| home.map(|home| home.join(".cache/bach-vm")))
        .ok_or("neither BACH_VM_CACHE nor HOME is set")?;
    std::path::absolute(folder).map_err(|e| format!("the cache of the VM has no path: {e}"))
}

pub fn fingerprint(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn image_name(pin: &str, config: &[u8]) -> String {
    format!("linux-{pin}-{}", fingerprint(&[CHECKED, config].concat()))
}

pub struct Kernel {
    pub image: PathBuf,
    _in_use: File,
}

pub fn kernel(root: &Path, cache: &Path) -> Result<Kernel, String> {
    let fragment = root.join("vm/kernel.config");
    let config =
        fs::read(&fragment).map_err(|e| format!("cannot read {}: {e}", fragment.display()))?;
    let pin = format!(
        "{KERNEL_TAG}-{}",
        KERNEL_COMMIT.get(..12).unwrap_or(KERNEL_COMMIT)
    );
    let built = cache.join(image_name(&pin, &config));
    let image = built.join("bzImage");
    let source = format!("src-{pin}");
    claim(cache)?;
    let lock_path = cache.join("cache.lock");
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| format!("cannot open {}: {e}", lock_path.display()))?;
    let locked = |result: std::io::Result<()>| {
        result.map_err(|e| format!("cannot lock {}: {e}", lock_path.display()))
    };
    locked(lock.lock_shared())?;
    if !image.is_file() {
        locked(lock.unlock())?;
        locked(lock.lock())?;
        if !image.is_file() {
            remove(stale_sources(&entries(cache)?, &source))?;
            let tree = fetch(cache, &source)?;
            build(&config, &tree)?;
            publish(&tree.join("arch/x86/boot/bzImage"), &image)?;
        }
        remove(stale_images(&entries(cache)?, &name(&built), KEEP_IMAGES))?;
        locked(lock.unlock())?;
        locked(lock.lock_shared())?;
    }
    if image.is_file() {
        Ok(Kernel {
            image,
            _in_use: lock,
        })
    } else {
        Err(format!("{} vanished from the cache", image.display()))
    }
}

pub fn claim(cache: &Path) -> Result<(), String> {
    let marker = cache.join(CLAIM);
    if !marker.is_file() {
        fs::create_dir_all(cache).map_err(|e| format!("cannot create {}: {e}", cache.display()))?;
        let mut listing =
            fs::read_dir(cache).map_err(|e| format!("cannot list {}: {e}", cache.display()))?;
        if listing.next().is_none() {
            fs::write(&marker, "")
                .map_err(|e| format!("cannot write {}: {e}", marker.display()))?;
        }
    }
    if marker.is_file() {
        Ok(())
    } else {
        Err(format!(
            "{} holds files that cargo xtask vm-test did not put there; point BACH_VM_CACHE at a new or empty folder",
            cache.display()
        ))
    }
}

fn fetch(cache: &Path, name: &str) -> Result<PathBuf, String> {
    let source = cache.join(name);
    if source.is_dir() {
        return Ok(source);
    }
    let staging = cache.join(format!("{name}.partial"));
    if staging.exists() {
        println!("vm: removing the unfinished {}", staging.display());
        fs::remove_dir_all(&staging)
            .map_err(|e| format!("cannot remove {}: {e}", staging.display()))?;
    }
    println!("vm: fetching Linux {KERNEL_TAG}");
    run(Command::new("git")
        .args([
            "clone",
            "--quiet",
            "--depth",
            "1",
            "--branch",
            KERNEL_TAG,
            KERNEL_REPO,
        ])
        .arg(&staging))?;
    let head = output(
        Command::new("git")
            .arg("-C")
            .arg(&staging)
            .args(["rev-parse", "HEAD"]),
    )?;
    if head.trim() != KERNEL_COMMIT {
        return Err(format!(
            "{KERNEL_REPO} gave {} for {KERNEL_TAG}, not the pinned {KERNEL_COMMIT}",
            head.trim()
        ));
    }
    fs::rename(&staging, &source)
        .map_err(|e| format!("cannot keep the fetched kernel source: {e}"))?;
    Ok(source)
}

fn build(wanted: &[u8], source: &Path) -> Result<(), String> {
    println!("vm: building Linux {KERNEL_TAG} with VKMS");
    let config = source.join(".config");
    match fs::remove_file(&config) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            return Err(format!("cannot remove {}: {e}", config.display()));
        }
        _ => {}
    }
    let fragment = source.join(FRAGMENT);
    fs::write(&fragment, wanted)
        .map_err(|e| format!("cannot write {}: {e}", fragment.display()))?;
    run(Command::new("vng")
        .current_dir(source)
        .arg("--build")
        .args(["--config", FRAGMENT]))?;
    let made = fs::read_to_string(&config)
        .map_err(|e| format!("cannot read {}: {e}", config.display()))?;
    match left_out(&String::from_utf8_lossy(wanted), &made).as_slice() {
        [] => Ok(()),
        lines => Err(format!("the kernel was built without {}", lines.join(", "))),
    }
}

fn left_out<'a>(wanted: &'a str, made: &str) -> Vec<&'a str> {
    let made: Vec<&str> = made.lines().collect();
    wanted
        .lines()
        .filter(|line| match line.strip_suffix("=n") {
            Some(option) => made.iter().any(|made| {
                made.strip_prefix(option)
                    .is_some_and(|rest| rest.starts_with('='))
            }),
            None => line.starts_with("CONFIG_") && !made.contains(line),
        })
        .collect()
}

pub fn publish(from: &Path, to: &Path) -> Result<(), String> {
    let dir = to
        .parent()
        .ok_or_else(|| format!("{} has no folder", to.display()))?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let partial = to.with_extension("partial");
    fs::copy(from, &partial)
        .and_then(|_| File::open(&partial)?.sync_all())
        .and_then(|()| fs::rename(&partial, to))
        .map_err(|e| format!("cannot keep the built {}: {e}", to.display()))
}

pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub made: SystemTime,
}

fn entries(cache: &Path) -> Result<Vec<Entry>, String> {
    let listing =
        fs::read_dir(cache).map_err(|e| format!("cannot list {}: {e}", cache.display()))?;
    Ok(listing
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            let made = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            Some(Entry {
                path: entry.path(),
                name,
                made,
            })
        })
        .collect())
}

fn hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn pinned(text: &str) -> bool {
    text.rsplit_once('-')
        .is_some_and(|(tag, commit)| tag.len() > 1 && tag.starts_with('v') && hex(commit, 12))
}

pub fn is_source(name: &str) -> bool {
    name.strip_suffix(".partial")
        .unwrap_or(name)
        .strip_prefix("src-")
        .is_some_and(pinned)
}

pub fn is_image(name: &str) -> bool {
    name.strip_prefix("linux-")
        .and_then(|rest| rest.rsplit_once('-'))
        .is_some_and(|(pin, config)| pinned(pin) && hex(config, 16))
}

pub fn stale_sources(entries: &[Entry], current: &str) -> Vec<PathBuf> {
    entries
        .iter()
        .filter(|entry| is_source(&entry.name) && entry.name != current)
        .map(|entry| entry.path.clone())
        .collect()
}

pub fn stale_images(entries: &[Entry], current: &str, keep: usize) -> Vec<PathBuf> {
    let mut others: Vec<&Entry> = entries
        .iter()
        .filter(|entry| is_image(&entry.name) && entry.name != current)
        .collect();
    others.sort_by_key(|entry| std::cmp::Reverse(entry.made));
    others
        .into_iter()
        .skip(keep.saturating_sub(1))
        .map(|entry| entry.path.clone())
        .collect()
}

fn remove(paths: Vec<PathBuf>) -> Result<(), String> {
    for path in paths {
        println!("vm: removing {} from the cache", path.display());
        fs::remove_dir_all(&path).map_err(|e| format!("cannot remove {}: {e}", path.display()))?;
    }
    Ok(())
}

pub fn guest_words(guest: &str, part: Part, first_problem: bool, thousand: bool) -> String {
    let mut words = format!("{guest} {}", part.word());
    if first_problem {
        words.push(' ');
        words.push_str(crate::guest::FIRST_PROBLEM);
    }
    if thousand && part == Part::Restarts {
        words.push(' ');
        words.push_str(crate::guest::THOUSAND_RESTARTS);
    }
    words
}

fn name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string()
}

pub const FIRST_PROBLEM: &str = "BACH_VM_FIRST_PROBLEM";
pub const THOUSAND_RESTARTS: &str = "BACH_VM_THOUSAND_RESTARTS";
pub const FIRST_PART: &str = "BACH_VM_FIRST_PART";

pub fn in_order(first: Option<Part>) -> Vec<Part> {
    let others = Part::ALL.into_iter().filter(|part| Some(*part) != first);
    first.into_iter().chain(others).collect()
}

pub fn test(root: &Path) -> Result<(), String> {
    let first_problem = std::env::var_os(FIRST_PROBLEM).is_some();
    let thousand = std::env::var_os(THOUSAND_RESTARTS).is_some();
    ready(root, false, |vm, guest| {
        let of = |part: Part| guest_words(guest, part, first_problem, thousand);
        if first_problem {
            println!(
                "vm: the test stops at the first run that finds a problem, one VM after another"
            );
            let first = std::env::var(FIRST_PART).ok();
            for part in in_order(first.as_deref().and_then(Part::named)) {
                println!("vm: the VM for {}", part.what());
                vm.run(&of(part), VM_TIME_LIMIT)?;
            }
            return Ok(());
        }
        println!(
            "vm: {} VMs side by side, at most {VMS_AT_ONCE} at once on this machine",
            Part::ALL.len()
        );
        let ended: Vec<(Part, String, Result<(), String>)> = std::thread::scope(|scope| {
            let running: Vec<_> = Part::ALL
                .into_iter()
                .map(|part| {
                    let guest = of(part);
                    scope.spawn(move || vm.boot(&guest, VM_TIME_LIMIT))
                })
                .collect();
            Part::ALL
                .into_iter()
                .zip(running)
                .map(|(part, vm)| match vm.join() {
                    Ok((told, result)) => (part, told, result),
                    Err(_) => (
                        part,
                        String::new(),
                        Err("the VM could not be watched".to_string()),
                    ),
                })
                .collect()
        });
        let mut problems = Vec::new();
        for (part, told, result) in ended {
            println!("vm: the VM for {}", part.what());
            for line in told.lines() {
                println!("{}", line.trim_end());
            }
            if let Err(problem) = result {
                problems.push((part, problem));
            }
        }
        joined(&problems)
    })
}

pub fn joined(problems: &[(Part, String)]) -> Result<(), String> {
    if problems.is_empty() {
        return Ok(());
    }
    let parts: Vec<String> = problems
        .iter()
        .map(|(part, problem)| {
            format!(
                "{}: {}",
                part.word(),
                problem.strip_prefix(FAILED).unwrap_or(problem)
            )
        })
        .collect();
    Err(format!("{FAILED}{}", parts.join("; ")))
}

const FAILED: &str = "the VM test failed: ";

pub fn long_run(root: &Path, words: &[String]) -> Result<(), String> {
    let minutes = crate::long_run::asked(words)?;
    let seconds = minutes * 60;
    ready(root, true, |vm, guest| {
        println!(
            "vm: the long run: bach draws on two screens for {minutes} minutes, with a look at it every minute"
        );
        vm.run(
            &format!("{guest} {} {seconds}", crate::guest::LONG),
            Duration::from_secs(seconds) + crate::long_run::STARTS_AND_STOPS_WITHIN,
        )
    })
}

pub fn alone(image: &Path) -> Result<File, String> {
    let folder = image
        .parent()
        .ok_or_else(|| format!("{} has no folder", image.display()))?;
    fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let path = folder.join("in-use");
    let held = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    match held.try_lock() {
        Ok(()) => Ok(held),
        Err(TryLockError::WouldBlock) => Err(format!(
            "another long run uses the build folder {}; wait for it, or give this one a build folder of its own with CARGO_TARGET_DIR",
            folder.display()
        )),
        Err(TryLockError::Error(e)) => Err(format!("cannot lock {}: {e}", path.display())),
    }
}

fn ready(
    root: &Path,
    apart: bool,
    work: impl FnOnce(&Vm, &str) -> Result<(), String>,
) -> Result<(), String> {
    let cache = cache_dir()?;
    run(Command::new(env!("CARGO")).current_dir(root).args([
        "build",
        "--quiet",
        "-p",
        "bach-core",
        "-p",
        "bachctl",
        "-p",
        "bach-guard",
        "-p",
        "bach-lock",
        "-p",
        "bach-logout",
        "-p",
        "bach-screenshot",
        "-p",
        "bach-settings",
        "-p",
        "bach-wm",
        "--bins",
        "--example",
        "card-picture",
    ]))?;
    let kernel = kernel(root, &cache)?;
    let xtask = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let folder = xtask
        .parent()
        .ok_or("cannot find bach next to this program")?;
    let bach = folder.join("bach");
    if !apart {
        let greetd = crate::greetd::built(&cache)?;
        publish(&greetd, &folder.join(crate::greetd::PROGRAM))?;
    }
    let (image, _in_use, _alone) = if apart {
        let own = folder.join(OWN_KERNEL);
        let alone = alone(&own)?;
        publish(&kernel.image, &own)?;
        drop(kernel);
        (own, None, Some(alone))
    } else {
        (kernel.image.clone(), Some(kernel), None)
    };
    let kvm = File::options()
        .read(true)
        .write(true)
        .open("/dev/kvm")
        .is_ok();
    if !kvm {
        println!("vm: /dev/kvm is not usable, so the VMs run without KVM and much slower");
    }
    let guest = format!("{} vm-guest {}", quoted(&xtask)?, quoted(&bach)?);
    let vm = Vm {
        root,
        kernel: &image,
        cache: &cache,
        kvm,
    };
    work(&vm, &guest)
}

struct Vm<'a> {
    root: &'a Path,
    kernel: &'a Path,
    cache: &'a Path,
    kvm: bool,
}

impl Vm<'_> {
    fn run(&self, guest: &str, limit: Duration) -> Result<(), String> {
        let (told, result) = self.boot(guest, limit);
        for line in told.lines() {
            println!("{}", line.trim_end());
        }
        result
    }

    fn boot(&self, guest: &str, limit: Duration) -> (String, Result<(), String>) {
        let slot = match slot(self.cache, VMS_AT_ONCE, SLOT_WAIT) {
            Ok(slot) => slot,
            Err(problem) => return (String::new(), Err(format!("{FAILED}{problem}"))),
        };
        let told = self.started(guest, limit);
        drop(slot);
        told
    }

    fn started(&self, guest: &str, limit: Duration) -> (String, Result<(), String>) {
        let report = match report(self.cache) {
            Ok(report) => report,
            Err(problem) => return (String::new(), Err(problem)),
        };
        let mut vng = Command::new("vng");
        vng.current_dir(self.root)
            .arg("--run")
            .arg(self.kernel)
            .args([
                "--user",
                "root",
                "--cpus",
                "2",
                "--memory",
                "2G",
                "--append",
                "vkms.create_default_dev=0",
                "--append",
                MARKER,
            ]);
        if !self.kvm {
            vng.arg("--disable-kvm");
        }
        vng.arg(format!("--qemu-opts=-serial file:{}", report.port));
        vng.arg("--exec").arg(guest);
        let ended = within(&vng, "the VM", limit);
        let told = fs::read_to_string(&report.path).unwrap_or_default();
        drop(report);
        let result = ended
            .map(drop)
            .and_then(|()| crate::guest::outcome(&told))
            .map_err(|problem| format!("{FAILED}{problem}"));
        (told, result)
    }
}

pub fn slot(cache: &Path, slots: usize, wait: Duration) -> Result<File, String> {
    let started = Instant::now();
    loop {
        for number in 0..slots {
            let path = cache.join(format!("vm-slot-{number}.lock"));
            let held = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&path)
                .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
            match held.try_lock() {
                Ok(()) => return Ok(held),
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => {
                    return Err(format!("cannot lock {}: {e}", path.display()));
                }
            }
        }
        if started.elapsed() >= wait {
            return Err(format!(
                "no VM could start within {} seconds: {slots} VMs already run on this machine",
                wait.as_secs()
            ));
        }
        std::thread::sleep(POLL);
    }
}

pub struct Report {
    pub path: PathBuf,
    pub port: String,
    _held: File,
}

impl Drop for Report {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub fn report(cache: &Path) -> Result<Report, String> {
    port(&cache.join("report-0-0.log"))?;
    claim(cache)?;
    let gate_path = cache.join("reports.lock");
    let gate = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&gate_path)
        .map_err(|e| format!("cannot open {}: {e}", gate_path.display()))?;
    gate.lock()
        .map_err(|e| format!("cannot lock {}: {e}", gate_path.display()))?;
    for entry in entries(cache)? {
        if is_report(&entry.name) && abandoned(&entry.path) {
            println!("vm: removing the abandoned {}", entry.path.display());
            match fs::remove_file(&entry.path) {
                Err(e) if e.kind() != ErrorKind::NotFound => {
                    return Err(format!("cannot remove {}: {e}", entry.path.display()));
                }
                _ => {}
            }
        }
    }
    let pid = std::process::id();
    for number in 0..REPORT_NAMES {
        let path = cache.join(format!("report-{pid}-{number}.log"));
        let port = port(&path)?;
        match File::options().write(true).create_new(true).open(&path) {
            Ok(held) => {
                let report = Report {
                    path,
                    port,
                    _held: held,
                };
                report
                    ._held
                    .lock()
                    .map_err(|e| format!("cannot lock {}: {e}", report.path.display()))?;
                return Ok(report);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("cannot create {}: {e}", path.display())),
        }
    }
    Err(format!(
        "{} already holds {REPORT_NAMES} reports in use by programs numbered {pid}",
        cache.display()
    ))
}

fn abandoned(path: &Path) -> bool {
    let plain = fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file());
    plain
        && File::open(path).is_ok_and(|file| match file.try_lock() {
            Ok(()) => true,
            Err(TryLockError::WouldBlock | TryLockError::Error(_)) => false,
        })
}

pub fn is_report(name: &str) -> bool {
    name.strip_prefix("report-")
        .and_then(|rest| rest.strip_suffix(".log"))
        .is_some_and(|middle| {
            !middle.is_empty() && middle.bytes().all(|b| b.is_ascii_digit() || b == b'-')
        })
}

fn port(path: &Path) -> Result<String, String> {
    let port = quoted(path)?;
    if port.contains(',') {
        return Err(format!("{port} contains a comma"));
    }
    Ok(port)
}

const SUPERVISOR: &str = r#"exec 3<&0
(read gone <&3; kill -s KILL -- "-$$") &
"$@" </dev/null 3<&- &
wait "$!""#;

pub fn contained(command: &Command) -> Command {
    let mut supervisor = Command::new("sh");
    supervisor
        .arg("-c")
        .arg(SUPERVISOR)
        .arg("sh")
        .arg(command.get_program())
        .args(command.get_args())
        .stdin(Stdio::piped())
        .process_group(0);
    if let Some(dir) = command.get_current_dir() {
        supervisor.current_dir(dir);
    }
    for (key, value) in command.get_envs() {
        match value {
            Some(value) => supervisor.env(key, value),
            None => supervisor.env_remove(key),
        };
    }
    supervisor
}

pub fn within(command: &Command, what: &str, limit: Duration) -> Result<ExitStatus, String> {
    let mut child = contained(command)
        .spawn()
        .map_err(|e| format!("cannot start {what}: {e}"))?;
    let started = Instant::now();
    let over = loop {
        match exited(child.id()) {
            Ok(true) => break Ok(false),
            Ok(false) if started.elapsed() < limit => std::thread::sleep(POLL),
            Ok(false) => break Ok(true),
            Err(problem) => break Err(problem),
        }
    };
    let stopped = stop(&mut child, STOP_LIMIT);
    match (over, stopped) {
        (Ok(false), Ok(status)) => Ok(status),
        (Ok(false), Err(problem)) => Err(format!(
            "{what} ended, but what it started could not be stopped: {problem}"
        )),
        (Ok(true), Ok(_)) => Err(format!(
            "{what} did not end within {} seconds and was stopped",
            limit.as_secs()
        )),
        (Ok(true), Err(problem)) => Err(format!(
            "{what} did not end within {} seconds and could not be stopped: {problem}",
            limit.as_secs()
        )),
        (Err(lost), Ok(_)) => Err(format!("cannot watch {what}, so it was stopped: {lost}")),
        (Err(lost), Err(problem)) => Err(format!(
            "cannot watch {what}: {lost}; it could not be stopped: {problem}"
        )),
    }
}

fn exited(pid: u32) -> Result<bool, String> {
    let path = format!("/proc/{pid}/stat");
    let stat = fs::read_to_string(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    Ok(member(&stat).is_none())
}

pub fn stop(child: &mut Child, patience: Duration) -> Result<ExitStatus, String> {
    let group = child.id();
    drop(child.stdin.take());
    let mut left = emptied(group, patience)?;
    if left > 0 {
        let killed = Command::new("kill")
            .args(["-s", "KILL", "--", &format!("-{group}")])
            .status();
        left = emptied(group, patience)?;
        if left > 0 {
            let _ = child.kill().and_then(|()| child.wait());
            return Err(match killed {
                Ok(status) => format!("{left} of its programs still run (kill: {status})"),
                Err(e) => format!("{left} of its programs still run (cannot start kill: {e})"),
            });
        }
    }
    child
        .wait()
        .map_err(|e| format!("cannot wait for its end: {e}"))
}

fn emptied(group: u32, patience: Duration) -> Result<usize, String> {
    let started = Instant::now();
    loop {
        let left = alive(group)?.len();
        if left == 0 || started.elapsed() > patience {
            return Ok(left);
        }
        std::thread::sleep(POLL);
    }
}

pub fn alive(group: u32) -> Result<Vec<u32>, String> {
    let listing = fs::read_dir("/proc").map_err(|e| format!("cannot list /proc: {e}"))?;
    Ok(listing
        .flatten()
        .filter_map(|entry| {
            let pid = entry.file_name().to_str()?.parse().ok()?;
            let stat = fs::read_to_string(entry.path().join("stat")).ok()?;
            (member(&stat)? == group).then_some(pid)
        })
        .collect())
}

pub fn member(stat: &str) -> Option<u32> {
    let (_, rest) = stat.rsplit_once(')')?;
    let mut fields = rest.split_whitespace();
    let state = fields.next()?;
    let group = fields.nth(1)?.parse().ok()?;
    (state != "Z" && state != "X").then_some(group)
}

fn quoted(path: &Path) -> Result<String, String> {
    let text = path
        .to_str()
        .ok_or_else(|| format!("{} is not valid UTF-8", path.display()))?;
    if text.contains('\'') {
        return Err(format!("{text} contains a quote"));
    }
    Ok(format!("'{text}'"))
}

fn run(command: &mut Command) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|e| format!("cannot start {command:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?} failed ({status})"))
    }
}

fn output(command: &mut Command) -> Result<String, String> {
    let out = command
        .output()
        .map_err(|e| format!("cannot start {command:?}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{command:?} failed ({})", out.status));
    }
    String::from_utf8(out.stdout).map_err(|_| format!("{command:?} printed invalid UTF-8"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_cache_of_the_vm_has_a_path_that_counts_from_every_folder() {
        let folder = |path: &str| Some(PathBuf::from(path));
        let here = std::env::current_dir().unwrap();
        let cached = |told, home| cached_in(told, home).unwrap();
        assert_eq!(cached(folder("cache"), folder("/home")), here.join("cache"));
        assert_eq!(cached(folder("/cache"), None), PathBuf::from("/cache"));
        let at_home = PathBuf::from("/home/.cache/bach-vm");
        assert_eq!(cached(None, folder("/home")), at_home);
        assert!(cached_in(None, None).is_err());
        assert!(cached_in(folder(""), None).is_err());
    }

    #[test]
    fn the_part_that_a_planted_bug_names_runs_first_and_every_other_after_it() {
        assert_eq!(in_order(None), Part::ALL);
        for first in Part::ALL {
            let order = in_order(Some(first));
            assert_eq!((order.len(), order[0]), (Part::ALL.len(), first));
            assert!(Part::ALL.iter().all(|part| order.contains(part)));
            assert_eq!(Part::named(first.word()), Some(first));
        }
        assert_eq!(Part::named(""), None);
    }

    #[test]
    fn only_the_restarts_vm_is_told_to_restart_a_thousand_times() {
        let words = |part, first, thousand| {
            guest_words("g", part, first, thousand)
                .split_whitespace()
                .skip(1)
                .map(ToString::to_string)
                .collect::<Vec<String>>()
        };
        for part in Part::ALL {
            for first in [false, true] {
                for thousand in [false, true] {
                    let told = words(part, first, thousand);
                    assert_eq!(Part::read(&told), Ok(part));
                    assert_eq!(told.iter().any(|w| w == crate::guest::FIRST_PROBLEM), first);
                    let many = thousand && part == Part::Restarts;
                    assert_eq!(
                        crate::guest::restarts(&told),
                        if many {
                            crate::guest::MANY_RESTARTS
                        } else {
                            crate::guest::FEW_RESTARTS
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn the_problems_of_several_vms_make_one_failure_line() {
        assert_eq!(joined(&[]), Ok(()));
        let one = vec![(
            Part::Settings,
            "the VM test failed: vm-guest: failed: a".to_string(),
        )];
        assert_eq!(
            joined(&one),
            Err("the VM test failed: --settings: vm-guest: failed: a".to_string())
        );
        let same = "the VM test failed: the VM did not end".to_string();
        let two = vec![(Part::Settings, same.clone()), (Part::Sleep, same)];
        let line = joined(&two).unwrap_err();
        assert_eq!(
            line,
            "the VM test failed: --settings: the VM did not end; --sleep: the VM did not end"
        );
        assert!(!line.contains('\n'));
    }

    #[test]
    fn no_more_vms_start_at_once_than_there_are_slots() {
        let folder = std::env::temp_dir().join(format!("xtask-vm-slots-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let first = slot(&folder, 2, Duration::ZERO).unwrap();
        let second = slot(&folder, 2, Duration::ZERO).unwrap();
        let third = slot(&folder, 2, Duration::from_millis(300));
        assert!(third.is_err_and(|e| e.contains("2 VMs already run")));
        drop(first);
        let again = slot(&folder, 2, Duration::from_secs(10)).unwrap();
        drop((second, again));
        fs::remove_dir_all(&folder).unwrap();
    }

    use super::*;

    #[test]
    fn a_changed_kernel_config_gets_a_new_fingerprint() {
        assert_ne!(fingerprint(b"CONFIG_A=y\n"), fingerprint(b"CONFIG_A=n\n"));
        assert_eq!(fingerprint(b"same"), fingerprint(b"same"));
    }

    #[test]
    fn a_kernel_kept_from_before_it_was_checked_is_not_used() {
        let (pin, config) = ("v7.3-c03c1a14507d", b"CONFIG_A=y\n");
        let unchecked = format!("linux-{pin}-{}", fingerprint(config));
        assert_ne!(image_name(pin, config), unchecked);
        assert!(is_image(&image_name(pin, config)));
    }

    #[test]
    fn a_kernel_that_was_built_from_an_older_config_is_noticed() {
        let wanted = "CONFIG_A=y\nCONFIG_AB=y\n\nCONFIG_C=n\nCONFIG_D=n\n";
        let made = "CONFIG_A=y\nCONFIG_AB=y\n# CONFIG_C is not set\nCONFIG_CD=y\n";
        assert!(left_out(wanted, made).is_empty());
        let older = "CONFIG_AB=y\nCONFIG_C=y\n# CONFIG_A is not set\n";
        assert_eq!(left_out(wanted, older), vec!["CONFIG_A=y", "CONFIG_C=n"]);
    }

    #[test]
    fn an_unfinished_copy_is_never_a_cache_hit() {
        let dir = scratch("publish");
        let image = dir.join("linux-x/bzImage");
        fs::create_dir_all(dir.join("linux-x")).unwrap();
        fs::write(image.with_extension("partial"), b"half a kern").unwrap();
        assert!(!image.is_file());
        assert!(publish(&dir.join("missing"), &image).is_err());
        assert!(!image.is_file());
        fs::write(dir.join("built"), b"a whole kernel").unwrap();
        publish(&dir.join("built"), &image).unwrap();
        assert_eq!(fs::read(&image).unwrap(), b"a whole kernel");
        assert!(!image.with_extension("partial").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    fn entry(name: &str, age: u64) -> Entry {
        Entry {
            path: PathBuf::from("/cache").join(name),
            name: name.to_string(),
            made: SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 - age),
        }
    }

    const CURRENT: &str = "src-v7.3-c03c1a14507d";

    fn image(number: u8) -> String {
        format!("linux-v7.3-c03c1a14507d-00000000000000{number:02}")
    }

    #[test]
    fn the_cache_keeps_one_source_tree_and_the_newest_images() {
        let entries = [
            entry("src-v7.2-0123456789ab", 50),
            entry("src-v7.1-0123456789ab.partial", 45),
            entry(CURRENT, 40),
            entry(&image(1), 30),
            entry(&image(2), 1),
            entry(&image(3), 2),
            entry(&image(4), 3),
            entry(&image(5), 4),
            entry("cache.lock", 99),
        ];
        assert_eq!(
            stale_sources(&entries, CURRENT),
            vec![
                PathBuf::from("/cache/src-v7.2-0123456789ab"),
                PathBuf::from("/cache/src-v7.1-0123456789ab.partial")
            ]
        );
        assert_eq!(
            stale_images(&entries, &image(1), 4),
            vec![PathBuf::from("/cache").join(image(5))]
        );
        assert_eq!(
            stale_images(&entries, &image(1), 2),
            vec![
                PathBuf::from("/cache").join(image(3)),
                PathBuf::from("/cache").join(image(4)),
                PathBuf::from("/cache").join(image(5))
            ]
        );
    }

    #[test]
    fn the_cache_only_prunes_its_own_names() {
        let entries = [
            entry("src-project", 90),
            entry("src-v7.2-0123456789AB", 70),
            entry("src-project.partial", 60),
            entry("src-v7.2-0123456789ab.part", 55),
            entry("linux-build", 50),
            entry(CLAIM, 40),
            entry(&image(1), 1),
        ];
        assert!(stale_sources(&entries, CURRENT).is_empty());
        assert!(stale_images(&entries, &image(1), 1).is_empty());
        assert!(is_source(CURRENT));
        assert!(is_source("src-v7.4-rc1-0123456789ab"));
        assert!(is_image(&image(7)));
        assert!(!is_image("linux-v7.3-c03c1a14507d"));
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bach-vm-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_folder_the_tool_did_not_make_is_never_touched() {
        let cache = scratch("foreign");
        let root = crate::workspace_root();
        let pin = format!("{KERNEL_TAG}-{}", KERNEL_COMMIT.get(..12).unwrap());
        let config = fs::read(root.join("vm/kernel.config")).unwrap();
        let planted = [
            format!("src-{pin}"),
            format!("src-{pin}.partial"),
            image_name(&pin, &config),
        ];
        for name in &planted {
            fs::create_dir_all(cache.join(name)).unwrap();
            fs::write(cache.join(name).join("mine"), b"keep").unwrap();
        }
        let refused = kernel(&root, &cache);
        assert!(refused.is_err());
        for name in &planted {
            assert_eq!(fs::read(cache.join(name).join("mine")).unwrap(), b"keep");
        }
        assert!(!cache.join(CLAIM).exists());
        assert_eq!(fs::read_dir(&cache).unwrap().count(), planted.len());
        fs::remove_dir_all(&cache).unwrap();
    }

    #[test]
    fn a_new_or_empty_folder_is_claimed_once() {
        let cache = scratch("claim");
        claim(&cache).unwrap();
        assert!(cache.join(CLAIM).is_file());
        fs::create_dir(cache.join("src-anything")).unwrap();
        claim(&cache).unwrap();
        fs::remove_dir_all(&cache).unwrap();
        fs::create_dir(&cache).unwrap();
        claim(&cache).unwrap();
        assert!(cache.join(CLAIM).is_file());
        fs::remove_dir_all(&cache).unwrap();
    }

    #[test]
    fn paths_with_quotes_are_refused() {
        assert_eq!(quoted(Path::new("/a b")), Ok("'/a b'".to_string()));
        assert!(quoted(Path::new("/it's")).is_err());
    }

    #[test]
    fn one_long_run_at_a_time_uses_a_build_folder() {
        let folder = scratch("long-run");
        let image = folder.join("long-run-kernel/bzImage");
        let first = alone(&image).unwrap();
        let refused = alone(&image).unwrap_err();
        assert!(
            refused.contains("another long run uses the build folder"),
            "{refused}"
        );
        assert!(refused.contains("long-run-kernel"), "{refused}");
        let elsewhere = alone(&folder.join("other/bzImage")).unwrap();
        drop(first);
        let started = Instant::now();
        let again = loop {
            match alone(&image) {
                Ok(held) => break held,
                Err(problem) if started.elapsed() > Duration::from_secs(5) => panic!("{problem}"),
                Err(_) => std::thread::sleep(POLL),
            }
        };
        drop((again, elsewhere));
        assert!(alone(Path::new("/")).is_err());
    }

    #[test]
    fn a_report_left_behind_is_removed_and_one_in_use_is_kept() {
        let cache = scratch("reports");
        claim(&cache).unwrap();
        let left = [
            cache.join("report-4242.log"),
            cache.join("report-4242-3.log"),
        ];
        for path in &left {
            fs::write(path, b"FAILED long ago").unwrap();
        }
        let foreign = ["report-notes.txt", "report-x.log", "report-.log", "reports"];
        for name in foreign {
            fs::write(cache.join(name), b"keep").unwrap();
        }
        fs::create_dir(cache.join("report-7.log")).unwrap();
        let first = report(&cache).unwrap();
        assert!(left.iter().all(|path| !path.exists()));
        assert!(first.path.is_file());
        let second = report(&cache).unwrap();
        assert!(first.path.is_file());
        assert!(second.path.is_file());
        assert_ne!(first.path, second.path);
        assert!(second.port.contains(second.path.to_str().unwrap()));
        let (first_path, second_path) = (first.path.clone(), second.path.clone());
        drop(second);
        assert!(!second_path.exists());
        assert!(first_path.is_file());
        drop(first);
        assert!(!first_path.exists());
        for name in foreign {
            assert_eq!(fs::read(cache.join(name)).unwrap(), b"keep");
        }
        assert!(cache.join("report-7.log").is_dir());
        fs::remove_dir_all(&cache).unwrap();
    }

    #[test]
    fn a_cache_path_that_qemu_would_misread_gets_no_report() {
        for name in ["with,comma", "it's"] {
            let cache = scratch(name);
            assert!(report(&cache).is_err());
            assert!(!cache.exists());
        }
    }

    #[test]
    fn a_folder_the_tool_did_not_make_gets_no_report() {
        let cache = scratch("foreign-report");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("report-1.log"), b"mine").unwrap();
        assert!(report(&cache).is_err());
        assert_eq!(fs::read(cache.join("report-1.log")).unwrap(), b"mine");
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 1);
        fs::remove_dir_all(&cache).unwrap();
    }

    #[test]
    fn only_report_names_are_reports() {
        assert!(is_report("report-12.log"));
        assert!(is_report("report-12-3.log"));
        assert!(!is_report("report-.log"));
        assert!(!is_report("report-12.log.partial"));
        assert!(!is_report("report-x.log"));
        assert!(!is_report("reports.lock"));
        assert!(!is_report("cache.lock"));
    }

    fn empty(group: u32) -> bool {
        alive(group).unwrap().is_empty()
    }

    fn noted(note: &Path) -> Vec<u32> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let text = fs::read_to_string(note).unwrap_or_default();
            if text.ends_with('\n') || Instant::now() > deadline {
                return text.lines().map(|line| line.parse().unwrap()).collect();
            }
            std::thread::sleep(POLL);
        }
    }

    const TREE: &str = "sh -c 'sleep 30 & wait' & cut -d' ' -f5 /proc/$$/stat > \"$0\"; wait";

    #[test]
    fn a_program_that_never_ends_is_stopped_with_everything_it_started() {
        let dir = scratch("endless");
        fs::create_dir_all(&dir).unwrap();
        let note = dir.join("group");
        let mut endless = Command::new("sh");
        endless.arg("-c").arg(TREE).arg(&note);
        let started = Instant::now();
        let ended = within(&endless, "the endless program", Duration::from_secs(2));
        assert_eq!(
            ended,
            Err("the endless program did not end within 2 seconds and was stopped".to_string())
        );
        assert!(started.elapsed() < Duration::from_secs(2) + STOP_LIMIT);
        let group = noted(&note);
        assert_eq!(group.len(), 1);
        assert!(empty(group[0]));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn programs_that_come_and_go_while_it_is_stopped_do_not_get_away() {
        let dir = scratch("relay");
        fs::create_dir_all(&dir).unwrap();
        let note = dir.join("group");
        let relay = dir.join("relay.sh");
        fs::write(
            &relay,
            "[ \"$1\" -gt 0 ] || exit 0\nsleep 0.02\nsh \"$0\" $(($1 - 1)) &\n",
        )
        .unwrap();
        let mut restless = Command::new("sh");
        restless
            .arg("-c")
            .arg("for runner in 1 2 3 4; do sh \"$1\" 500 & done; cut -d' ' -f5 /proc/$$/stat > \"$0\"; sleep 20")
            .arg(&note)
            .arg(&relay);
        let ended = within(&restless, "the restless program", Duration::from_secs(1));
        assert_eq!(
            ended,
            Err("the restless program did not end within 1 seconds and was stopped".to_string())
        );
        let group = noted(&note);
        assert_eq!(group.len(), 1);
        assert!(empty(group[0]));
        std::thread::sleep(Duration::from_millis(500));
        assert!(empty(group[0]));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_program_does_not_outlive_the_one_that_watches_it() {
        let dir = scratch("orphan");
        fs::create_dir_all(&dir).unwrap();
        let note = dir.join("group");
        let mut endless = Command::new("sh");
        endless.arg("-c").arg(TREE).arg(&note);
        let mut child = contained(&endless).spawn().unwrap();
        let group = noted(&note);
        assert_eq!(group, [child.id()]);
        let deadline = Instant::now() + Duration::from_secs(10);
        while alive(child.id()).unwrap().len() < 5 && Instant::now() < deadline {
            std::thread::sleep(POLL);
        }
        assert_eq!(alive(child.id()).unwrap().len(), 5);
        drop(child.stdin.take());
        let ended = child.wait().unwrap();
        assert!(!ended.success());
        let deadline = Instant::now() + Duration::from_secs(10);
        while !empty(group[0]) && Instant::now() < deadline {
            std::thread::sleep(POLL);
        }
        assert!(empty(group[0]));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_program_whose_watcher_died_is_still_stopped() {
        let dir = scratch("unwatched");
        fs::create_dir_all(&dir).unwrap();
        let note = dir.join("group");
        let mut endless = Command::new("sh");
        endless.arg("-c").arg(TREE).arg(&note);
        let mut child = contained(&endless).spawn().unwrap();
        let group = child.id();
        assert_eq!(noted(&note), [group]);
        let line = |pid: u32| fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let watchers: Vec<u32> = alive(group)
            .unwrap()
            .into_iter()
            .filter(|pid| *pid != group && line(*pid) == line(group))
            .collect();
        assert_eq!(watchers.len(), 1);
        let killed = Command::new("kill")
            .arg(watchers[0].to_string())
            .status()
            .unwrap();
        assert!(killed.success());
        let started = Instant::now();
        let ended = stop(&mut child, Duration::from_secs(1)).unwrap();
        assert!(!ended.success());
        assert!(started.elapsed() >= Duration::from_secs(1));
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(empty(group));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_a_program_leaves_behind_when_it_ends_is_stopped() {
        let dir = scratch("early");
        fs::create_dir_all(&dir).unwrap();
        let note = dir.join("group");
        let mut early = Command::new("sh");
        early
            .arg("-c")
            .arg("cut -d' ' -f5 /proc/$$/stat > \"$0\"; sh -c 'sleep 30 & wait' & exit 7")
            .arg(&note);
        let started = Instant::now();
        let ended = within(&early, "the early program", Duration::from_secs(30)).unwrap();
        assert_eq!(ended.code(), Some(7));
        assert!(started.elapsed() < STOP_LIMIT);
        let group = noted(&note);
        assert_eq!(group.len(), 1);
        assert!(empty(group[0]));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_a_killed_program_leaves_behind_is_stopped() {
        let dir = scratch("crashed");
        fs::create_dir_all(&dir).unwrap();
        let note = dir.join("group");
        let mut crashed = Command::new("sh");
        crashed
            .arg("-c")
            .arg("cut -d' ' -f5 /proc/$$/stat > \"$0\"; sleep 30 & kill -s KILL $$")
            .arg(&note);
        let ended = within(&crashed, "the crashed program", Duration::from_secs(30)).unwrap();
        assert_eq!(ended.code(), Some(128 + 9));
        let group = noted(&note);
        assert_eq!(group.len(), 1);
        assert!(empty(group[0]));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_program_that_ends_in_time_is_not_stopped() {
        let dir = scratch("quick");
        fs::create_dir_all(&dir).unwrap();
        let mut quick = Command::new("sh");
        quick
            .arg("-c")
            .arg("cut -d' ' -f5 /proc/$$/stat > group; echo \"$WORD\" > word; cat > input; exit 7")
            .current_dir(&dir)
            .env("WORD", "kept");
        let ended = within(&quick, "the quick program", Duration::from_secs(30)).unwrap();
        assert_eq!(ended.code(), Some(7));
        assert_eq!(fs::read_to_string(dir.join("word")).unwrap(), "kept\n");
        assert_eq!(fs::read_to_string(dir.join("input")).unwrap(), "");
        let group = noted(&dir.join("group"));
        assert_ne!(group, [std::process::id()]);
        assert!(empty(group[0]));
        let missing = within(
            &Command::new("/nonexistent/bach-vm"),
            "the missing program",
            Duration::from_secs(30),
        )
        .unwrap();
        assert_eq!(missing.code(), Some(127));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_group_is_read_past_a_tricky_program_name() {
        assert_eq!(member("12 (sleep) S 7 9 12 0"), Some(9));
        assert_eq!(member("12 (a) R 1 2 (b) S 7 9 12"), Some(9));
        assert_eq!(member("12 (sleep) Z 7 9 12 0"), None);
        assert_eq!(member("12 sleep"), None);
    }
}
