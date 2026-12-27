use super::*;
use crate::templates::{all_on, says, shows};

const WM: &str = include_str!("../../../../share/bach/templates/wm.kdl");

fn either<const N: usize>(blocks: impl IntoIterator<Item = [bool; N]>) -> [bool; N] {
    blocks.into_iter().fold([false; N], |seen, here| {
        std::array::from_fn(|at| seen[at] || here[at])
    })
}

fn shows_border(border: BorderSetting) {
    let BorderSetting {
        width,
        focused: _,
        focused_to: _,
        other: _,
        other_to: _,
        angle,
    } = border;
    shows(&[
        ("border width=", width.is_some()),
        ("border angle=", angle.is_some()),
    ]);
    let coloured = WM
        .lines()
        .find_map(|line| line.strip_prefix("//     border "));
    let coloured = format!("version 1\nborder {}\n", coloured.unwrap());
    let coloured = read(coloured.as_bytes()).unwrap().looks.border.unwrap();
    assert!(
        coloured.focused.is_some()
            && coloured.focused_to.is_some()
            && coloured.other.is_some()
            && coloured.other_to.is_some()
    );
}

fn shows_halo(name: &str, halo: HaloSetting, moved: bool) {
    let HaloSetting {
        size,
        color,
        strength,
        x,
        y,
    } = halo;
    shows(&[
        (name, size.is_some() && color.is_some()),
        (name, strength.is_some()),
        (name, !moved || (x.is_some() && y.is_some())),
    ]);
}

#[test]
fn the_template_of_wm_kdl_copied_as_it_is_changes_nothing() {
    assert_eq!(read(WM.as_bytes()).unwrap(), read(b"version 1\n").unwrap());
}

#[test]
fn the_template_of_wm_kdl_shows_every_setting() {
    let WmSettings {
        modifier,
        terminal,
        gaps,
        looks,
        motion,
        animations,
        focus,
        mouse_follows_focus,
        layout,
        back_and_forth,
        workspace_swipe,
        overview_swipe,
        overview_layouts,
        layout_toast,
        ties,
        layouts,
        rules,
        autostart,
        autostart_always,
        scratchpads,
        no_default_keys,
        modes,
    } = read(all_on(WM).as_bytes()).unwrap();
    let Looks {
        border,
        corners,
        shadow,
        glow,
        opacity,
        dim,
        blur,
    } = looks;
    shows(&[
        ("modifier", modifier.is_some()),
        ("terminal", terminal.is_some()),
        ("corners", corners.is_some()),
        ("dim", dim.is_some()),
        ("motion", motion.is_some()),
        ("focus", focus.is_some()),
        ("mouse-follows-focus", mouse_follows_focus.is_some()),
        ("layout", layout.is_some()),
        ("back-and-forth", back_and_forth.is_some()),
        ("workspace-swipe", workspace_swipe.is_some()),
        ("overview-swipe", overview_swipe.is_some()),
        ("overview-layouts", overview_layouts.is_some()),
        ("workspaces monitor=", !ties.is_empty()),
        ("workspaces layout=", !layouts.is_empty()),
        ("rule", !rules.is_empty()),
        ("autostart", !autostart.is_empty()),
        ("autostart-always", !autostart_always.is_empty()),
        ("scratchpad", !scratchpads.is_empty()),
        ("no-default-keys", no_default_keys),
        ("keys and mode", modes.len() == 3),
    ]);

    let ToastSetting {
        off: _,
        show,
        all,
        at,
        ms,
    } = layout_toast.unwrap();
    shows(&[
        ("layout-toast show=", show.is_some()),
        ("layout-toast all=", all.is_some()),
        ("layout-toast at=", at.is_some()),
        ("layout-toast ms=", ms.is_some()),
    ]);
    says(WM, SHOWINGS.map(|(word, _)| word));
    says(WM, PLACES.map(|(word, _)| word));

    let Gaps { inner, outer } = gaps.unwrap();
    shows(&[("gaps", inner.is_some() && outer.is_some())]);
    shows_border(border.unwrap());
    says(WM, ["focused-to", "other-to", "angle"]);
    shows_halo("shadow", shadow.unwrap(), true);
    shows_halo("glow", glow.unwrap(), false);
    let OpacitySetting { focused, unfocused } = opacity.unwrap();
    shows(&[("opacity", focused.is_some() && unfocused.is_some())]);
    let BlurSetting { behind, size } = blur.unwrap();
    shows(&[("blur", behind.is_some() && size.is_some())]);

    let AnimationsSetting {
        moves,
        open,
        close,
        fade,
        border_color,
        workspace,
    } = animations.unwrap();
    shows(&[
        ("move", moves.is_some()),
        ("fade", fade.is_some()),
        ("border-color", border_color.is_some()),
    ]);
    for (name, styled) in [("open", open), ("close", close)] {
        let StyledSetting { pace, style, share } = styled;
        shows(&[(name, pace.is_some() && style.is_some() && share.is_some())]);
    }
    let PassSetting { pace, style: _ } = workspace;
    shows(&[("workspace", pace.is_some())]);
}

#[test]
fn the_template_of_wm_kdl_shows_everything_a_rule_can_say() {
    let rules = read(all_on(WM).as_bytes()).unwrap().rules;
    let kinds = rules
        .iter()
        .flat_map(|rule| rule.matches.iter().chain(&rule.excludes));
    let [app_id, title, dialog, x11, at_startup] = either(kinds.map(|kind| {
        let Match {
            app_id,
            title,
            dialog,
            x11,
            at_startup,
        } = kind;
        [
            app_id.is_some(),
            title.is_some(),
            dialog.is_some(),
            x11.is_some(),
            at_startup.is_some(),
        ]
    }));
    shows(&[
        ("app-id=", app_id),
        ("title=", title),
        ("window=", dialog),
        ("x11=", x11),
        ("at-startup=", at_startup),
    ]);

    let seen = either(rules.into_iter().map(|rule| {
        let Rule {
            line: _,
            matches,
            excludes,
            wanted,
            looks,
        } = rule;
        let Wanted {
            float,
            size,
            position,
            place,
            fullscreen,
            maximize,
            pin,
            focus,
            remember,
            swallow,
            swallowed,
        } = wanted;
        let Looks {
            border,
            corners,
            shadow,
            glow,
            opacity,
            dim,
            blur,
        } = looks;
        [
            !matches.is_empty(),
            !excludes.is_empty(),
            float.is_some(),
            size.is_some(),
            position.is_some(),
            matches!(place, Some(Place::Workspace(_))),
            matches!(place, Some(Place::Monitor(_))),
            matches!(place, Some(Place::Scratchpad(_))),
            fullscreen.is_some(),
            maximize.is_some(),
            pin.is_some(),
            focus.is_some(),
            remember.is_some(),
            swallow.is_some(),
            swallowed.is_some(),
            border.is_some(),
            corners.is_some(),
            shadow.is_some(),
            glow.is_some(),
            opacity.is_some(),
            dim.is_some(),
            blur.is_some(),
        ]
    }));
    let names = [
        "match",
        "exclude",
        "float",
        "size",
        "position",
        "workspace",
        "monitor",
        "scratchpad",
        "fullscreen",
        "maximize",
        "pin",
        "focus",
        "remember",
        "swallow",
        "swallowed",
        "border",
        "corners",
        "shadow",
        "glow",
        "opacity",
        "dim",
        "blur",
    ];
    shows(&std::array::from_fn::<_, 22, _>(|at| (names[at], seen[at])));
    says(
        WM,
        ["position center", "left=", "right=", "top=", "bottom="],
    );
}

#[test]
fn the_template_of_wm_kdl_says_every_word_a_setting_can_have() {
    says(WM, MODIFIERS.map(|(word, _)| word));
    says(WM, KINDS.map(|(word, _)| word));
    says(WM, PASSES.map(|(word, _)| word));
    says(WM, MOTIONS.map(|(word, _)| word));
    says(WM, LAYOUTS.map(|(word, _)| word));
    says(WM, FOCUSES.map(|(word, _)| word));
    says(WM, WAYS.map(|(word, _)| word));
    says(WM, DIRS.map(|(word, _)| word));
    says(WM, BEHINDS.map(|(word, _)| word));
    says(WM, CHORD_MODIFIERS.map(|(word, _)| word));
    says(WM, NAMED_KEYS.map(|(word, _)| word));
    says(WM, [&*format!("F{MOST_F}")]);
    for styled in [OPENS, CLOSES] {
        let Styled {
            styles,
            share,
            takes: _,
        } = styled;
        says(WM, styles.map(|(word, _)| word));
        says(WM, [share]);
    }
    says(WM, ["spring", "curve", "ms=", "bounce=", "ease="]);
    says(WM, ["repeat=yes", "while-locked=yes"]);
}

#[test]
fn the_template_of_wm_kdl_lists_every_action() {
    let actions: Vec<&str> = ACTIONS.split('`').skip(1).step_by(2).collect();
    assert!(actions.len() > 20);
    let list = WM
        .split("// AN ACTION is one of these:")
        .nth(1)
        .and_then(|rest| rest.split("// AFTER THE ACTION").next())
        .unwrap();
    let missing: Vec<&&str> = actions
        .iter()
        .filter(|action| {
            !list.lines().any(|line| {
                line.strip_prefix("//   ")
                    .and_then(|line| line.strip_prefix(**action))
                    .is_some_and(|rest| rest.starts_with(' '))
            })
        })
        .collect();
    assert!(missing.is_empty(), "the template lacks {missing:?}");
}
