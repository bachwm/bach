#[cfg(test)]
mod tests;

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{BufRead, ErrorKind, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
use std::path::{Path, PathBuf};
use std::process::Command;

const GREETD: &str = "greetd.service";
const GREETD_FOLDER: &str = "etc/greetd";
const READ_FIRST: &str = "greetd.conf";
const SETTINGS: &str = "config.toml";
const UNIT_FOLDERS: [&str; 2] = ["usr/lib/systemd/system", "etc/systemd/system"];
const MANAGER: &str = "etc/systemd/system/display-manager.service";
const GRAPHICAL: &str = "graphical.target";
const FOR_BOTH: [&str; 3] = [GUARD, "bach", "bach-login"];
const PAM_FILES: [&str; 2] = ["etc/pam.d/bach-login", "usr/lib/pam.d/bach-login"];
const USERS: [&str; 3] = ["greeter", "_greetd", "greetd"];
const PAM_FILE: &str = "etc/pam.d/bach-login";
const ARCH: System = System {
    sign: "etc/pam.d/system-local-login",
    pam: include_str!("../../../share/pam.d/arch/bach-login"),
    console: 1,
};
const DEBIAN: System = System {
    sign: "etc/pam.d/common-auth",
    pam: include_str!("../../../share/pam.d/debian/bach-login"),
    console: 7,
};
const FEDORA: System = System {
    sign: "etc/pam.d/postlogin",
    pam: include_str!("../../../share/pam.d/fedora/bach-login"),
    console: 1,
};
const INSTALLED: &str = "usr/local/lib/bach";
const STATE: &str = "var/lib/bach-login";
const LOOKS: &str = "var/lib/bach-looks";
const ALL_MAY_LEAVE_ONE: u32 = 0o1733;
const THE_SCRIPT: &str = include_str!("../../../share/login/bach-login-start");
const SCRIPT: &str = "bach-login-start";
const GUARD: &str = "bach-guard";
const OTHERS_MAY_WRITE: u32 = 0o022;
const ALL_RIGHTS: u32 = 0o7777;
const ALL_MAY_RUN: u32 = 0o005;
const ALL_MAY_PASS: u32 = 0o001;
const REFUSED: i32 = 1;
const WARNING: &str = "\
WARNING
  - From the next restart on you log in with your password.
    Without the password you can't log in.
  - There is no undo. If you want your old login back, you have to
    restore it yourself. Console 2 (Ctrl+Alt+F2) still works for that.
  - This does not check for unusual setups, such as two logins turned
    on at once. That is up to you.
";
const UNCHANGED: &str = "Nothing was changed.";
const AGAIN: &str = "Run this again once that is put right.";
const HEADER: &str = "# Written by `bachctl login setup`.\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Gui,
    Tui,
}

impl Kind {
    pub fn named(name: &str) -> Option<Kind> {
        match name {
            "gui" => Some(Kind::Gui),
            "tui" => Some(Kind::Tui),
            _ => None,
        }
    }

    fn called(self) -> &'static str {
        match self {
            Kind::Gui => "Bach's login screen",
            Kind::Tui => "Bach's text login",
        }
    }
}

struct Computer {
    root: PathBuf,
    owner: u32,
    person: Option<u32>,
    folder: PathBuf,
}

struct System {
    sign: &'static str,
    pam: &'static str,
    console: u32,
}

#[derive(Debug, PartialEq, Eq)]
struct Copies {
    programs: &'static [&'static str],
    pam: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
struct Plan {
    kind: Kind,
    folder: PathBuf,
    copies: Option<Copies>,
    state: Option<(u32, u32)>,
    looks: bool,
    settings: PathBuf,
    text: String,
    kept: Option<PathBuf>,
    old: Option<String>,
    stops_at_text: bool,
}

pub fn set_up(kind: Kind) -> Result<(), String> {
    if !rustix::process::geteuid().is_root() {
        return Err("this changes the login of the computer, so run it with sudo".to_string());
    }
    let program = std::env::current_exe().map_err(|e| format!("cannot find Bach's folder: {e}"))?;
    let person = std::env::var("SUDO_USER").ok();
    let person = person.filter(|name| name != "root");
    let number = std::env::var("SUDO_UID").ok();
    let computer = Computer {
        root: PathBuf::from("/"),
        owner: 0,
        person: number.and_then(|number| number.parse().ok()),
        folder: program.parent().unwrap_or(Path::new("/")).to_path_buf(),
    };
    let plan = computer
        .scan(kind)
        .map_err(|why| format!("{why}\n{UNCHANGED}"))?;
    says(&computer.explains(&plan, person.is_some()))?;
    if !is_a_yes(&mut std::io::stdin().lock()) {
        return Err(UNCHANGED.to_string());
    }
    let ready = computer.makes_ready(&plan);
    let tried = ready.and_then(|()| match &person {
        Some(name) => tries_the_password(&plan, name),
        None => Ok(()),
    });
    if let Err(why) = tried {
        computer.forgets(&plan);
        return Err(format!("{why}\n{UNCHANGED}"));
    }
    computer
        .installs(&plan)
        .and_then(|()| computer.switches(&plan))
        .map_err(|why| match plan.copies {
            Some(_) => format!("{why}\nThe new programs may be in place already. {AGAIN}"),
            None => format!("{why}\n{AGAIN}"),
        })?;
    says(&format!(
        "Done. Restart the computer to see {}.\n",
        kind.called()
    ))
}

fn says(text: &str) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|e| format!("cannot show what this command says: {e}"))
}

fn is_a_yes(from: &mut dyn BufRead) -> bool {
    let mut answer = String::new();
    let read = from.read_line(&mut answer);
    read.is_ok_and(|read| read > 0)
        && ["", "y", "yes"].contains(&answer.trim().to_lowercase().as_str())
}

impl Computer {
    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    fn scan(&self, kind: Kind) -> Result<Plan, String> {
        let has_greetd = UNIT_FOLDERS.map(|folder| self.at(folder).join(GREETD).exists());
        if !has_greetd.contains(&true) {
            return Err("greetd, which starts the login, is not installed".to_string());
        }
        let programs = match kind {
            Kind::Gui => &FOR_BOTH[..],
            Kind::Tui => &FOR_BOTH[..1],
        };
        let system = [ARCH, DEBIAN, FEDORA]
            .into_iter()
            .find(|system| self.at(system.sign).exists());
        let console = system.as_ref().map_or(1, |system| system.console);
        let is_a_build = !self.folder.join(SCRIPT).exists();
        let (folder, copies) = if is_a_build {
            for name in programs {
                self.belongs_to_the_person(&self.folder.join(name))?;
            }
            for place in [INSTALLED, PAM_FILE] {
                let place = self.at(place);
                let there = place.ancestors().find(|part| part.exists());
                self.belongs_to_root(there.unwrap_or(&place))?;
            }
            let system = system.ok_or(
                "how this system checks passwords is not known: Bach has files for Arch, Debian and Fedora",
            )?;
            let pam = system.pam;
            (self.at(INSTALLED), Some(Copies { programs, pam }))
        } else {
            self.is_safe(&self.folder, programs)?;
            (self.folder.clone(), None)
        };
        let greetd = self.at(GREETD_FOLDER);
        self.belongs_to_root(&greetd)?;
        let settings = [READ_FIRST, SETTINGS].map(|name| greetd.join(name));
        let settings = settings
            .iter()
            .find(|path| path.exists())
            .unwrap_or(&settings[1]);
        if settings.exists() {
            self.belongs_to_root(settings)?;
        }
        let is_ours = fs::read_to_string(settings).is_ok_and(|text| text.starts_with(HEADER));
        let kept = settings.with_added_extension("before-bach");
        let target = self.systemctl(&["get-default"])?;
        let (user, number, group) = self.account()?;
        Ok(Plan {
            kind,
            text: settings_for(kind, &folder, &user, console),
            folder,
            copies,
            state: (!self.at(STATE).exists()).then_some((number, group)),
            looks: kind == Kind::Gui && self.lacks_the_looks()?,
            kept: (settings.exists() && !is_ours).then_some(kept),
            settings: settings.clone(),
            old: self.old_login(),
            stops_at_text: target.trim() != GRAPHICAL,
        })
    }

    fn lacks_the_looks(&self) -> Result<bool, String> {
        let looks = self.at(LOOKS);
        let about = match looks.symlink_metadata() {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(true),
            about => about.map_err(|e| format!("cannot look at {}: {e}", looks.display()))?,
        };
        if !about.is_dir() || about.uid() != self.owner {
            return Err(format!(
                "{} is not a folder that belongs to root; remove it and try again",
                looks.display()
            ));
        }
        Ok(about.mode() & ALL_RIGHTS != ALL_MAY_LEAVE_ONE)
    }

    fn is_safe(&self, folder: &Path, programs: &[&str]) -> Result<(), String> {
        for name in programs.iter().chain(&[SCRIPT]) {
            let program = folder.join(name);
            self.belongs_to_root(&program)?;
            self.can_be_run(&program)?;
        }
        let pam = PAM_FILES.map(|file| self.at(file));
        self.belongs_to_root(pam.iter().find(|file| file.exists()).unwrap_or(&pam[0]))
    }

    fn can_be_run(&self, path: &Path) -> Result<(), String> {
        let allows = |path: &Path, rights| {
            fs::metadata(path).is_ok_and(|about| about.mode() & rights == rights)
        };
        let folders = path.ancestors().skip(1);
        let mut folders = folders.take_while(|part| part.starts_with(&self.root));
        if path.is_file()
            && allows(path, ALL_MAY_RUN)
            && folders.all(|folder| allows(folder, ALL_MAY_PASS))
        {
            return Ok(());
        }
        Err(format!(
            "greetd's account cannot run {}, because its rights do not allow it",
            path.display()
        ))
    }

    fn belongs_to_root(&self, path: &Path) -> Result<(), String> {
        self.belongs_to(path, &[self.owner], "root")
    }

    fn belongs_to_the_person(&self, path: &Path) -> Result<(), String> {
        let owners = [self.owner, self.person.unwrap_or(self.owner)];
        self.belongs_to(path, &owners, "you")
    }

    fn belongs_to(&self, path: &Path, who: &[u32], name: &str) -> Result<(), String> {
        let real = fs::canonicalize(path).map_err(|_| format!("{} is missing", path.display()))?;
        let parts = real.ancestors().chain(path.ancestors().skip(1));
        for part in parts.filter(|part| part.starts_with(&self.root)) {
            let about = fs::metadata(part)
                .map_err(|e| format!("cannot look at {}: {e}", part.display()))?;
            if !who.contains(&about.uid()) || about.mode() & OTHERS_MAY_WRITE != 0 {
                return Err(format!(
                    "{} can be changed by somebody other than {name}, who could then put a false login in its place",
                    part.display()
                ));
            }
        }
        Ok(())
    }

    fn old_login(&self) -> Option<String> {
        let to = fs::read_link(self.at(MANAGER)).ok()?;
        let name = to.file_name().and_then(OsStr::to_str)?;
        let file = match to.strip_prefix("/") {
            Ok(to) => self.root.join(to),
            Err(_) => self.at("etc/systemd/system").join(&to),
        };
        let is_old = name.ends_with(".service") && name != GREETD && file.exists();
        is_old.then(|| name.to_string())
    }

    fn account(&self) -> Result<(String, u32, u32), String> {
        let accounts = fs::read_to_string(self.at("etc/passwd"))
            .map_err(|e| format!("cannot read /etc/passwd: {e}"))?;
        let mut found = accounts.lines().filter_map(|line| {
            let mut parts = line.split(':');
            let name = parts.next().filter(|name| USERS.contains(name))?;
            let mut numbers = parts.skip(1).map(str::parse);
            Some((
                name.to_string(),
                numbers.next()?.ok()?,
                numbers.next()?.ok()?,
            ))
        });
        found
            .next()
            .ok_or_else(|| "greetd's own account, `greeter`, is missing".to_string())
    }

    fn new_files(&self, plan: &Plan) -> Vec<PathBuf> {
        let Some(copies) = &plan.copies else {
            return Vec::new();
        };
        let programs = copies.programs.iter().chain(&[SCRIPT]);
        let programs = programs.map(|name| plan.folder.join(name));
        programs.chain([self.at(PAM_FILE)]).collect()
    }

    fn makes_ready(&self, plan: &Plan) -> Result<(), String> {
        let Some(copies) = &plan.copies else {
            return Ok(());
        };
        fs::create_dir_all(&plan.folder)
            .map_err(|e| format!("cannot make {}: {e}", plan.folder.display()))?;
        for name in copies.programs {
            let program =
                fs::read(self.folder.join(name)).map_err(|e| format!("cannot read {name}: {e}"))?;
            writes_beside(&plan.folder.join(name), &program, 0o755)?;
        }
        writes_beside(&plan.folder.join(SCRIPT), THE_SCRIPT.as_bytes(), 0o755)?;
        writes_beside(&self.at(PAM_FILE), copies.pam.as_bytes(), 0o644)
    }

    fn forgets(&self, plan: &Plan) {
        for path in self.new_files(plan) {
            let _ = fs::remove_file(beside(&path));
        }
    }

    fn installs(&self, plan: &Plan) -> Result<(), String> {
        for path in self.new_files(plan) {
            takes_its_place(&path)?;
        }
        if let Some(copies) = &plan.copies {
            fs::set_permissions(&plan.folder, PermissionsExt::from_mode(0o755))
                .map_err(|e| format!("cannot open {} to all: {e}", plan.folder.display()))?;
            self.is_safe(&plan.folder, copies.programs)?;
        }
        if let Some((user, group)) = plan.state {
            let state = self.at(STATE);
            fs::create_dir_all(&state)
                .and_then(|()| fs::set_permissions(&state, PermissionsExt::from_mode(0o700)))
                .and_then(|()| chown(&state, Some(user), Some(group)))
                .map_err(|e| format!("cannot make {}: {e}", state.display()))?;
        }
        if plan.looks {
            let looks = self.at(LOOKS);
            fs::create_dir_all(&looks)
                .and_then(|()| {
                    fs::set_permissions(&looks, PermissionsExt::from_mode(ALL_MAY_LEAVE_ONE))
                })
                .map_err(|e| format!("cannot make {}: {e}", looks.display()))?;
        }
        Ok(())
    }

    fn explains(&self, plan: &Plan, tries: bool) -> String {
        let kind = plan.kind.called();
        let mut steps = Vec::new();
        if plan.copies.is_some() {
            steps.push(format!(
                "copy the login's programs to {}\n     and write {}, which says how it checks a password",
                plan.folder.display(),
                self.at(PAM_FILE).display()
            ));
        }
        if tries {
            steps.push(
                "ask for your password and try it with Bach's login;\n     if that fails, nothing is changed"
                    .to_string(),
            );
        }
        if plan.state.is_some() {
            steps.push(format!(
                "make {}, where it keeps who logged in last",
                self.at(STATE).display()
            ));
        }
        if plan.looks {
            steps.push(format!(
                "make {} if it is missing,\n     and let every account leave its look for the login screen there",
                self.at(LOOKS).display()
            ));
        }
        if let Some(kept) = &plan.kept {
            steps.push(format!(
                "keep a copy of greetd's settings as\n     {}",
                kept.display()
            ));
        }
        steps.push(format!("write new settings, so that greetd starts {kind}"));
        steps.push(format!("turn on {GREETD}"));
        steps.extend(plan.old.iter().map(|old| format!("turn off {old}")));
        if plan.stops_at_text {
            steps.push("have the computer start into the login and not into a text console".into());
        }
        let steps = (1..).zip(steps);
        let steps: String = steps.map(|(n, step)| format!("  {n}. {step}\n")).collect();
        format!(
            "\nThis makes {kind} the login of this computer.\n\n\
             Here is what it will do:\n{steps}\n{WARNING}\nProceed? [Y/n] "
        )
    }

    fn switches(&self, plan: &Plan) -> Result<(), String> {
        if let Some(kept) = &plan.kept {
            fs::copy(&plan.settings, kept)
                .map_err(|e| format!("cannot write {}: {e}", kept.display()))?;
        }
        writes_beside(&plan.settings, plan.text.as_bytes(), 0o644)
            .and_then(|()| takes_its_place(&plan.settings))?;
        self.systemctl(&["enable", "--force", GREETD])?;
        if let Some(old) = &plan.old {
            self.systemctl(&["disable", old]).map_err(|why| {
                format!("{why}\nBach's login is on. Turn the old one off with `sudo systemctl disable {old}`, or both may start.")
            })?;
        }
        if plan.stops_at_text {
            self.systemctl(&["set-default", GRAPHICAL])?;
        }
        Ok(())
    }

    fn systemctl(&self, words: &[&str]) -> Result<String, String> {
        let shown = words.join(" ");
        let mut command = Command::new("/usr/bin/systemctl");
        if self.root != Path::new("/") {
            command.arg("--root").arg(&self.root);
        }
        let done = command
            .args(words)
            .output()
            .map_err(|e| format!("cannot start systemctl: {e}"))?;
        match done.status.success() {
            true => Ok(String::from_utf8_lossy(&done.stdout).into_owned()),
            false => Err(format!(
                "`systemctl {shown}` failed: {}",
                String::from_utf8_lossy(&done.stderr).trim()
            )),
        }
    }
}

fn tries_the_password(plan: &Plan, account: &str) -> Result<(), String> {
    let guard = plan.folder.join(GUARD);
    let (guard, service) = match plan.copies {
        Some(_) => (beside(&guard), "bach-login.new"),
        None => (guard, "bach-login"),
    };
    let ended = Command::new(guard)
        .args(["--try", account, service])
        .env_clear()
        .status()
        .map_err(|e| format!("cannot start {GUARD} to try your password: {e}"))?;
    match ended.code() {
        Some(0) => Ok(()),
        Some(REFUSED) => Err(format!("Bach's login did not let {account} in.")),
        _ => Err(format!(
            "Whether Bach's login lets {account} in is not known."
        )),
    }
}

fn settings_for(kind: Kind, folder: &Path, user: &str, console: u32) -> String {
    let option = match kind {
        Kind::Gui => "",
        Kind::Tui => " --text",
    };
    format!(
        "{HEADER}\n\
         [terminal]\nvt = {console}\n\n\
         [general]\nservice = \"bach-login\"\nsource_profile = false\n\n\
         [default_session]\ncommand = \"{}{option}\"\nuser = \"{user}\"\nservice = \"bach-login\"\n",
        folder.join(SCRIPT).display()
    )
}

pub fn asks_for_a_password(settings: &str) -> bool {
    settings.starts_with(HEADER)
        && !settings.contains("initial_session")
        && settings.lines().any(starts_our_login)
}

fn starts_our_login(line: &str) -> bool {
    let quoted = line.strip_prefix("command = \"");
    quoted
        .and_then(|rest| rest.strip_suffix('"'))
        .map(|command| command.strip_suffix(" --text").unwrap_or(command))
        .filter(|program| !program.contains([' ', '"']))
        .is_some_and(|program| Path::new(program).ends_with(SCRIPT))
}

fn beside(path: &Path) -> PathBuf {
    path.with_added_extension("new")
}

fn writes_beside(path: &Path, bytes: &[u8], rights: u32) -> Result<(), String> {
    let new = beside(path);
    let _ = fs::remove_file(&new);
    let written = File::create_new(&new).and_then(|mut file| {
        file.write_all(bytes)?;
        file.set_permissions(PermissionsExt::from_mode(rights))?;
        file.sync_all()
    });
    written.map_err(|e| format!("cannot write {}: {e}", new.display()))
}

fn takes_its_place(path: &Path) -> Result<(), String> {
    fs::rename(beside(path), path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}
