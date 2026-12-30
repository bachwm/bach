use bach_model::DeviceId;
use smithay::input::pointer::{
    GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent, GesturePinchEndEvent,
    GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent, GestureSwipeUpdateEvent,
};
use smithay::utils::SERIAL_COUNTER;

use super::Server;
use super::seat::Spot;
use super::wm::Held;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Swipe,
    Pinch,
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    pub by: (f64, f64),
    pub scale: f64,
    pub turn: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Touched {
    Begins { fingers: u32 },
    Moves(Spread),
    Ends { cancelled: bool },
}

impl Spread {
    pub(super) fn straight(by: (f64, f64)) -> Spread {
        Spread {
            by,
            scale: 1.0,
            turn: 0.0,
        }
    }
}

impl Touched {
    pub(super) fn merge(&mut self, next: &Touched) -> bool {
        let (Touched::Moves(all), Touched::Moves(next)) = (self, next) else {
            return false;
        };
        *all = Spread {
            by: (all.by.0 + next.by.0, all.by.1 + next.by.1),
            scale: next.scale,
            turn: all.turn + next.turn,
        };
        true
    }
}

impl Server {
    pub fn gesture_began(&mut self, device: DeviceId, what: Gesture, fingers: u32) {
        self.touchpad_begins_anew(device, self.input_time().micros() / 1000);
        self.hold(Held::Gesture(device, what, Touched::Begins { fingers }));
    }

    pub fn gesture_moved(&mut self, device: DeviceId, what: Gesture, spread: Spread) {
        self.hold(Held::Gesture(device, what, Touched::Moves(spread)));
    }

    pub fn gesture_ended(&mut self, device: DeviceId, what: Gesture, cancelled: bool) {
        self.hold(Held::Gesture(device, what, Touched::Ends { cancelled }));
    }

    pub(super) fn gesture_now(&mut self, device: DeviceId, what: Gesture, touched: Touched) {
        match touched {
            Touched::Begins { fingers } => {
                self.gesture_gone(device);
                let heard = self.heard_beside_the_pen(Some(device));
                self.aim();
                if heard && self.hands.touching.is_none() && self.apps_hear_gestures() {
                    self.hands.touching = Some((device, what));
                    self.gesture_begins(what, fingers);
                }
            }
            Touched::Moves(spread) if self.hands.touching == Some((device, what)) => {
                self.gesture_moves(what, spread);
            }
            Touched::Ends { cancelled } if self.hands.touching == Some((device, what)) => {
                self.gesture_ends(cancelled);
            }
            Touched::Moves(_) | Touched::Ends { .. } => {}
        }
    }

    pub(super) fn gesture_gone(&mut self, device: DeviceId) {
        if self.hands.touching.is_some_and(|(on, _)| on == device) {
            self.gesture_ends(true);
        }
    }

    fn apps_hear_gestures(&self) -> bool {
        self.hands.aimed.is_some()
            && !self.locked()
            && !self.wm.dragging()
            && !self.hands.input.is_carrying()
    }

    fn gesture_begins(&mut self, what: Gesture, fingers: u32) {
        let pointer = self.hands.pointer.clone();
        let (serial, time) = (SERIAL_COUNTER.next_serial(), self.input_time());
        match what {
            Gesture::Swipe => {
                let event = GestureSwipeBeginEvent {
                    serial,
                    time,
                    fingers,
                };
                pointer.gesture_swipe_begin(self, &event);
            }
            Gesture::Pinch => {
                let event = GesturePinchBeginEvent {
                    serial,
                    time,
                    fingers,
                };
                pointer.gesture_pinch_begin(self, &event);
            }
            Gesture::Hold => {
                let event = GestureHoldBeginEvent {
                    serial,
                    time,
                    fingers,
                };
                pointer.gesture_hold_begin(self, &event);
            }
        }
    }

    fn gesture_moves(&mut self, what: Gesture, spread: Spread) {
        let pointer = self.hands.pointer.clone();
        let time = self.input_time();
        let delta = Spot::from(spread.by);
        match what {
            Gesture::Swipe => {
                pointer.gesture_swipe_update(self, &GestureSwipeUpdateEvent { time, delta });
            }
            Gesture::Pinch => {
                let event = GesturePinchUpdateEvent {
                    time,
                    delta,
                    scale: spread.scale,
                    rotation: spread.turn,
                };
                pointer.gesture_pinch_update(self, &event);
            }
            Gesture::Hold => {}
        }
    }

    pub(super) fn gesture_ends(&mut self, cancelled: bool) {
        let Some((_, what)) = self.hands.touching.take() else {
            return;
        };
        let pointer = self.hands.pointer.clone();
        let (serial, time) = (SERIAL_COUNTER.next_serial(), self.input_time());
        match what {
            Gesture::Swipe => {
                let event = GestureSwipeEndEvent {
                    serial,
                    time,
                    cancelled,
                };
                pointer.gesture_swipe_end(self, &event);
            }
            Gesture::Pinch => {
                let event = GesturePinchEndEvent {
                    serial,
                    time,
                    cancelled,
                };
                pointer.gesture_pinch_end(self, &event);
            }
            Gesture::Hold => {
                let event = GestureHoldEndEvent {
                    serial,
                    time,
                    cancelled,
                };
                pointer.gesture_hold_end(self, &event);
            }
        }
    }
}
