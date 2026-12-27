# 0423: The doctor asks whether things work

Status: Accepted. Supersedes in part 0420 (point 3, starting no service, and the list of groups in point 1).

## Context

`bachctl doctor` (ADR 0420) mostly looks whether the right programs and files are there. That can all be well and sharing a screen still fails. Its checks of the theme are older than `bach-theme` (ADR 0646) and know nothing of it. And three things that every desktop needs were not looked at: notifications only for `bach-power`, sound and the question for an administrator's password not at all.

## Decision

1. **The portal is asked whether apps can share screens and windows now.** The question is the property `AvailableSourceTypes` of its interface `org.freedesktop.portal.ScreenCast`, which apps read too. Nothing is shared and nothing asks the person.
2. **For that question alone the doctor lets D-Bus start the portal**, as any app does. Otherwise it could say nothing right after a login, when the answer is wanted most. It asks only when Bach runs, when systemd names Bach's session, so that the portal opens in Bach, and when the parts of the portal are there.
3. **The theme group looks at `bach-theme`:** whether it runs when `wm.kdl` starts it or `theme.kdl` is there, and while it runs, whether the settings of the apps are still those of the theme. A choice by hand (`bach-theme dark`) ends that comparison, because telling whether it still counts would repeat the rules of `bach-theme`. `GTK_THEME` is named, since it overrules every setting. Qt 6 without its helper `libqgtk3.so` (ADR 0647) is a warning.
4. **A ninth group, "Desktop helpers":** a program that shows notifications, one that asks for an administrator's password, and `pipewire-pulse` or PulseAudio for sound. What is missing there is a warning, because Bach works without it.
5. **The program that asks for the password is known by its name,** since polkit does not tell who asks. The names of the usual ones hold `polkit`, `policykit` or `soteria`. The line says that `bachctl` sees none, not that there is none.

## Consequences

- The question to the portal has the 3 seconds that every tool has. When the portal starts slower, the line is `not checked`, and right the next time.
- A bar that asks for the password itself, as some do, is not known and gets the warning.
- Not looked at: whether a sound card is found, a store for passwords, and monitors on a second graphics card.
- The answers of the portal were tried with xdg-desktop-portal 1.22.2 and xdg-desktop-portal-wlr 0.8.4 beside another compositor: 3 when all is well, 0 after the part for screens has crashed, and no such interface when that part cannot start or is missing.

## In plain words

The doctor used to look whether the parts for sharing a screen are installed. Now it also asks them whether they work, without sharing anything.

It also says when other apps do not follow the theme you chose in Bach, when nothing would show notifications, when many apps would have no sound, and when nothing would ask for your password for something that only an administrator may do.
