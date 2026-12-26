use std::collections::BTreeMap;
use std::time::Instant;

use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{LoopHandle, RegistrationToken};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Alarm {
    Wake,
    Look,
    GiveBack,
    LettingGo,
    Programs,
    Falls,
}

pub struct Alarms<S: 'static> {
    handle: LoopHandle<'static, S>,
    of: fn(&mut S) -> &mut Alarms<S>,
    set: BTreeMap<Alarm, (Instant, RegistrationToken)>,
}

impl<S> Alarms<S> {
    pub fn new(handle: LoopHandle<'static, S>, of: fn(&mut S) -> &mut Alarms<S>) -> Self {
        Self {
            handle,
            of,
            set: BTreeMap::new(),
        }
    }

    pub fn at(&self, alarm: Alarm) -> Option<Instant> {
        self.set.get(&alarm).map(|(at, _)| *at)
    }

    pub fn rings(
        &mut self,
        alarm: Alarm,
        at: Option<Instant>,
        then: fn(&mut S),
    ) -> Result<(), String> {
        if self.at(alarm) == at {
            return Ok(());
        }
        self.silences(alarm);
        let Some(at) = at else {
            return Ok(());
        };
        let of = self.of;
        let token = self
            .handle
            .insert_source(Timer::from_deadline(at), move |_, (), state| {
                of(state).set.remove(&alarm);
                then(state);
                TimeoutAction::Drop
            })
            .map_err(|e| e.to_string())?;
        self.set.insert(alarm, (at, token));
        Ok(())
    }

    pub fn silences(&mut self, alarm: Alarm) {
        if let Some((_, token)) = self.set.remove(&alarm) {
            self.handle.remove(token);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use smithay::reexports::calloop::EventLoop;

    use super::*;

    struct Heard {
        alarms: Alarms<Heard>,
        rang: Vec<&'static str>,
    }

    #[test]
    fn an_alarm_rings_once_at_the_time_that_was_set_last_unless_it_is_silenced() {
        let mut main = EventLoop::<Heard>::try_new().unwrap();
        let mut heard = Heard {
            alarms: Alarms::new(main.handle(), |heard| &mut heard.alarms),
            rang: Vec::new(),
        };
        let now = Instant::now();
        let hour = now + Duration::from_secs(3600);
        let alarms = &mut heard.alarms;
        alarms
            .rings(Alarm::Wake, Some(now), |heard| heard.rang.push("too early"))
            .unwrap();
        let later = now + Duration::from_nanos(1);
        alarms
            .rings(Alarm::Wake, Some(later), |heard| {
                assert_eq!(heard.alarms.at(Alarm::Wake), None);
                heard.rang.push("wake");
            })
            .unwrap();
        alarms
            .rings(Alarm::Look, Some(now), |heard| heard.rang.push("look"))
            .unwrap();
        alarms.silences(Alarm::Look);
        alarms.rings(Alarm::Falls, Some(hour), |_| ()).unwrap();
        alarms.rings(Alarm::Falls, None, |_| ()).unwrap();
        for _ in 0..3 {
            main.dispatch(Duration::from_millis(5), &mut heard).unwrap();
        }
        assert_eq!(heard.rang, ["wake"]);
        assert_eq!(heard.alarms.at(Alarm::Falls), None);
    }
}
