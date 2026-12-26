use std::collections::BTreeMap;

use bach_config::autoname::Autoname;
use bach_wm_model::rules::like;

use crate::naming::{Room, Tenant};

fn icon(settings: &Autoname, window: &Tenant) -> String {
    let fits = |pattern: &Option<String>, text: &str| {
        pattern.as_ref().is_none_or(|pattern| like(pattern, text))
    };
    settings
        .icons
        .iter()
        .rev()
        .find(|icon| fits(&icon.app_id, &window.app_id) && fits(&icon.title, &window.title))
        .map_or(&settings.other, |icon| &icon.text)
        .replace("{app-id}", &window.app_id)
}

struct Shown {
    icon: String,
    focused: bool,
    fullscreen: bool,
}

pub fn name(settings: &Autoname, room: &Room) -> String {
    let number = room.number.to_string();
    let mut shown: Vec<Shown> = Vec::new();
    for window in &room.windows {
        let icon = icon(settings, window);
        if icon.is_empty() {
            continue;
        }
        let same = shown.iter_mut().find(|other| other.icon == icon);
        match same.filter(|_| settings.same_once) {
            Some(other) => {
                other.focused |= window.focused;
                other.fullscreen |= window.fullscreen;
            }
            None => shown.push(Shown {
                icon,
                focused: window.focused,
                fullscreen: window.fullscreen,
            }),
        }
    }
    if room.windows.is_empty() {
        return settings.empty.replace("{number}", &number);
    }
    let more = shown.len() > settings.most_icons;
    let mut icons: Vec<String> = shown
        .iter()
        .take(settings.most_icons)
        .map(|window| {
            let template = if window.fullscreen {
                &settings.fullscreen
            } else if window.focused {
                &settings.focused
            } else {
                &settings.window
            };
            template.replace("{icon}", &window.icon)
        })
        .collect();
    if more && !settings.more.is_empty() {
        icons.push(settings.more.clone());
    }
    settings
        .workspace
        .replace("{number}", &number)
        .replace("{icons}", &icons.join(&settings.separator))
}

pub fn names(settings: &Autoname, rooms: &[Room]) -> BTreeMap<u32, String> {
    let named = rooms.iter().map(|room| (room.number, name(settings, room)));
    named.collect()
}

#[cfg(test)]
mod tests {
    use bach_config::autoname::Icon;

    use super::*;

    fn tenant(app_id: &str) -> Tenant {
        Tenant {
            app_id: app_id.to_string(),
            title: format!("the title of {app_id}"),
            ..Tenant::default()
        }
    }

    fn room(app_ids: &[&str]) -> Room {
        Room {
            number: 3,
            focused: true,
            windows: app_ids.iter().map(|app_id| tenant(app_id)).collect(),
        }
    }

    fn icon(text: &str, app_id: Option<&str>, title: Option<&str>) -> Icon {
        Icon {
            text: text.to_string(),
            app_id: app_id.map(str::to_string),
            title: title.map(str::to_string),
        }
    }

    #[test]
    fn without_a_file_a_workspace_goes_by_its_number_and_its_apps() {
        let settings = Autoname::default();
        assert_eq!(name(&settings, &room(&[])), "3");
        assert_eq!(
            name(&settings, &room(&["kitty", "web", "kitty"])),
            "3 kitty web"
        );
        let mut full = room(&["kitty", "web"]);
        full.windows[1].fullscreen = true;
        assert_eq!(name(&settings, &full), "3 kitty [web]");
    }

    #[test]
    fn the_last_line_that_fits_gives_the_icon() {
        let settings = Autoname {
            icons: vec![
                icon("W", Some("web*"), None),
                icon("M", Some("web*"), Some("*mail*")),
                icon("", Some("quiet"), None),
            ],
            other: "?".to_string(),
            ..Autoname::default()
        };
        let mut windows = room(&["web1", "web2", "other", "quiet"]);
        windows.windows[1].title = "my mail".to_string();
        assert_eq!(name(&settings, &windows), "3 W M ?");
    }

    #[test]
    fn a_workspace_whose_windows_have_no_icon_is_not_an_empty_one() {
        let mut settings = Autoname {
            workspace: "busy {number}{icons}".to_string(),
            empty: "free {number}".to_string(),
            icons: vec![icon("", Some("quiet"), None)],
            ..Autoname::default()
        };
        assert_eq!(name(&settings, &room(&[])), "free 3");
        assert_eq!(name(&settings, &room(&["quiet"])), "busy 3");
        assert_eq!(name(&settings, &room(&[""])), "busy 3");
        settings.other = String::new();
        assert_eq!(name(&settings, &room(&["other"])), "busy 3");
    }

    #[test]
    fn the_same_icon_stands_once_with_the_mark_of_any_and_too_many_are_cut() {
        let mut settings = Autoname {
            focused: "<{icon}>".to_string(),
            most_icons: 2,
            separator: String::new(),
            ..Autoname::default()
        };
        let mut windows = room(&["a", "b", "a", "c"]);
        windows.windows[2].focused = true;
        assert_eq!(name(&settings, &windows), "3 <a>b…");
        settings.same_once = false;
        settings.most_icons = 4;
        assert_eq!(name(&settings, &windows), "3 ab<a>c");
    }
}
