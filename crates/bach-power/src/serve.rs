use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bach_config::power::{self, Power};
use bach_file::Followed;
use bach_locale::Texts;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::time::{ClockId, clock_gettime};
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, DispatchError, EventQueue, QueueHandle, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;

use crate::backlight::{self, Backlight};
use crate::buses::{Buses, Cleared};
use crate::rules::{Due, Rules, Why};
use crate::supplies;

const A_SLEEP: Duration = Duration::from_secs(1);

pub struct Pace {
    pub minute: Duration,
    pub looks_every: Duration,
    pub reads_power_every: Duration,
}

type Named = dyn Fn(&str) -> Option<OsString> + Send;

pub struct Surroundings {
    pub supplies: PathBuf,
    pub backlights: PathBuf,
    pub settings: Option<PathBuf>,
    pub buses: Buses,
    pub pace: Pace,
    pub slept: Box<dyn Fn() -> Duration + Send>,
    pub say: Box<dyn Fn(&str) + Send>,
    pub named: Box<Named>,
}

impl Surroundings {
    pub fn real(settings: Option<PathBuf>, say: impl Fn(&str) + Send + 'static) -> Surroundings {
        Surroundings {
            supplies: PathBuf::from(supplies::FOLDER),
            backlights: PathBuf::from(backlight::FOLDER),
            settings,
            buses: Buses::default(),
            pace: Pace {
                minute: Duration::from_secs(60),
                looks_every: Duration::from_secs(2),
                reads_power_every: Duration::from_secs(10),
            },
            slept: Box::new(slept),
            say: Box::new(say),
            named: Box::new(|name| std::env::var_os(name)),
        }
    }
}

fn slept() -> Duration {
    let read = |clock| Duration::try_from(clock_gettime(clock)).unwrap_or_default();
    let with_sleep = read(ClockId::Boottime);
    with_sleep.saturating_sub(read(ClockId::Monotonic))
}

struct Watch {
    notification: ExtIdleNotificationV1,
    after: Duration,
}

struct Program {
    around: Surroundings,
    texts: Texts,
    file: Followed<Power>,
    rules: Rules,
    notifier: ExtIdleNotifierV1,
    seat: WlSeat,
    handle: QueueHandle<Program>,
    watch: Option<Watch>,
    looks_at: Instant,
    reads_power_at: Instant,
    slept: Duration,
    cleared: Option<(Why, Cleared)>,
    shown: Option<u32>,
    no_notice: Option<String>,
    no_sleep: Option<String>,
    no_profile: Option<String>,
    no_light: Option<String>,
    no_limit: Option<String>,
    backlight: Backlight,
}

fn once<T>(said: &mut Option<String>, result: Result<T, String>, say: impl Fn(&str)) -> Option<T> {
    match result {
        Ok(value) => {
            *said = None;
            Some(value)
        }
        Err(problem) => {
            if said.as_ref() != Some(&problem) {
                say(&problem);
            }
            *said = Some(problem);
            None
        }
    }
}

impl Program {
    fn notices_a_sleep(&mut self, now: Instant) {
        let slept = (self.around.slept)();
        if slept.saturating_sub(self.slept) >= A_SLEEP {
            self.rules.woke();
            self.watches_no_more();
            self.looks_at = now;
            self.reads_power_at = now;
        }
        self.slept = self.slept.max(slept);
    }

    fn looks(&mut self, now: Instant) {
        if now < self.looks_at {
            return;
        }
        self.looks_at = now + self.around.pace.looks_every;
        let settings = *self.file.settings(&self.around.say);
        self.rules.follow(settings);
        if now >= self.reads_power_at || self.rules.hurries() {
            self.reads_power(now);
        }
        self.watches();
    }

    fn reads_power(&mut self, now: Instant) {
        self.reads_power_at = now + self.around.pace.reads_power_every;
        self.rules.power(supplies::read(&self.around.supplies));
    }

    fn watches(&mut self) {
        let after = self.rules.wants();
        if self.watch.as_ref().map(|watch| watch.after) == after {
            return;
        }
        self.watches_no_more();
        self.watch = after.map(|after| {
            let millis = u32::try_from(after.as_millis()).unwrap_or(u32::MAX);
            Watch {
                notification: self.notifier.get_idle_notification(
                    millis,
                    &self.seat,
                    &self.handle,
                    (),
                ),
                after,
            }
        });
    }

    fn watches_no_more(&mut self) {
        if let Some(watch) = self.watch.take() {
            watch.notification.destroy();
        }
        self.rules.unused(false);
    }

    fn due(&mut self, now: Instant) -> Option<Due> {
        self.rules.due(now)?;
        self.reads_power(now);
        self.watches();
        self.rules.due(now)
    }

    fn acts(&mut self, now: Instant) {
        let cleared = self.cleared.take();
        let Some(due) = self.due(now) else {
            return;
        };
        let Surroundings {
            backlights,
            buses,
            say,
            ..
        } = &self.around;
        let worked = match due {
            Due::Profile(profile) => {
                let taken = once(&mut self.no_profile, buses.takes(profile), say).is_some();
                if taken {
                    say(&format!("the power profile is now {}", profile.word()));
                }
                taken
            }
            Due::Light(percent) => {
                let sets = |name: &str, to| buses.sets_light(name, to);
                let lit = self.backlight.goes_to(backlights, percent, sets);
                once(&mut self.no_light, lit, say).is_some()
            }
            Due::Limit(on) => once(&mut self.no_limit, buses.limits(on), say).is_some(),
            Due::Warn { level, percent } => {
                let settings = self.rules.settings();
                let warned = buses.warns((level, percent), &settings, &self.texts, self.shown);
                let shown = once(&mut self.no_notice, warned, say);
                self.shown = shown.or(self.shown);
                shown.is_some()
            }
            Due::TakeBack => self
                .shown
                .take()
                .is_none_or(|shown| buses.takes_back(shown).is_ok()),
            Due::Sleep(why) => {
                let slept = match cleared.filter(|(made_for, _)| *made_for == why) {
                    Some((_, cleared)) => cleared.sleeps(),
                    None => match buses.may_sleep(why) {
                        Ok(cleared) => {
                            self.cleared = Some((why, cleared));
                            return;
                        }
                        Err(problem) => Err(problem),
                    },
                };
                let sleeps = once(&mut self.no_sleep, slept, say).is_some();
                if sleeps {
                    say(match why {
                        Why::Unused => "nobody uses the computer, so it goes to sleep",
                        Why::Empty => "the battery is nearly empty, so the computer goes to sleep",
                    });
                }
                sleeps
            }
        };
        self.rules.done(due, worked, Instant::now());
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for Program {
    fn event(
        program: &mut Program,
        notification: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Program>,
    ) {
        let watch = program.watch.as_ref();
        if watch.is_none_or(|watch| watch.notification != *notification) {
            return;
        }
        match event {
            ext_idle_notification_v1::Event::Idled => program.rules.unused(true),
            ext_idle_notification_v1::Event::Resumed => program.rules.unused(false),
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Program {
    fn event(
        _: &mut Program,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Program>,
    ) {
    }
}

delegate_noop!(Program: ignore WlSeat);
delegate_noop!(Program: ExtIdleNotifierV1);

fn ended(error: WaylandError) -> Result<(), String> {
    match error {
        WaylandError::Io(_) => Ok(()),
        WaylandError::Protocol(error) => Err(format!("lost Bach: {error}")),
    }
}

fn begins(
    wayland: &Connection,
    around: Surroundings,
) -> Result<(EventQueue<Program>, Program), String> {
    let (globals, queue) =
        registry_queue_init(wayland).map_err(|error| format!("Bach did not answer: {error}"))?;
    let handle = queue.handle();
    let missing = |_| {
        "nobody here tells when the computer is not used; Bach does so on real screens, not in a window"
            .to_string()
    };
    let now = Instant::now();
    let mut file = Followed::new(around.settings.clone(), power::read);
    let settings = *file.settings(&around.say);
    let program = Program {
        file,
        rules: Rules::new(settings, around.pace.minute),
        notifier: globals.bind(&handle, 1..=1, ()).map_err(missing)?,
        seat: globals.bind(&handle, 1..=1, ()).map_err(missing)?,
        handle,
        watch: None,
        looks_at: now,
        reads_power_at: now,
        slept: (around.slept)(),
        cleared: None,
        shown: None,
        no_notice: None,
        no_sleep: None,
        no_profile: None,
        no_light: None,
        no_limit: None,
        backlight: Backlight::default(),
        texts: Texts::of_the_power(&around.named),
        around,
    };
    Ok((queue, program))
}

pub fn serve(wayland: &Connection, around: Surroundings) -> Result<(), String> {
    let (mut queue, mut program) = begins(wayland, around)?;
    loop {
        match queue.dispatch_pending(&mut program) {
            Ok(_) => {}
            Err(DispatchError::Backend(error)) => return ended(error),
            Err(error) => return Err(format!("Bach said what cannot be read: {error}")),
        }
        let now = Instant::now();
        program.notices_a_sleep(now);
        program.looks(now);
        program.acts(now);
        let mut wanted = PollFlags::IN;
        match wayland.flush() {
            Ok(()) => {}
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {
                wanted |= PollFlags::OUT;
            }
            Err(error) => return ended(error),
        }
        let Some(read) = queue.prepare_read() else {
            continue;
        };
        let rest = match program.cleared {
            Some(_) => Duration::ZERO,
            None => program.looks_at.saturating_duration_since(Instant::now()),
        };
        let rest = Timespec::try_from(rest).ok();
        match poll(
            &mut [PollFd::from_borrowed_fd(read.connection_fd(), wanted)],
            rest.as_ref(),
        ) {
            Ok(_) | Err(Errno::INTR) => {}
            Err(error) => return Err(format!("cannot wait for Bach: {error}")),
        }
        match read.read() {
            Ok(_) => {}
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => return ended(error),
        }
    }
}
