use std::collections::HashMap;
use std::fmt::Display;
use std::time::Duration;

use bach_config::power::{PROFILES, Power, Profile};
use bach_locale::Texts;
use zbus::connection::Builder;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Variant};

use crate::rules::{Level, Why};

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const OWN_SESSION: &str = "/org/freedesktop/login1/session/auto";
const SESSION: &str = "org.freedesktop.login1.Session";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const SWITCHER: &str = "org.freedesktop.UPower.PowerProfiles";
const SWITCHER_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
const CHARGER: &str = "org.freedesktop.UPower";
const CHARGER_PATH: &str = "/org/freedesktop/UPower";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const MOST_DEVICES: usize = 64;
const LIMIT_DIFFERS: &str = "the charging limit is not as power.kdl says";
const NOTICES: &str = "org.freedesktop.Notifications";
const NOTICES_PATH: &str = "/org/freedesktop/Notifications";
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
const TOLD_WITHIN: Duration = Duration::from_secs(1);
const NORMAL: u8 = 1;
const CRITICAL: u8 = 2;
const AS_LONG_AS_USUAL: i32 = -1;
const UNTIL_CLOSED: i32 = 0;

#[derive(Default)]
pub struct Buses {
    pub system: Option<String>,
    pub session: Option<String>,
}

pub type Inhibitor = (String, String, String, String, u32, u32);

type Properties = HashMap<String, OwnedVariant>;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Profiles {
    pub now: Option<Profile>,
    pub offers: Vec<Profile>,
}

fn known(word: OwnedVariant) -> Option<Profile> {
    let word = String::try_from(word).ok()?;
    let mut profiles = PROFILES.into_iter();
    profiles.find_map(|(known, profile)| (known == word).then_some(profile))
}

#[derive(Debug, PartialEq, Eq)]
pub struct Limit {
    pub on: bool,
    pub at: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
struct Notice {
    title: String,
    text: String,
    urgency: u8,
    stays: i32,
}

fn notice(level: Level, percent: u8, settings: &Power, texts: &Texts) -> Notice {
    let at = |text, percent: u64| {
        let percent = format!("{percent}%");
        texts.with(text, [("percent", percent.into())])
    };
    let (title, text, urgency, stays) = match level {
        Level::Low => (
            at("battery-at", percent.into()),
            texts.text("charge-soon"),
            NORMAL,
            AS_LONG_AS_USUAL,
        ),
        Level::VeryLow => (
            at("battery-at", percent.into()),
            match settings.sleeps_at {
                0 => texts.text("charge-now"),
                sleeps => at("charge-now-or-sleep", sleeps),
            },
            CRITICAL,
            UNTIL_CLOSED,
        ),
        Level::Last => (
            at("last-minute", percent.into()),
            texts.text("stays-awake"),
            CRITICAL,
            UNTIL_CLOSED,
        ),
    };
    Notice {
        title,
        text,
        urgency,
        stays,
    }
}

fn keeps_awake(inhibitors: &[Inhibitor]) -> Option<String> {
    inhibitors.iter().find_map(|(what, who, why, mode, _, _)| {
        let sleep = what
            .split(':')
            .any(|what| what == "sleep" || what == "idle");
        (sleep && mode.starts_with("block")).then(|| format!("{who} keeps it awake: {why}"))
    })
}

async fn connected(address: Option<&str>, own: Builder<'_>) -> zbus::Result<Connection> {
    answering(ANSWER_WITHIN, address, own).await
}

async fn answering(
    within: Duration,
    address: Option<&str>,
    own: Builder<'_>,
) -> zbus::Result<Connection> {
    address
        .map_or(own, Builder::address)
        .method_timeout(within)
        .build()
        .await
}

fn because<E: Display>(what: &'static str) -> impl Fn(E) -> String {
    move |error| format!("{what}: {error}")
}

pub struct Cleared(Connection);

impl Cleared {
    pub fn sleeps(self) -> Result<(), String> {
        zbus::block_on(self.0.call_method(
            Some(LOGIND),
            LOGIND_PATH,
            Some(MANAGER),
            "Suspend",
            &(false,),
        ))
        .map(drop)
        .map_err(because("logind did not let the computer sleep"))
    }
}

impl Buses {
    pub fn asks_about_sleep(&self) -> Result<(String, Vec<Inhibitor>), String> {
        zbus::block_on(async {
            let bus = connected(self.system.as_deref(), Builder::system())
                .await
                .map_err(because("cannot connect to the system bus"))?;
            let can = bus
                .call_method(Some(LOGIND), LOGIND_PATH, Some(MANAGER), "CanSuspend", &())
                .await
                .and_then(|reply| reply.body().deserialize())
                .map_err(because("logind did not say whether the computer can sleep"))?;
            Ok((can, inhibitors(&bus).await?))
        })
    }

    pub fn profiles(&self) -> Profiles {
        let all = zbus::block_on(async {
            let system = self.system.as_deref();
            let bus = answering(TOLD_WITHIN, system, Builder::system()).await?;
            bus.call_method(
                Some(SWITCHER),
                SWITCHER_PATH,
                Some(PROPERTIES),
                "GetAll",
                &(SWITCHER,),
            )
            .await?
            .body()
            .deserialize::<Properties>()
        });
        let mut all = all.unwrap_or_default();
        let offers = all.remove("Profiles").map(Vec::<Properties>::try_from);
        let offers = offers.and_then(Result::ok).unwrap_or_default().into_iter();
        Profiles {
            now: all.remove("ActiveProfile").and_then(known),
            offers: offers
                .filter_map(|mut one| known(one.remove("Profile")?))
                .collect(),
        }
    }

    pub fn takes(&self, profile: Profile) -> Result<(), String> {
        zbus::block_on(async {
            let bus = connected(self.system.as_deref(), Builder::system()).await?;
            bus.call_method(
                Some(SWITCHER),
                SWITCHER_PATH,
                Some(PROPERTIES),
                "Set",
                &(SWITCHER, "ActiveProfile", Variant::from(profile.word())),
            )
            .await
        })
        .map(drop)
        .map_err(because("the power profile stays as it is"))
    }

    pub fn sets_light(&self, name: &str, to: u32) -> Result<(), String> {
        zbus::block_on(async {
            let bus = connected(self.system.as_deref(), Builder::system()).await?;
            bus.call_method(
                Some(LOGIND),
                OWN_SESSION,
                Some(SESSION),
                "SetBrightness",
                &("backlight", name, to),
            )
            .await
        })
        .map(drop)
        .map_err(because("the screen keeps its brightness"))
    }

    pub fn limit(&self) -> Result<Option<Limit>, String> {
        let batteries = zbus::block_on(async {
            let system = self.system.as_deref();
            let bus = answering(TOLD_WITHIN, system, Builder::system()).await?;
            can_be_limited(&bus).await
        });
        let batteries = batteries.map_err(because("UPower does not answer"))?;
        let limits = batteries.into_iter().map(|(_, limit)| limit);
        Ok(limits.reduce(|all, next| Limit {
            on: all.on && next.on,
            at: all.at.filter(|at| next.at == Some(*at)),
        }))
    }

    pub fn limits(&self, on: bool) -> Result<(), String> {
        let batteries = zbus::block_on(async {
            let bus = connected(self.system.as_deref(), Builder::system()).await?;
            let batteries = can_be_limited(&bus).await?;
            let mut all = Ok(batteries.len());
            for (battery, _) in batteries.iter().filter(|(_, limit)| limit.on != on) {
                let how = "EnableChargeThreshold";
                let asked = bus
                    .call_method(Some(CHARGER), battery, Some(DEVICE), how, &(on,))
                    .await;
                all = asked.and(all);
            }
            all
        });
        match batteries.map_err(because(LIMIT_DIFFERS))? {
            0 if on => Err(format!("{LIMIT_DIFFERS}: UPower cannot change it here")),
            _ => Ok(()),
        }
    }

    pub fn may_sleep(&self, why: Why) -> Result<Cleared, String> {
        zbus::block_on(async {
            let bus = connected(self.system.as_deref(), Builder::system())
                .await
                .map_err(because("cannot connect to the system bus"))?;
            if why == Why::Unused {
                nobody_minds(&bus).await?;
            }
            Ok(Cleared(bus))
        })
    }

    pub fn warns(
        &self,
        (level, percent): (Level, u8),
        settings: &Power,
        texts: &Texts,
        replaces: Option<u32>,
    ) -> Result<u32, String> {
        let notice = notice(level, percent, settings, texts);
        let hints = HashMap::from([("urgency", Variant::from(notice.urgency))]);
        let actions: [&str; 0] = [];
        zbus::block_on(async {
            let bus = connected(self.session.as_deref(), Builder::session())
                .await
                .map_err(because("cannot connect to the session bus"))?;
            bus.call_method(
                Some(NOTICES),
                NOTICES_PATH,
                Some(NOTICES),
                "Notify",
                &(
                    "Bach",
                    replaces.unwrap_or(0),
                    "battery-caution",
                    notice.title,
                    notice.text,
                    &actions[..],
                    hints,
                    notice.stays,
                ),
            )
            .await
            .and_then(|reply| reply.body().deserialize::<u32>())
            .map_err(because("no program shows notifications"))
        })
    }

    pub fn takes_back(&self, shown: u32) -> Result<(), String> {
        zbus::block_on(async {
            let bus = connected(self.session.as_deref(), Builder::session())
                .await
                .map_err(because("cannot connect to the session bus"))?;
            bus.call_method(
                Some(NOTICES),
                NOTICES_PATH,
                Some(NOTICES),
                "CloseNotification",
                &(shown,),
            )
            .await
            .map(drop)
            .map_err(because("the notification stays"))
        })
    }
}

async fn can_be_limited(bus: &Connection) -> zbus::Result<Vec<(OwnedObjectPath, Limit)>> {
    let devices = bus
        .call_method(
            Some(CHARGER),
            CHARGER_PATH,
            Some(CHARGER),
            "EnumerateDevices",
            &(),
        )
        .await?;
    let devices: Vec<OwnedObjectPath> = devices.body().deserialize()?;
    let mut batteries = Vec::new();
    for device in devices.into_iter().take(MOST_DEVICES) {
        let about = bus
            .call_method(
                Some(CHARGER),
                &device,
                Some(PROPERTIES),
                "GetAll",
                &(DEVICE,),
            )
            .await?;
        let mut about: Properties = about.body().deserialize()?;
        let mut is = |name| {
            let is = about.remove(name).map(bool::try_from);
            is.is_some_and(|is| is == Ok(true))
        };
        if is("PowerSupply") && is("ChargeThresholdSupported") {
            let on = is("ChargeThresholdEnabled");
            let at = about.remove("ChargeEndThreshold").map(u32::try_from);
            let at = at.and_then(Result::ok).filter(|at| (1..100).contains(at));
            batteries.push((device, Limit { on, at }));
        }
    }
    Ok(batteries)
}

async fn inhibitors(bus: &Connection) -> Result<Vec<Inhibitor>, String> {
    bus.call_method(
        Some(LOGIND),
        LOGIND_PATH,
        Some(MANAGER),
        "ListInhibitors",
        &(),
    )
    .await
    .and_then(|reply| reply.body().deserialize())
    .map_err(because("logind did not say who keeps the computer awake"))
}

async fn nobody_minds(bus: &Connection) -> Result<(), String> {
    if let Some(who) = keeps_awake(&inhibitors(bus).await?) {
        return Err(who);
    }
    let active = bus
        .call_method(
            Some(LOGIND),
            OWN_SESSION,
            Some(PROPERTIES),
            "Get",
            &(SESSION, "Active"),
        )
        .await
        .and_then(|reply| reply.body().deserialize::<OwnedVariant>())
        .and_then(bool::try_from)
        .map_err(because(
            "logind did not say whether this session is in front",
        ))?;
    if active {
        Ok(())
    } else {
        Err("another session is in front, so the computer stays awake".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(what: &str, mode: &str) -> Inhibitor {
        let word = str::to_string;
        (
            word(what),
            word("pacman"),
            word("updating"),
            word(mode),
            1000,
            42,
        )
    }

    #[test]
    fn only_who_blocks_sleep_or_idling_keeps_the_computer_awake() {
        for (what, mode) in [("sleep", "block"), ("shutdown:idle", "block-weak")] {
            assert_eq!(
                keeps_awake(&[held("shutdown", "block"), held(what, mode)]).unwrap(),
                "pacman keeps it awake: updating"
            );
        }
        assert_eq!(
            keeps_awake(&[held("sleep", "delay"), held("handle-lid-switch", "block")]),
            None
        );
    }

    #[test]
    fn each_warning_says_what_to_do_and_what_comes() {
        let settings = Power::default();
        let english = Texts::of_the_power(|_| None);
        let low = notice(Level::Low, 15, &settings, &english);
        assert_eq!((low.urgency, low.stays), (NORMAL, AS_LONG_AS_USUAL));
        let very_low = notice(Level::VeryLow, 5, &settings, &english);
        assert_eq!(
            very_low.text,
            "Plug in the charger now. At 3% the computer goes to sleep."
        );
        assert_eq!((very_low.urgency, very_low.stays), (CRITICAL, UNTIL_CLOSED));
        let never = Power {
            sleeps_at: 0,
            ..settings
        };
        assert_eq!(
            notice(Level::VeryLow, 5, &never, &english).text,
            "Plug in the charger now."
        );
        assert_eq!(
            notice(Level::Last, 3, &settings, &english).title,
            "Battery at 3%: going to sleep in one minute"
        );
    }

    #[test]
    fn a_warning_is_in_the_language_of_the_session() {
        let russian = Texts::of_the_power(|_| Some("ru_RU.UTF-8".into()));
        let settings = Power::default();
        let warned = notice(Level::VeryLow, 5, &settings, &russian);
        assert_eq!(warned.title, "Заряд батареи 5%");
        assert_eq!(
            warned.text,
            "Подключите зарядку сейчас. При 3% компьютер уснёт."
        );
        let hebrew = Texts::of_the_power(|_| Some("he_IL.UTF-8".into()));
        let warned = notice(Level::VeryLow, 5, &settings, &hebrew);
        assert_eq!(warned.title, "\u{200f}סוללה: \u{2068}5%\u{2069}");
        assert!(warned.text.contains("ב־\u{2068}3%\u{2069} "));
    }
}
