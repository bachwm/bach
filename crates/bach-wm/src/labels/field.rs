use std::os::fd::OwnedFd;
use std::sync::Arc;

use bach_keys::{Keys, Pressed};
use bach_locale::Texts;
use bach_wm_model::OutputId;
use bach_wm_model::finding::{Finding, Typed};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
    Layer, ZwlrLayerShellV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

use super::drawing::{FIELD_AT, FIELD_SIZE};
use super::painter::{Life, Sheet, Wanted};
use super::{ONE, Tag};
use crate::shell::Shell;

const NAMESPACE: &str = "bach-wm-find";
const MOST_TYPED: usize = 64;

#[derive(Default)]
pub struct Field {
    pub shell: Option<ZwlrLayerShellV1>,
    pub seat: Option<WlSeat>,
    has_keyboard: bool,
    keyboard: Option<WlKeyboard>,
    keys: Option<Keys>,
    typed: Vec<Typed>,
    panel: Option<Panel>,
    closed_on: Option<OutputId>,
    leftwards: Option<bool>,
}

struct Panel {
    panel: ZwlrLayerSurfaceV1,
    surface: WlSurface,
    fitted: Option<(WpViewport, WpFractionalScaleV1)>,
    scale: u32,
    drawable: bool,
    on: OutputId,
    text: Text,
    life: Arc<Life>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub typed: String,
    pub keys: String,
    pub found: Option<usize>,
}

pub type Fits = Option<(WpViewport, WpFractionalScaleV1)>;

impl Field {
    pub fn follow(
        &mut self,
        finding: Option<Finding>,
        compositor: &WlCompositor,
        scale: Option<u32>,
        handle: &QueueHandle<Shell>,
        fits: impl FnOnce(&WlSurface) -> Fits,
    ) -> bool {
        let Some(finding) = finding else {
            self.closed_on = None;
            self.typed.clear();
            return self.goes();
        };
        let Finding {
            on,
            text: typed,
            keys,
            found,
        } = finding;
        let text = Text { typed, keys, found };
        if self.panel.as_ref().is_some_and(|panel| panel.on != on) {
            self.goes();
        }
        if let Some(panel) = &mut self.panel {
            let changed = panel.text != text;
            panel.text = text;
            return changed && panel.drawable;
        }
        if self.closed_on == Some(on) {
            return false;
        }
        self.closed_on = None;
        self.hears(handle);
        let Some(shell) = &self.shell else {
            return false;
        };
        let surface = compositor.create_surface(handle, ());
        let fitted = fits(&surface);
        let layer = Layer::Overlay;
        let name = NAMESPACE.to_string();
        let panel = shell.get_layer_surface(&surface, None, layer, name, handle, ());
        let (side, top) = FIELD_AT;
        let (width, height) = FIELD_SIZE;
        panel.set_size(width, height);
        let leftwards = *self.leftwards.get_or_insert_with(|| {
            Texts::of_the_overview(|name| std::env::var_os(name)).run_leftwards()
        });
        if leftwards {
            panel.set_anchor(Anchor::Top | Anchor::Right);
            panel.set_margin(top, side, 0, 0);
        } else {
            panel.set_anchor(Anchor::Top | Anchor::Left);
            panel.set_margin(top, 0, 0, side);
        }
        panel.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        let nowhere = compositor.create_region(handle, ());
        surface.set_input_region(Some(&nowhere));
        nowhere.destroy();
        surface.commit();
        self.panel = Some(Panel {
            panel,
            surface,
            scale: scale.filter(|_| fitted.is_some()).unwrap_or(ONE),
            fitted,
            drawable: false,
            on,
            text,
            life: Arc::default(),
        });
        false
    }

    fn goes(&mut self) -> bool {
        let Some(panel) = self.panel.take() else {
            return false;
        };
        panel.life.ends(|| {
            panel.panel.destroy();
            if let Some((viewport, fraction)) = panel.fitted {
                viewport.destroy();
                fraction.destroy();
            }
            panel.surface.destroy();
        });
        true
    }

    fn hears(&mut self, handle: &QueueHandle<Shell>) {
        let seat = self.seat.as_ref().filter(|_| self.has_keyboard);
        if let Some(seat) = seat
            && self.keyboard.is_none()
        {
            self.keyboard = Some(seat.get_keyboard(handle, ()));
        }
    }

    pub fn scaled(&mut self, scale: u32) -> bool {
        let Some(panel) = &mut self.panel else {
            return false;
        };
        let changed = panel.scale != scale;
        panel.scale = scale;
        changed && panel.drawable
    }

    pub fn wanted(&self) -> Option<Wanted> {
        let panel = self.panel.as_ref().filter(|panel| panel.drawable)?;
        Some(Wanted {
            sheet: Sheet {
                life: Arc::clone(&panel.life),
                surface: panel.surface.clone(),
                viewport: panel.fitted.as_ref().map(|(viewport, _)| viewport.clone()),
            },
            tag: Tag::Field(panel.text.clone()),
            scale: panel.scale,
        })
    }

    pub fn typed(&mut self) -> Vec<Typed> {
        std::mem::take(&mut self.typed)
    }

    pub fn starts_anew(&mut self) {
        if let Some(keys) = &mut self.keys {
            keys.starts_anew();
        }
    }

    fn reads(&mut self, keymap: &OwnedFd, size: u32) {
        let keymap = bach_keys::handed(keymap, size);
        let locale = bach_keys::locale(|name| std::env::var_os(name));
        self.keys = keymap.and_then(|keymap| Keys::read(keymap, &locale));
    }

    fn pressed(&mut self, code: u32) -> bool {
        let Self { keys, typed, .. } = self;
        let Some(keys) = keys.as_mut().filter(|_| typed.len() < MOST_TYPED) else {
            return false;
        };
        let before = typed.len();
        let mut letters = Vec::new();
        match keys.pressed(code, |letter| letters.push(letter)) {
            Pressed::Backspace => typed.push(Typed::Backspace),
            Pressed::Letters => {
                let foreign = matches!(letters.as_slice(), [one] if is_foreign(*one));
                let latin = keys.latin(code).filter(|_| foreign);
                let letters = letters.into_iter().take(MOST_TYPED - before);
                typed.extend(letters.map(|typed| Typed::Letter { typed, latin }));
            }
            Pressed::Enter | Pressed::Escape | Pressed::Nothing => {}
        }
        typed.len() > before
    }
}

fn is_foreign(letter: char) -> bool {
    let latin = matches!(letter, '\0'..='\u{24f}' | '\u{1e00}'..='\u{1eff}');
    letter.is_alphabetic() && !latin
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for Shell {
    fn event(
        shell: &mut Self,
        proxy: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let field = &mut shell.labels.field;
        let panel = field.panel.as_mut();
        let Some(panel) = panel.filter(|panel| panel.panel == *proxy) else {
            return;
        };
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                proxy.ack_configure(serial);
                panel.drawable = true;
                shell.labels.paints();
            }
            zwlr_layer_surface_v1::Event::Closed => {
                field.closed_on = Some(panel.on);
                field.goes();
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for Shell {
    fn event(
        shell: &mut Self,
        _: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        {
            let field = &mut shell.labels.field;
            field.has_keyboard = has.contains(wl_seat::Capability::Keyboard);
            if !field.has_keyboard {
                if let Some(keyboard) = field.keyboard.take() {
                    keyboard.release();
                }
                field.keys = None;
            } else if field.panel.is_some() {
                field.hears(handle);
            }
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Shell {
    fn event(
        shell: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let field = &mut shell.labels.field;
        match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } => field.reads(&fd, size),
            wl_keyboard::Event::Keymap { .. } => field.keys = None,
            wl_keyboard::Event::Enter { .. } | wl_keyboard::Event::Leave { .. } => {
                field.starts_anew();
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(keys) = &mut field.keys {
                    keys.stand([mods_depressed, mods_latched, mods_locked, group]);
                }
            }
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(wl_keyboard::KeyState::Pressed),
                ..
            } => {
                if field.pressed(key)
                    && let Some(manager) = &shell.manager
                {
                    manager.manage_dirty();
                }
            }
            _ => {}
        }
    }
}

delegate_noop!(Shell: ignore ZwlrLayerShellV1);
delegate_noop!(Shell: ignore WlRegion);

#[cfg(test)]
mod tests {
    use bach_keys::trying::{self, KEY_A, KEY_BACKSPACE, KEY_E, KEY_ENTER, KEY_QUOTE};

    use super::*;

    #[test]
    fn what_is_typed_waits_with_the_latin_letters_of_its_keys_until_it_is_asked_for() {
        let mut field = Field {
            keys: trying::keys("ru,us", ",", ""),
            ..Field::default()
        };
        assert!(field.pressed(KEY_A));
        assert!(!field.pressed(KEY_ENTER));
        assert!(field.pressed(KEY_BACKSPACE));
        field.keys.as_mut().unwrap().stand([0, 0, 0, 1]);
        assert!(field.pressed(KEY_E));
        let letter = |typed, latin| Typed::Letter { typed, latin };
        let typed = [letter('ф', Some('a')), Typed::Backspace, letter('e', None)];
        assert_eq!(field.typed(), typed);
        assert_eq!(field.typed(), []);
        for _ in 0..MOST_TYPED {
            assert!(field.pressed(KEY_E));
        }
        assert!(!field.pressed(KEY_E));
    }

    fn with_dead_keys() -> Field {
        Field {
            keys: trying::keys("us", "intl", ""),
            ..Field::default()
        }
    }

    fn text(field: &mut Field) -> String {
        let typed = field.typed().into_iter();
        let letters = typed.filter_map(|typed| match typed {
            Typed::Letter { typed, .. } => Some(typed),
            Typed::Backspace => None,
        });
        letters.collect()
    }

    #[test]
    fn only_letters_of_another_alphabet_bring_the_latin_ones_along() {
        for letter in ['ф', 'ю', 'ש', 'λ'] {
            assert!(is_foreign(letter), "{letter}");
        }
        for letter in ['e', 'é', 'ß', 'ő', 'ế', '+', '€', '№'] {
            assert!(!is_foreign(letter), "{letter}");
        }
    }

    #[test]
    fn a_sign_of_a_layout_with_latin_letters_stands_only_for_itself() {
        const EQUALS: u32 = 13;
        const SHIFT: u32 = 1;
        let mut field = with_dead_keys();
        field.keys.as_mut().unwrap().stand([SHIFT, 0, 0, 0]);
        assert!(field.pressed(EQUALS));
        let plus = Typed::Letter {
            typed: '+',
            latin: None,
        };
        assert_eq!(field.typed(), [plus]);
    }

    #[test]
    fn an_accent_waits_for_its_letter_unless_a_bound_key_comes_between() {
        let mut field = with_dead_keys();
        assert!(!field.pressed(KEY_QUOTE));
        assert!(field.pressed(KEY_E));
        let accented = Typed::Letter {
            typed: 'é',
            latin: None,
        };
        assert_eq!(field.typed(), [accented]);
        assert!(!field.pressed(KEY_QUOTE));
        field.starts_anew();
        assert!(field.pressed(KEY_E));
        assert_eq!(text(&mut field), "e");
    }

    #[test]
    fn letters_that_come_together_do_not_go_over_the_limit() {
        let mut field = with_dead_keys();
        for _ in 1..MOST_TYPED {
            assert!(field.pressed(KEY_E));
        }
        assert!(!field.pressed(KEY_QUOTE));
        assert!(field.pressed(KEY_A));
        assert_eq!(field.typed().len(), MOST_TYPED);
        assert!(!field.pressed(KEY_QUOTE));
        assert!(field.pressed(KEY_A));
        assert_eq!(text(&mut field), "a\u{301}");
    }
}
