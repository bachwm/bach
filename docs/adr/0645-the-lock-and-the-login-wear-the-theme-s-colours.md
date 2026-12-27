# 0645: The lock and the login wear the theme's colours

Status: Accepted, partly superseded by 0680 (rules 3 and 4: the lock falls back to Aurora) and by 0684 (rule 5 and the consequences: the login has the colours without a setting, and a changed theme counts from the next lock on)

## Context

The lock and the login are always dark, also on a light desktop, and take the theme's colours for what glows (ADR 0640 has the theme's files). Until now both had fixed colours. The lock runs as the person and can read the theme. The login runs before anybody has logged in and may not look into anybody's home folder.

## Decision

1. **The lock takes the dark set of the theme, whatever the mode says.** An accent that the person named counts here too, also when the mode is light.
2. **Three colours count:** the two ends of the accent's fade and the glow. The edge of the field, its glow and the caret have them, and the plain background is lit by them. When the accent is too dark to be seen on the field, the caret is white. The ring around the button that the keyboard is on is always white: it lies on the picture, where only white is sure to be seen. White text on a dark ground stays as it is, because it has to be read over any wallpaper. The red of a wrong password stays too, so that it means the same in every theme.
3. **The colours are made ready beforehand, with the wallpaper.** `prepare` reads the theme and keeps the three colours in the same file of the lock's own (ADR 0397), which is now always there. A theme on a drive that does not answer holds the preparing up as a wallpaper there does, and no more was built against it. At the lock nothing else is read, so a home folder on a network that does not answer cannot hold up its first picture any more than before. When the lock program was started again at the same lock, it leaves that file out, because it may be what crashed it, and wears Glow. For reading the theme `bach-lock` now depends on `bach-theme`, as our other programs do.
4. **A mistake in the theme never keeps the lock from coming.** It then wears Glow, and `bachctl status` and `bachctl lock check` name the mistake beforehand.
5. **The login gets the colours with the picture.** The file that the lock leaves for the login with `show-on-login yes` (ADR 0607) is nine bytes longer: the three colours stand after the dots. This takes the place of a command that would copy the theme for the login, of which the design had spoken: no second file, no second place to check, and nothing to remember.
6. **Without a wallpaper the lock hands over the plain background in the theme's colours,** where it gave nothing before. So a person without a wallpaper has their colours on the login screen as well.

## Consequences

- After a change of the theme the lock shows it from the lock after the next, as with a new wallpaper: Bach prepares it when it starts and after each opening. `bachctl lock check` does it at once.
- Without `show-on-login yes`, and before anybody has logged in, the login wears Glow.
- A new theme reaches the login after the next time the lock prepares, that is after the next opening of the lock or the next start of Bach.
- The colours come from a file that another user cannot put there in the person's name (ADR 0607). They are nine bytes that are only drawn with, so any value is a colour and none is a mistake.
- A picture from before the update has the wrong size and is not shown. The next session leaves a new one.
- `guarded 1` and `login 1` change with it, as `contracts.md` says. Both are still marked as changing.
- The padlock that Bach draws itself keeps no theme.
- Tests: the real lock program against Bach's server with an accent of the person's own and a light mode; a mistake that is told beforehand; what is left for the login, with and without a wallpaper; the real login program that gets another picture and other colours; white text on a background lit by white.

## In plain words

Your lock screen stays dark, also when your desktop is light, but its glowing edge and its background now have your theme's colours. If you let the login screen show your lock's picture, it gets the colours too.
