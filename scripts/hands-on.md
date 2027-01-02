BACH HANDS-ON GUIDE
===================

Read this in `less`: Space or PgDn goes on, b goes back, /word searches,
q leaves the guide and gives you a shell. `guide` shows it again.

This guide holds only what no test can see: how something looks and feels,
what your own monitors, dock and laptop do, and how other people's apps get
along with Bach. What every setting does stands in share/bach/templates,
and what a command does in its `--help`. The tests check those.

Note the number of any check that does not do what it says, with what you
saw. The script keeps Bach's log, and in parts B and C its black box, and
says at the end where they are: send those with your notes.

If an app is suddenly gone or says "broken pipe", look for the words
"was disconnected" in Bach's log: that line says which app Bach let go and
why.


PART A: ON YOUR DESKTOP
-----------------------
A1 needs `scripts/hands-on.sh`, which opens Bach as a window. A2 and A3 are
windows of their own. Your real session stays as it is in all three.

A1. Bach in a window
    Do:     type, select text with the mouse, open a second terminal with
            `kitty &` and a GTK app with its menus.
    Expect: it feels like any other window. Close it to end Bach.

A2. The lock screen on its stage
    For your wallpaper write two lines into ~/.config/bach/lock.kdl first:
              version 1
              background "~/Pictures/wallpaper.jpg"
    Do:     `cargo xtask lock-stage` in a terminal. Type something wrong and
            Enter, then `bach` and Enter. The terminal names more keys.
    Expect: the blurred wallpaper, the clock and the glowing field look
            right, also the red one after the wrong password. Nothing jerks
            while you type.
    Do:     the same with LC_ALL=ru_RU.UTF-8, and with LC_ALL=he_IL.UTF-8.
    Expect: Russian reads well. Hebrew runs from right to left.

A3. The login screen on its stage
    Never type your real password there.
    Do:     `cargo xtask login-stage` in a terminal. Type any name, then the
            password `bach`.
    Expect: the clock, the field, the session at the bottom left and the
            three buttons at the right look right. The window is dark for 3
            seconds, where your session would start.


PART B: YOUR MONITORS AND YOUR COMPUTER
---------------------------------------
Go to a text console (Ctrl+Alt+F3), log in, `cd` to the bach folder and
run `scripts/hands-on.sh --tty`. Bach takes every screen until you end it,
or for N minutes with `--minutes N`, and this terminal opens on it.

Ways out, whatever happens:
  - Ctrl+Alt+Backspace ends Bach at once, but does nothing while the session
    is locked
  - a lock that does not open: Ctrl+Alt+F4, log in there, `cd` to the bach
    folder and run `target/release/bachctl lock take`, or the same with
    `swaylock` behind it when Bach's own lock is broken. Go back to Bach,
    unlock, and log out on that console. Or end Bach: `pkill -x bach`
  - Ctrl+Alt+F1..F12 switch to another console
  - from another machine: ssh in and `pkill -x bach`

Settings: Bach does not touch your own settings file or what it keeps of
your screens. It uses a test folder, ~/.local/share/bach-hands-on, kept
between runs. `--fresh` empties it, `--own-settings` uses your real ones.
The settings file is $BACH_SETTINGS: open it with `$EDITOR "$BACH_SETTINGS"`.
The window manager's is $BACH_WM_SETTINGS, which is not there until you
write it. Below it is called wm.kdl. Both begin with the line `version 1`
and count as soon as you save them.

The numbers and counters below are there while the settings file says
`window-manager none`, as it does at first. Part C takes that line out.

B1. Every monitor lights
    Expect: every monitor shows a big place number and a counter that runs.
            `bachctl status` draws your monitors as they stand on your desk.

B2. The keyboards, the mouse and the touchpad
    Do:     use the laptop's own ones, then an external keyboard and mouse,
            also through the dock, and one plugged in while Bach runs.
    Expect: all of them work, and the pointer has the speed you want. When it
            has not, the `touchpad` and `mouse` blocks change it.
    Do:     put two fingers on the touchpad over a web page and move them
            apart, then together.
    Expect: the page grows and shrinks under the fingers.

B3. Plugging and unplugging
    For a long, scored run use `scripts/hotplug.sh`; here by hand:
    Do:     pull one monitor's cable for 1 second, then for 10. Do the same
            with the dock. Switch the KVM away and back. Turn a monitor off
            with its button for 10 seconds.
    Expect: every screen lights again, the others keep counting, and the
            terminals stay. After the short one the place number is the same.

B4. The lid (with a monitor plugged in) and the power button
    Do:     close the lid, then open it.
    Expect: closed, the windows are on the monitor and the mouse stops at its
            edge. Open, the laptop's screen is lit where it was.
    Know:   pull the monitor out with the lid closed, and the laptop goes to
            sleep some seconds later.
    Do:     unplug every monitor, play music, write this into the settings
            file and save it:
                lid-closed-on-battery sleep
                lid-closed-on-charger stay-awake
            Close the lid with the charger in, then pull the charger out.
    Expect: with the charger the music plays on. Without it the laptop goes to
            sleep within half a minute.
    Do:     add `lid-closed-with-monitors sleep`, save, plug a monitor and a
            keyboard in and close the lid. Once the laptop sleeps, press a key
            on that keyboard.
    Expect: it goes to sleep some seconds after the lid closed. The key wakes
            it, and it stays awake with the lid closed.
    Do:     press the power button. Where a click does nothing, hold it for
            about a second. Then `bachctl screens off`, and press it again.
    Expect: the menu to lock, log out, sleep, restart or shut down opens. The
            second press only lights the screens.

B5. The lock with your own password
    Do:     once, before the first lock, tell the system how Bach checks it:
              sudo install -Dm644 share/pam.d/bach-lock /etc/pam.d/bach-lock
            Then add the line `lock { }` to the settings file, save, and run
            `bachctl lock check`.
    Expect: "Nothing speaks against the next lock." It may name something
            that weakens the lock, with what to do.
    Do:     `bachctl lock`. Type your password and Enter.
    Expect: every monitor shows only the lock, and it opens.
    Do:     lock again, then from ssh `pkill -9 bach-lock`, six times, each
            time once it is back.
    Expect: the session stays locked. At last only a padlock is left, with
            three lines under it that say what to do. Can you read them from
            where you sit, on each monitor?
    Do:     what the lines say.
    Expect: the lock is there again and opens with your password.

B6. Sleep
    Do:     `systemctl suspend`, once with the session open and once, from
            ssh, with a few letters in the password field of the lock. Wake
            the machine.
            Do it once more and unplug a monitor while it sleeps.
    Expect: every monitor that is there lights. The first thing you see is
            the lock, never a window, and the letters are gone.

B7. The battery (needs a laptop; save your work first)
    Do:     write this into "${BACH_SETTINGS%/*}/power.kdl":
                version 1
                sleep-on-battery-after-minutes 1
            Run it in this terminal with the same folder of settings:
                XDG_CONFIG_HOME="${BACH_SETTINGS%/bach/*}" bach-power
            Pull the charger and touch nothing for a minute.
    Expect: the laptop goes to sleep. After you wake it, your windows are
            there.
    Do:     with a notification program such as `mako` running, set
            `battery-low` one below what the battery has now, save, and wait.
    Expect: a note you can read, which goes when you plug in the charger.

B8. Smooth pictures
    Do:     run it with `--draw gpu`, then with `--draw cpu`. Each time play a
            video on each monitor, then `bachctl status`.
    Expect: nothing jerks. Under `smoothness:` each place has few
            `refreshes without a new picture`, far less than one in a hundred.

B9. Two graphics cards (a laptop whose sockets belong to a second chip)
    Do:     plug a monitor into each card, start Bach and look at
            `bachctl status`.
    Expect: every monitor lights. The line `other graphics card` says that it
            shows what the first one draws.
    Do:     play a video on a monitor of the other card, as in B8. Then name
            that card in `drawing-card`, start Bach again and play it there
            once more.
    Expect: it is smooth both times. When it is not, note the numbers of both
            runs and the version of the driver.
    Do:     `bachctl lock`, and pull and plug a monitor of the other card.
    Expect: every monitor shows only the lock, from the first moment on.
    Do:     unplug everything from the other card and wait a minute.
    Expect: `cat /sys/class/drm/card*/device/power/runtime_status` says
            `suspended` for that card.


PART C: THE DESKTOP
-------------------
Take the line `window-manager none` out of $BACH_SETTINGS and save. The
window manager bach-wm then takes over, also at the next start. Its keys
stand in share/bach/templates/wm.kdl, and Super+Enter opens a terminal.
Several checks need `bachctl status` to say that the graphics card draws.

C1. Windows glide
    Do:     open and close terminals, swap them with Super+Shift and an arrow,
            and go back and forth between them.
    Expect: they glide to their places in about a third of a second, go a
            tiny bit too far and rest. A new one grows a little and turns
            solid, a closed one shrinks and fades. Border colours change
            softly. What you type goes to the right window at once.
    Do:     hold Super and drag one with the left mouse button, also over to
            another monitor.
    Expect: it stays under the mouse all the way. It shares the place of the
            window on which you let go.
    Do:     with three windows side by side and stacked, hold Super and drag
            inside one with the right mouse button. Do it with a browser too.
    Expect: the edge nearest to the mouse lights up and stays at the mouse,
            and the neighbours give or take the room in the same moment.
            Near a corner two edges light up. The light goes when you let go.

C2. Workspaces glide
    Do:     write into wm.kdl and save:
                animations { workspace spring ms=600 style=slide; }
            Go back and forth between two workspaces, also quickly. Then put
            `fade` in place of `slide`.
    Expect: one comes from below while the other leaves at the top. The
            wallpaper and the bar stand still, and nothing passes over another
            monitor. With `fade` one turns into the other.

C3. Fingers on the touchpad
    Do:     with windows on three workspaces put three fingers on the touchpad
            and move them slowly up and back, then lift them. Then try quick
            flicks.
    Expect: the workspaces go with your fingers. Below the middle the picture
            runs back, past it or with a flick the workspace changes.
    Do:     Super+w on a workspace with four terminals, then three fingers to
            the side, slowly and as a flick.
    Expect: the row goes with your fingers, runs on a little and stops where a
            window lines up with the edge.
    Do:     four fingers up and down without lifting them, then lift them.
    Expect: the overview opens and closes under your fingers.

C4. The overview
    Do:     Super+o with windows on several workspaces and a video playing.
            Walk with the arrows, type a few letters of a title, and drag a
            window to another workspace.
    Expect: the screen steps back smoothly and the video goes on. The labels
            are easy to read, and you see where a dragged window will stand.

C5. How it looks
    Do:     write this into wm.kdl and save:
                corners radius=20
                border width=4 focused="#4c7899" focused-to="#ff8800" angle=45
                shadow size=30 strength=80 y=8
                glow size=16 color="#ff8800" strength=80
                blur behind=everything size=8
            Show a wallpaper with `swaybg -i PICTURE &`, open
            `kitty -o background_opacity=0.5 &` and let it float over another
            window with Super+Shift+Space.
    Expect: the corners are smooth, the border bends around them and fades
            from blue to orange, the shadow and the glow are soft, and the
            blur ends exactly at the corners. It follows when you move the
            window. Super+f: the window that covers the screen has none of it.

C6. The bar and a launcher
    Do:     `waybar &`, then `fuzzel`.
    Expect: no window lies under the bar, its buttons change the workspace,
            and the launcher opens where you are. With `focus click` in wm.kdl
            and two monitors it opens on the one where the mouse is, also when
            you clicked nothing there, and so does the app you start with it.
    Do:     the same with Bach's own modules for waybar. For the settings
            share/bach/desktop/bar.jsonc is an example, and `echo $BACH_MAP`
            says where the module is.
    Expect: the icons are those of your apps, also of a program in a terminal
            and of a site in a browser. On a scrolling workspace the frame
            slides with the row. With `jq` there and two layouts in your
            settings, the layout follows your keys.

C6b. Dark and light in other people's apps
    Know:   your apps outside of Bach read the same settings.
    Do:     run `bach-theme` in a terminal, open a GTK app and a browser, and
            run `bach-theme toggle` in another terminal, twice.
    Expect: the apps and the edges of the windows turn light and dark again
            within about two seconds, and all of it can be read.

C7. Browsers and video
    Do:     play a list of videos in Chrome or Firefox, with a terminal in
            focus, for longer than the screens or the lock wait. For a quick
            try write `screens-off-after-minutes 1` into the settings file.
    Expect: the screens stay on, and `bachctl status` names the browser.
    Do:     open a picture-in-picture film and go to another workspace.
    Expect: with a rule for it (the template of wm.kdl has one) it comes along.

C8. Dragging between apps
    Do:     drag a file from a file manager onto a terminal and onto a web
            page.
    Expect: a small picture follows the pointer, and the file arrives.
    Do:     open a terminal with Super+Enter, start a Chrome that uses X11
            there, and drag a picture out of a web page onto a terminal:
                google-chrome-stable --ozone-platform=x11 \
                    --user-data-dir=/tmp/chrome-x11
    Expect: the address of the picture arrives. X11 apps need `Xwayland` and
            the program that C9 names.

C9. X11 apps
    `cargo xtask satellite` builds the program that opens them. The script
    does that by itself when `Xwayland`, `clang` and `xcb-util-cursor` are
    there.
    Do:     look at the Chrome of C8 on the monitor with the largest scale,
            open its menus, and send it to a monitor with another scale.
    Expect: its text is as big as in other apps, and sharp. The menus open
            where they belong.

C10. A game that holds the mouse
    Do:     start a game that turns the view with the mouse and turn all the
            way round, twice. Leave it with Super and an arrow key.
    Expect: the view never stops at an edge, and the mouse is free at once.

C11. Recording and sharing
    Needs `obs-studio`, `xdg-desktop-portal`, `xdg-desktop-portal-wlr` (0.8 or
    later), `slurp`, and `rofi` or `wofi`.
    Do:     in OBS add "Screen Capture (PipeWire)" and record a monitor while
            you move windows and lock once. Play the recording.
    Expect: it moves as the screen did, and is black for the time of the lock.
    Do:     share one window in a Google Meet, put another one over it, and go
            to another workspace.
    Expect: the others see only that window, all the time.

C12. Screenshots
    Needs `bach-shot`, which has a package and a repository of its own.
    Do:     press Print, click a window, then "Edit" on the card. Try each
            tool, click a figure and pull its dots, drag the bar by its left
            end, press Enter, and paste into a chat.
    Expect: the picture is sharp, the tools and the dots are easy to hit, and
            nothing under the grey mist can be read.

C13. The settings window
    Do:     `bach-settings`. Turn a monitor, change its scale, drag it to
            another side, press Apply, keep it, and save a profile. Also with LC_ALL=he_IL.UTF-8.
            Then open Colours and click a few themes, and Light. Then open
            Power. On a laptop make the screen as bright as it gets, choose
            50% for "Dim the screen on battery" and 2 minutes for "Screen
            off" on battery, pull the charger out, wait until the screen is
            dark, and put it back.
    Expect: you find everything without this guide. The window is sharp on
            every monitor, and the question with the countdown is clear.
            Nothing changes on the monitors before Apply, and there is one
            question for all of it. Afterwards they stand as they were drawn.
            The colours of everything change about a second after a click.
            Power marks within a few seconds what counts now, battery or
            charger, and says how many watts the laptop uses.
            With power-profiles-daemon and another profile for each, the
            profile at the top changes too. The laptop's screen is darker
            while the charger is out and as bright as before when it is back.
            Half a minute before it is dark its picture gets darker still,
            and moving the mouse then brings the light back.
            Where "Charge the battery" is there, choose the percentage: on
            the charger, a battery above it stops charging.

C14. The doctor
    Do:     `bachctl doctor`
    Expect: you understand each line, and what stands behind `fix:` helps.

C15. The keys for volume at the lock
    Needs `wpctl`, which comes with WirePlumber.
    Do:     copy the lines for volume of share/bach/templates/wm.kdl into a
            block `keys { }` of yours and save. Play music, lock, and press
            the keys, also once the screens are dark.
    Expect: the sound changes, and the password field stays empty.

C16. Beside another desktop (only if you use one)
    Do:     start Bach on a second console while your other desktop runs, log
            out of that one and go back to Bach. Start Chrome.
    Expect: Bach goes on, and Chrome opens there, dark when your desktop is
            set to dark.

C17. The logout menu
    Do:     write something into an editor and do not save it, press Super and
            Escape, then L.
    Expect: the menu stands over your blurred screen. It gives way, the editor
            asks its question, and a card names the editor and takes you to
            it. "Stay here" leaves you logged in.

C18. A pen on a drawing tablet (only if you have one)
    Do:     plug it in and draw in Krita or GIMP, softly and hard, also with
            the other end of the pen. Draw round a cup on the tablet. Tap a
            workspace in the bar. Then go to another monitor with the keys
            and draw there.
    Expect: a harder press draws thicker, the line follows without a wait, and
            the cup is as round as its rim. The pen reaches every corner of
            the monitor you work on, and it changes the monitor with you.
    Do:     leave the pen lying on the tablet and use the mouse.
    Expect: the pointer stays with the mouse until you pick the pen up.
    Do:     run `bach-tablet`, or give it a key in wm.kdl. Drag a small area
            over your picture and hold the pen over the tablet. Move the area
            to another monitor and press Escape. Then do it again and press
            Enter.
    Expect: a yellow dot shows where the pen points, on the screen and on the
            small tablet in the bar. After Escape the pen draws where it did
            before, after Enter only in the area, also after the next login.
    Do:     start `bach-tablet` again, press R and lay the tablet on its side,
            as the small one in the bar stands. Draw a line away from you,
            press R twice more and lay the tablet the other way.
    Expect: the area stands on its side too, and the line goes up on the
            screen both times.
    Do:     if the tablet has buttons, write a `tablet` block into config.kdl
            with "Ctrl+z" for one and "Shift" for another. Draw a line and
            press the first. Hold the second while you draw.
    Expect: the line goes, and with Shift the app draws as it does with Shift
            on the keyboard. When a button does something else, or something
            without the block, your tablet has a keyboard inside.
    Do:     open the page Pen tablet of `bach-settings` and click "Select
            on screen". Then choose another Rotation and turn the tablet.
    Expect: the page names your tablet and shows its shape, and says where the
            pen draws after each choice. The line goes where your hand goes.

A break
    Do:     `bachctl crab` in a terminal, then space.
    Expect: a crab walks along the beach to Bach's crab canon, turns round
            halfway and walks back. Space jumps, `q` leaves.
