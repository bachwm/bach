# What is new in Bach

Newest version first. New settings are named, because an older Bach does not know them: whoever goes back one version takes those lines out of the settings files.

## Not released yet

- **Change this before you log in again:** Bach no longer starts lock screens that check your password themselves, such as `hyprlock`, `swaylock` or `gtklock`. If the `lock` block of your `config.kdl` says `contract "plain"`, Bach does not start and names that line. Write `lock { }` for Bach's own lock screen. To keep your other one, write `lock none` in place of the block and start it yourself with a key in `wm.kdl` and an idle tool such as `swayidle`, which also has to lock before the computer sleeps. The setting `fallback` is gone too. Lock screens made for Bach, with `contract "guarded 1"`, work as before.
- On Arch Linux one command installs Bach: `curl -L https://bachwm.org/install | bash`. It adds the key and the repository for you, and offers Bach's login screen on a computer that has none.
- `bachctl config init` gives you settings files to begin with. It writes those that you do not have yet into `~/.config/bach`, each with every setting explained, and leaves the others alone.
- The template of `wm.kdl` is now Bach's desktop itself, with the bar, the wallpaper, the launcher and all keys switched on. A copy of it no longer takes them away.
- Monitors light on all graphics cards of a computer, for example on a laptop whose sockets belong to a second chip. One card draws for all of them: that of the laptop's own screen, otherwise one that has a monitor. The new setting `drawing-card` in `config.kdl` names another one, which can help when a monitor on the second card is not smooth. `bachctl status` shows the address of each card. The lock screen says when a monitor of a second card could not be covered. When you change to another console with Ctrl+Alt and an F key, the monitors of the second card turn black. `bachctl status` says how long a picture for such a monitor takes to draw and to carry over, and `bachctl doctor` warns when that is too long to be smooth, and names the line to add. Where drawing and carrying together take too long, Bach draws the next picture while the last one is carried. Where both cards can do it, the second one fetches the pictures itself, and the processor is free.
- Apps and the monitors of a second graphics card no longer stand still for up to two seconds when Bach starts or you come back to it from another console.
- When the graphics card cannot keep up, Bach no longer draws monitors again and again on which nothing changes. That leaves the card more time for the monitor where something moves.
- `bachctl status` and the log also say how smooth a monitor was when its graphics driver does not number the refreshes. Before, Bach counted hardly any refresh there.
- With `focus click`, which Bach's desktop uses, launchers and new windows open on the monitor where the mouse is. Before, they opened on the monitor with the window you last clicked.
- Ctrl+Alt and the F key of the console on which Bach runs do nothing. Before, they took the keyboard away for 5 seconds.
- A terminal no longer makes room for an app that you start in it. The lines `swallow` and `swallowed` of a rule, the action `unswallow` and `behind` in the answers of `bach-wm msg` are gone. If your `wm.kdl` has one of them, take it out, because Bach does not read a file with a word that it does not know.
- Closing the lid can also put a laptop to sleep while another monitor is plugged in. The new setting `lid-closed-with-monitors` in `config.kdl` says so, and the page "Power" of the settings window has it too. By itself the laptop stays awake there, as before.
- In the settings window you now arrange your monitors first and then press Apply, so Bach asks once whether to keep it all. Before, every single change was tried at once and brought its own question. Cancel, beside Apply, forgets what you arranged.
- Bach can make your laptop's screen darker when you pull out the charger, for example to 70 %, and as bright as before when you plug it in again. The settings window has a row for it, and the new setting in `power.kdl` is `dim-on-battery-to`. Without it the brightness stays as it is.
- Names that you type in the settings window take letters with an accent that are typed with two keys, such as an é on a keyboard with dead keys.
- When the settings window asks whether a profile may be deleted, an arrow key that is still held down no longer moves from "Cancel" to "Delete".
- In the menu to log out, 4 and 6 on the number pad move to the left and to the right while Num Lock is off, as the arrow keys do.
- The screens can go dark sooner on battery than on the charger, with the new setting `screens-off-on-battery-after-minutes` in `config.kdl`, which has its place on the page "Power" too. Half a minute before the screens go dark, or before Bach locks because nobody uses the computer, the picture now gets darker. Move the mouse then, and it is as bright as before.
- Bach can stop charging your laptop's battery at about 80 %, so that it ages slower. The settings window has a row for it on laptops that can do it, and the new setting in `power.kdl` is `charge-limit`. It needs UPower, which most systems have. Without the setting the battery is charged as before.
- Any program can take the colours of your theme. Bach keeps them in the small file `colours.json` in `$XDG_RUNTIME_DIR/bach-theme` and changes it with the theme, as long as `bach-theme` runs.
- The Print key starts `bach-shot`. It is Bach's screenshot tool as a program of its own, which also runs on Hyprland, sway and niri, and it comes with Bach's desktop. If you installed `bach` alone, install `bach-shot` too. If your own `wm.kdl` names `bach-screenshot`, write `bach-shot` there, because the old program goes soon. The line `always-dark "screenshot"` in `theme.kdl` does not count for it: it is as dark or light as your apps.
- `bachctl doctor` says in plain words when another desktop session of yours is still open and may take screen sharing and file dialogs away from Bach, which session that is, and how to get them back.

## 0.3.0

- You can say what closing the lid does, sleep or stay awake, for battery and charger each, and what the power button does: open the menu to log out or shut down, sleep, make the screens dark, shut down or nothing. The new settings in `config.kdl` are `lid-closed-on-battery`, `lid-closed-on-charger` and `power-button`.
- The power button opens the menu to lock, log out, sleep, restart or shut down. Before, a press shut the computer down at once. Some laptops want the button held for about a second. `power-button shut-down` in `config.kdl` gives the old way back, and what you told the system itself about the button, in `logind.conf`, still counts.
- `bachctl doctor` has a new part, "Power": whether this computer can sleep, how full the battery is, and who decides about the lid and the power button. When something does not work, it says why and what to do. The new setting `manage no` in `power.kdl` leaves the battery and an unused computer to another program.
- The settings window has a page "Power": when the computer sleeps on battery and on the charger, the warnings about the battery, when the screens go dark, and what the lid and the power button do. On battery it shows how many watts the computer uses. What cannot work on your computer is grey and says why. In a wide window the names of the pages now stand in a list at the side.
- Bach can switch the power profile when you pull out the charger or plug it in, for example to "Power saver" on battery. The settings window has a row for it, and the new settings in `power.kdl` are `profile-on-battery` and `profile-on-charger`. It needs power-profiles-daemon or a program that offers the same, such as `tuned-ppd` on Fedora. Without the settings the profile stays as it is.
- The settings window has an icon of its own: Bach's logo with a gear.
- Bach uses a fixed version of the library through which it talks to the power and login service. With the old one, another program could cut that link, or make Bach use much memory, by sending certain messages.
- Coming back from another console no longer puts the computer to sleep at once when you were away longer than the time after which it sleeps. Tools such as `swayidle` now also hear on time that nobody uses your session while another console is shown.
- The lock screen, the login screen and Bach's other programs no longer end at once when a keyboard layout of your own has no name.
- Waybar, kitty, file dialogs and X11 apps no longer disappear after the monitors slept and woke, or you switched between two users, a number of times. Bach counted the monitors that a program had opened before and never closed, and threw the program out when too many had come together.
- Programs made with the library GLFW, such as some games, no longer crash when the monitors go to sleep, are unplugged or are left for another user.
- X11 apps no longer all close at once after a while. The program that runs them left a small request open at Bach each time a window opened beside another one or asked to come to the front, and Bach threw it out at about the thirtieth.
- Windows still glide when the computer is very busy. Before, Bach left out animations together with blurs, shadows and glows. The new setting `under-load` in `config.kdl` chooses: `keep-animations`, `drop-effects` for what Bach did before, or `keep-all`.
- `bachctl doctor report` also says how much of the processor, the graphics card and the memory Bach uses. It measures for five seconds and shows a bar meanwhile, so run it while Bach feels slow.
- Pens on drawing tablets work. A drawing app hears how hard the pen presses, how it leans and which end of it you use; every other app takes the pen for a mouse. The tablet covers the monitor you are working on.
- `bach-tablet` chooses where on your screens a drawing tablet draws. Drag a frame over the place, move it, or click a window or an empty monitor; the pen draws there at once. The button "Rotate" and the key R turn the tablet by a quarter, for one that stands on its side or lies the other way round, and the frame turns with it. Enter keeps all of it, also after a restart, and Escape goes back. The frame always has the proportions of your tablet. It has no key by itself: `bind "Mod+p" run "bach-tablet"` in the `keys` block of `wm.kdl` gives it one. Before you go back to an older Bach, press A there, rotate the tablet back to how it stood at first, and press Enter. Otherwise the older Bach starts without the monitor changes and profiles that you kept.
- The buttons on a drawing tablet can press keys, such as Ctrl+z, or Shift for as long as you hold the button. The new block `tablet` in `config.kdl` says what each `button` presses.
- The settings window has a page "Pen tablet". It shows which drawing tablet Bach sees, which way it lies and where its pen draws. You can turn the tablet there, and a button opens `bach-tablet` to choose another place.
- Until the beta, the settings and what other programs build on can change with a release. This page says what changed and what to edit.

## 0.2.0

- The workspace in focus can be filled with a colour in the bar, with its own colours for the number and the icons. In a scrolling row the colour fills the part that is on the screen. The names are `bach_active_workspace`, `bach_active_text` and `bach_active_icon` in Waybar's `style.css`. The new setting `separator` puts a character such as `:` between the number and the icons. `/usr/share/bach/waybar/widget.jsonc` has an example.
- The bar of `bach-desktop` has a new look: three dark groups with a glowing edge, in the colours of your theme. The clock stands in the middle, where the title of the window was. A click on the small arrow brings out the icons that programs put into the bar, and another one puts them away. A bar of your own stays as it is.
- On NVIDIA cards, Bach now waits until an app such as Chromium has finished a picture, when the app says so. Before, videos could blink and jitter, because Bach showed pictures that were half drawn.

## 0.1.0

The first public alpha release. Arch Linux has packages; elsewhere Bach is built from its source.

- Monitors can be plugged in, pulled out, switched off and moved to another dock while you work. Windows and apps stay, and a monitor that comes back gets its windows again.
- Monitors are arranged in a settings window or in a file: place, size, turn and mirroring. Profiles remember the arrangement for each desk.
- Windows arrange themselves in three layouts: each new one halves the last (`dwindle`), one large beside a stack (`master`), or a row that scrolls to the side (`scrolling`). They can also float. Super and the right mouse button change their size, also inside a layout, and the edge that moves lights up.
- A key for another layout shows for a moment, at the bottom left, which one it now is, with a small drawing and the name. The overview shows the same beside each workspace. `layout-toast` and `overview-layouts` in `wm.kdl` change both or switch them off.
- Workspaces, an overview of all of them, rules for windows, and the keys of i3 from the start.
- The keys inside the overview can be changed with `mode "overview"` in `wm.kdl`, for example to go from window to window with `h` `j` `k` `l` as in vim. The new action `search` begins a search there, for example on `/`, and `search next` and `search previous` go through what it found.
- Apps made for X11 run as well.
- `bachctl logout` asks every app to close, so that each can still save, and then logs you out. If one stays open, it names it and you stay logged in.
- A menu to lock, log out, sleep, restart or shut down, on Super and Escape. Before anything ends, the apps are asked to close.
- A lock screen, which also locks before the computer sleeps, and a login screen that you can switch on. Both have the colours of your theme.
- Screenshots with a small editor, and sharing of screens and windows. The question what to share has the colours of your theme when the `fuzzel` of `bach-desktop` asks it; `rofi` and `wofi` come first where they are installed and keep their own look.
- Light and dark colours for Bach and for the apps. Bach starts in Aurora, green to violet. The settings window has a page with eight other themes and with dark or light, one click each; `theme` and `mode` in `theme.kdl` do the same. In `bach-desktop` the wallpaper changes with the theme.
- `bach-desktop` brings a bar, a launcher, a terminal, notifications and a wallpaper.
- `bachctl doctor` looks at the whole setup and says what is wrong: whether screens can be shared, apps follow your theme, and notifications, sound and password prompts work.
- `bachctl doctor report` makes a report for the developers when something is wrong. It saves and shows a text file with the versions, the graphics card, the setup and the newest log, but without names of people, programs, monitors or files, and opens a new issue in the browser to drag the file into.
- `packaging/install.sh` builds and installs Bach on Ubuntu 26.04, Debian 13 and Fedora 45, and takes it away again. `docs/install.md` has the commands for each. `bachctl login setup` works on Fedora as well.
- Bach's own windows and screens speak English, Russian and Hebrew.
