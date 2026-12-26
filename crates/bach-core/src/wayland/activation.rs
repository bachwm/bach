use bach_model::WindowId;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::wayland::xdg_activation::{
    XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
};

use bach_model::Time;

use super::Server;
use super::wm::Ask;

pub(super) const TOKENS: usize = 64;
pub(super) const LASTS_MS: u64 = 10_000;

struct Issued {
    at: Time,
    trusted: bool,
}

impl Server {
    fn vouches(&self, data: &XdgActivationTokenData, now: Time) -> bool {
        let (Some(client), Some((serial, _))) = (&data.client_id, &data.serial) else {
            return false;
        };
        if self.locked() {
            return false;
        }
        let keyed = self
            .keyboard_focus()
            .and_then(|surface| surface.client())
            .is_some_and(|holder| holder.id() == *client);
        keyed
            && self.latest_press_of(client).is_some_and(|(pressed, at)| {
                pressed == *serial && now.0.saturating_sub(at.0) <= LASTS_MS
            })
    }

    pub(super) fn tokens_forget_the_press(&mut self) {
        self.presses_forgotten();
        self.activation.retain_tokens(|_, data| {
            data.user_data
                .get::<Issued>()
                .is_some_and(|issued| !issued.trusted)
        });
    }

    fn makes_room(&mut self, now: Time) {
        self.activation.retain_tokens(|_, data| !stale(data, now));
        while self.activation.tokens().count() >= TOKENS {
            let first = self
                .activation
                .tokens()
                .min_by_key(|(_, data)| {
                    let issued = data.user_data.get::<Issued>();
                    (
                        issued.is_some_and(|issued| issued.trusted),
                        issued.map_or(0, |issued| issued.at.0),
                    )
                })
                .map(|(token, _)| token.clone());
            match first {
                Some(token) => self.activation.remove_token(&token),
                None => break,
            };
        }
    }

    fn activates(&mut self, surface: &WlSurface, trusted: bool) {
        let Some(id) = self.shell.top(surface).map(|top| top.id) else {
            return;
        };
        self.wants_up(id, trusted);
    }

    pub(super) fn wants_up(&mut self, id: WindowId, trusted: bool) {
        if self.wm.in_control() {
            self.wm_window_asks(id, Ask::Activate(trusted));
        } else if trusted {
            self.brings_up(id);
        }
    }
}

fn stale(data: &XdgActivationTokenData, now: Time) -> bool {
    data.user_data
        .get::<Issued>()
        .is_none_or(|issued| now.0.saturating_sub(issued.at.0) > LASTS_MS)
}

impl XdgActivationHandler for Server {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.activation
    }

    fn token_created(&mut self, _token: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        let now = self.wm_now();
        let trusted = self.vouches(&data, now);
        data.user_data
            .insert_if_missing(|| Issued { at: now, trusted });
        self.makes_room(now);
        true
    }

    fn request_activation(
        &mut self,
        token: XdgActivationToken,
        data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        self.activation.remove_token(&token);
        let now = self.wm_now();
        let trusted = !self.locked()
            && !stale(&data, now)
            && data
                .user_data
                .get::<Issued>()
                .is_some_and(|issued| issued.trusted);
        self.activates(&surface, trusted);
    }
}
