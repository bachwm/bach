use std::collections::BTreeMap;

use crate::{MAX_WORKSPACE, Wm};

pub const NAME_MOST: usize = 64;

pub fn cleaned(text: &str) -> Option<String> {
    let mut name = String::new();
    for letter in text.trim().chars().filter(|letter| !letter.is_control()) {
        if name.len().saturating_add(letter.len_utf8()) > NAME_MOST {
            break;
        }
        name.push(letter);
    }
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_string())
}

impl Wm {
    pub(crate) fn name_by_hand(&mut self, text: &str) {
        let number = self.in_view();
        if let Some(workspace) = number.and_then(|number| self.workspaces.get_mut(&number)) {
            workspace.by_hand_named = cleaned(text);
        }
    }

    pub fn names_given(&mut self, names: &BTreeMap<u32, String>) {
        self.names = names
            .iter()
            .filter(|(number, _)| (1..=MAX_WORKSPACE).contains(*number))
            .filter_map(|(number, name)| Some((*number, cleaned(name)?)))
            .collect();
    }

    pub(crate) fn name_of(&self, number: u32) -> Option<&str> {
        self.workspaces
            .get(&number)
            .and_then(|workspace| workspace.by_hand_named.as_ref())
            .or_else(|| self.names.get(&number))
            .map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Action;
    use crate::{OutputId, Settings, WindowId};

    fn wm() -> Wm {
        let mut wm = Wm::new(Settings::i3(vec!["kitty".to_string()]));
        wm.output_added(OutputId(1));
        wm.output_dimensions(OutputId(1), 1000, 800);
        wm.window_opened(WindowId(1));
        wm.window_identified(WindowId(1), 11);
        shown(&mut wm);
        wm
    }

    fn shown(wm: &mut Wm) -> Vec<String> {
        wm.manage();
        let views = wm.render().workspaces;
        assert_eq!(wm.broken(), None);
        views.into_iter().map(|view| view.name).collect()
    }

    fn by_hand(wm: &mut Wm, name: &str) {
        wm.act(Action::NameWorkspace(name.to_string()));
    }

    fn given(wm: &mut Wm, names: &[(u32, &str)]) {
        let names = names
            .iter()
            .map(|(number, name)| (*number, name.to_string()));
        wm.names_given(&names.collect());
    }

    #[test]
    fn a_workspace_goes_by_its_number_until_it_gets_a_name() {
        let mut wm = wm();
        assert_eq!(shown(&mut wm), ["1"]);
        given(
            &mut wm,
            &[(1, "1 web"), (7, "nobody"), (0, "x"), (300, "x")],
        );
        assert_eq!(shown(&mut wm), ["1 web"]);
        given(&mut wm, &[]);
        assert_eq!(shown(&mut wm), ["1"]);
    }

    #[test]
    fn a_name_set_by_hand_wins_until_it_is_taken_back() {
        let mut wm = wm();
        given(&mut wm, &[(1, "1 web")]);
        by_hand(&mut wm, "mail");
        assert_eq!(shown(&mut wm), ["mail"]);
        assert_eq!(wm.state().workspaces[0].name.as_deref(), Some("mail"));
        by_hand(&mut wm, "");
        assert_eq!(shown(&mut wm), ["1 web"]);
    }

    #[test]
    fn a_name_that_bach_would_refuse_is_cut() {
        assert_eq!(cleaned("  a\n\tb  "), Some("ab".to_string()));
        assert_eq!(cleaned(" \n "), None);
        let long = "é".repeat(40);
        assert_eq!(cleaned(&long), Some("é".repeat(32)));
        assert_eq!(
            cleaned(&format!("a{long}")),
            Some(format!("a{}", "é".repeat(31)))
        );
    }

    #[test]
    fn a_restart_keeps_the_names_set_by_hand() {
        let mut before = wm();
        by_hand(&mut before, "mail  and more");
        shown(&mut before);
        let mut after = Wm::new(Settings::i3(vec!["kitty".to_string()]));
        after.output_added(OutputId(1));
        after.output_dimensions(OutputId(1), 1000, 800);
        after.window_opened(WindowId(1));
        after.window_identified(WindowId(1), 11);
        after.note_read(&before.note());
        assert_eq!(shown(&mut after), ["mail  and more"]);
    }
}
