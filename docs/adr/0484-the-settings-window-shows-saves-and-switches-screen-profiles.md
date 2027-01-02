# 0484: The settings window shows, saves and switches screen profiles

Status: Accepted; rule 1 limited by 0761: the field gives way while changes wait for Apply

## Context

Bach has screen profiles (ADR 0560), and every program can save, switch, rename and delete them over `bach-control 1` (ADR 0561). They belong in the settings window as well, and Keep changes the profile in use. This record is the window's part.

## Decision

1. **A field "Profile" stands at the title** and says which one is in use, or "Automatic" when none is. It is not there when Bach tells nothing of profiles, as an older one does.
2. **Its list has the profiles that fit the monitors here, then Automatic, which is called "Automatic (no profile)" when a profile has that name, then those that wait for other monitors,** which cannot be picked and say what they wait for. Those of the settings file say so. At most seven are seen at once and the rest scroll. What can be done stays in sight below: save a new one, and rename or delete the one in use, when that one is saved. Another one is deleted by using it first, or with `bachctl`.
3. **Picking one asks as every change does,** with the same 15 seconds. The question says what Keep does: "Use Desk?" for a switch, with the screens that are on now; "Keep this in Desk?" when a saved profile would be changed; and for one of the settings file, that the change ends when the file is saved or Bach starts anew.
4. **A name is typed in the window.** Enter saves and Escape leaves. Bach alone judges a name, spaces at its ends included. While it has not answered, nothing is asked again. What it refuses stands under the field in Bach's words, and the text stays there to be changed. The window sends no mark that would end the name within the request. It takes at most 64 letters, more than Bach allows, so that Bach says what is wrong.
5. **Deleting is asked about,** with Cancel selected, because it has no way back. The question shows the whole name, with every space in it.
6. **A question for a name or about deleting goes when another profile comes into use, or when other monitors are here,** and when something goes on trial. Otherwise "Save" could save other screens than the person looked at.
7. **Every request names its profile and the trial the window saw,** never "the one in use".
8. **Trouble is written at the bottom edge,** since the field now takes its place at the title.

## Considered

- **Checking names in the window.** Two rules could differ. The window would need every change of Bach's.
- **The text of a profile for `config.kdl` in the window.** `bachctl profile show` gives it to those who write files.

## Consequences

- Nothing in Bach changes.
- The window has the keys of a text field only while a name is typed: letters, the arrows, Home, End, Backspace and Delete. It has no selection, no pasting and no letters that are joined from two keys.
- The window's font has Latin, Greek and Cyrillic letters. A name in another script is saved as typed, but shown with stand-ins.
- Tests: the rules of the page and the drawing on both boards; the whole program against Bach's server with a stand-in for the socket; and in the VM test the window saves and deletes a profile in a real Bach, with the keyboard alone.

## In plain words

At the top of the settings window you now see which screen profile is in use. Open it to pick another one or to save how your screens are now under a name. If you change something while "Desk" is in use, the window asks "Keep this in Desk?", so you know what you are changing.
