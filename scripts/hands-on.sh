#!/usr/bin/env bash
set -u

usage() {
  cat <<'TEXT'
usage: scripts/hands-on.sh [--tty] [--minutes N] [--safe-mode] [--draw auto|cpu|gpu]
                           [--own-settings] [--fresh]
                           [--terminal kitty|foot|alacritty|wezterm]
                           [--hardware-gl|--software-gl] [--no-build]

Starts Bach, opens a terminal inside it and shows the hands-on guide there.
  (no --tty)     Bach as a window on your desktop (part A of the guide)
  --tty          Bach on the real screens, run from a text console (part B)
  --minutes N    end Bach by itself after N minutes, 1 to 1440 (--tty only);
                 without it Bach runs until Ctrl+Alt+Backspace ends it
  --safe-mode    Bach ignores its settings and kept changes (--tty only)
  --draw W       how Bach draws (--tty only)
  --own-settings Bach uses your own settings file and state, and what the test
                 changes there stays (--tty only); by default it uses a test
                 folder of its own, kept between runs, in
                 ~/.local/share/bach-hands-on
  --fresh        empty that test folder first (--tty only)
  --terminal T   which terminal to open, default the first found of kitty,
                 alacritty, wezterm and foot; foot needs --tty (it wants a
                 wl_output, and the window mode offers none yet)
  --hardware-gl  let the terminal, and all you start in it, draw with the GPU;
                 that is so by itself with --tty, but not with --draw cpu or
                 --safe-mode, where Bach takes no pictures of the GPU
  --software-gl  make them draw without the GPU; that is so by itself in the
                 window mode and with --draw cpu or --safe-mode
  --no-build     use the release build that is there
TEXT
}

refuse() {
  echo "$1"
  exit 2
}

tty_mode=0
minutes=""
safe=0
draw=""
own=0
fresh=0
terminal=""
software_gl=""
build=1
while [ $# -gt 0 ]; do
  case "$1" in
  --tty) tty_mode=1 ;;
  --minutes)
    [ $# -ge 2 ] || { usage; exit 2; }
    minutes="$2"
    [ -n "$minutes" ] || { usage; exit 2; }
    shift
    ;;
  --safe-mode) safe=1 ;;
  --draw)
    [ $# -ge 2 ] || { usage; exit 2; }
    case "$2" in auto | cpu | gpu) draw="$2" ;; *) usage; exit 2 ;; esac
    shift
    ;;
  --own-settings) own=1 ;;
  --fresh) fresh=1 ;;
  --terminal)
    [ $# -ge 2 ] || { usage; exit 2; }
    terminal="$2"
    shift
    ;;
  --hardware-gl) software_gl=0 ;;
  --software-gl) software_gl=1 ;;
  --no-build) build=0 ;;
  -h | --help)
    usage
    exit 0
    ;;
  *)
    usage
    exit 2
    ;;
  esac
  shift
done

if [ -n "$minutes" ]; then
  case "$minutes" in *[!0-9]*) usage; exit 2 ;; esac
  [ "${#minutes}" -le 4 ] || refuse "--minutes takes 1 to 1440"
  minutes=$((10#$minutes))
  if [ "$minutes" -lt 1 ] || [ "$minutes" -gt 1440 ]; then
    refuse "--minutes takes 1 to 1440"
  fi
fi
if [ "$tty_mode" = 0 ] && { [ "$safe$own$fresh" != "000" ] || [ -n "$draw$minutes" ]; }; then
  refuse "--minutes, --safe-mode, --draw, --own-settings and --fresh go with --tty"
fi
if [ "$own" = 1 ] && [ "$fresh" = 1 ]; then
  refuse "--fresh empties the test folder; it does not go with --own-settings"
fi

if [ -z "$software_gl" ]; then
  software_gl=1
  if [ "$tty_mode" = 1 ] && [ "$safe" = 0 ] && [ "$draw" != cpu ]; then
    software_gl=0
  fi
fi

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 1
guide="$root/scripts/hands-on.md"
[ -f "$guide" ] || { echo "the guide $guide is missing"; exit 1; }

case "$terminal" in
'')
  for t in kitty alacritty wezterm foot; do
    [ "$t" = foot ] && [ "$tty_mode" = 0 ] && continue
    command -v "$t" >/dev/null && { terminal="$t"; break; }
  done
  [ -n "$terminal" ] || refuse "no terminal found: install kitty, alacritty or wezterm (foot works only with --tty)"
  ;;
kitty | foot | alacritty | wezterm)
  command -v "$terminal" >/dev/null || refuse "$terminal is not installed"
  if [ "$terminal" = foot ] && [ "$tty_mode" = 0 ]; then
    refuse "foot does not start in the window mode, which offers no wl_output yet; use kitty, alacritty or wezterm, or --tty"
  fi
  ;;
*) refuse "--terminal takes kitty, foot, alacritty or wezterm" ;;
esac

if [ "$tty_mode" = 1 ]; then
  case "$(tty)" in /dev/tty[0-9]*) ;; *) refuse "--tty runs from a text console (Ctrl+Alt+F3), not from a terminal window" ;; esac
  if [ -z "${XDG_RUNTIME_DIR:-}" ] || [ ! -d "$XDG_RUNTIME_DIR" ]; then
    refuse "XDG_RUNTIME_DIR is not set; log in on the console normally"
  fi
elif [ -z "${WAYLAND_DISPLAY:-}" ] && [ -z "${DISPLAY:-}" ]; then
  refuse "no desktop session here; use --tty on a text console"
fi

if [ "$build" = 1 ]; then
  cargo build --release --locked -p bach-core -p bachctl -p bach-guard -p bach-lock -p bach-logout -p bach-wm -p bach-map -p bach-crab -p bach-power -p bach-screenshot -p bach-settings || exit 1
  if [ "$tty_mode" = 1 ] && command -v Xwayland >/dev/null; then
    if ! cargo xtask satellite; then
      if [ -x "$root/target/release/bach-xwayland-satellite" ]; then
        echo "going on with the bach-xwayland-satellite that was built before"
      else
        echo "going on without a new bach-xwayland-satellite; Bach uses what it finds in PATH"
      fi
    fi
  fi
fi
bin="$root/target/release"
if [ ! -x "$bin/bach" ] || [ ! -x "$bin/bachctl" ]; then
  echo "no release build of bach and bachctl"
  exit 1
fi

case "$HOME" in /*) ;; *) refuse "HOME is not an absolute path" ;; esac
out="$HOME/bach-hands-on-$(date +%Y%m%d-%H%M%S)"
mkdir "$out" || exit 1
log="$out/bach.log"
git rev-parse HEAD >"$out/commit" 2>/dev/null

absolute() {
  case "$1" in /*) printf '%s' "$1" ;; *) printf '%s' "$2" ;; esac
}
bach_env=(env PATH="$bin:$PATH")
if [ "$tty_mode" = 1 ]; then
  icons="$(absolute "${XDG_DATA_HOME:-}" "$HOME/.local/share")/bach/icons"
  if [ -L "$icons" ] || [ ! -e "$icons" ]; then
    mkdir -p "$(dirname "$icons")" && ln -sfnT "$root/share/bach/icons" "$icons" ||
      echo "could not link $icons to Bach's icons; the bar shows only its drawn ones"
  fi
  for piece in applications/bach-settings.desktop icons/hicolor/scalable/apps/bach-settings.svg; do
    entry="$(absolute "${XDG_DATA_HOME:-}" "$HOME/.local/share")/$piece"
    if [ -L "$entry" ] || [ ! -e "$entry" ]; then
      mkdir -p "$(dirname "$entry")" && ln -sfnT "$root/share/$piece" "$entry" ||
        echo "could not link $entry; a launcher may not show the settings window, but \`bach-settings\` starts it"
    fi
  done
  portals="$(absolute "${XDG_DATA_HOME:-}" "$HOME/.local/share")/xdg-desktop-portal"
  ours="$root/share/xdg-desktop-portal/bach-portals.conf"
  if ! cmp -s "$ours" "$portals/bach-portals.conf"; then
    fresh_portals=""
    if mkdir -p "$portals" && fresh_portals="$(mktemp "$portals/.bach-portals.XXXXXX")" &&
      cat "$ours" >"$fresh_portals" && chmod 644 "$fresh_portals" &&
      mv -fT "$fresh_portals" "$portals/bach-portals.conf"; then
      echo "put bach-portals.conf into $portals; only a Bach session reads it"
    else
      [ -n "$fresh_portals" ] && rm -f "$fresh_portals"
      echo "could not put bach-portals.conf into $portals; screen sharing will not work"
    fi
  fi
  "$root/scripts/portal-chooser.sh" "$(absolute "${XDG_CONFIG_HOME:-}" "$HOME/.config")" \
    "$bin/bachctl" "$root/share/xdg-desktop-portal-wlr/Bach"
fi
if [ "$own" = 1 ]; then
  config_home="$(absolute "${XDG_CONFIG_HOME:-}" "$HOME/.config")"
  state_home="$(absolute "${XDG_STATE_HOME:-}" "$HOME/.local/state")"
else
  test_home="$(absolute "${XDG_DATA_HOME:-}" "$HOME/.local/share")/bach-hands-on"
  if [ "$fresh" = 1 ] && [ -d "$test_home" ]; then
    rm -r "$test_home" || exit 1
  fi
  config_home="$test_home/config"
  state_home="$test_home/state"
  if [ "$tty_mode" = 1 ]; then
    mkdir -p "$config_home/bach" "$state_home" || exit 1
    if [ ! -e "$config_home/bach/config.kdl" ]; then
      printf 'version 1\nwindow-manager none\n' >"$config_home/bach/config.kdl" || exit 1
    fi
    bach_env+=(XDG_CONFIG_HOME="$config_home" XDG_STATE_HOME="$state_home")
  fi
fi
export BACH_SETTINGS="$config_home/bach/config.kdl"
export BACH_WM_SETTINGS="$config_home/bach/wm.kdl"
export BACH_MAP="$bin/libbach_map.so"
export BACH_BLACKBOX="$state_home/bach/blackbox"

log_most=$((4 * 1024 * 1024))
keep_small() {
  local size
  size="$(stat -c %s "$1" 2>/dev/null)" || return 0
  [ "$size" -gt "$log_most" ] || return 0
  if tail -c "$log_most" "$1" 2>/dev/null >"$1.new" && mv -f "$1.new" "$1.old"; then
    : >"$1"
  else
    rm -f "$1.new"
  fi
}

bach_pid=""
term_pid=""
cleanup() {
  [ -n "$term_pid" ] && kill "$term_pid" 2>/dev/null
  [ -n "$bach_pid" ] && kill "$bach_pid" 2>/dev/null
  wait 2>/dev/null
  keep_small "$log"
  keep_small "$out/terminal.log"
  if [ "$tty_mode" = 1 ]; then
    for f in blackbox blackbox.old; do
      [ -f "$state_home/bach/$f" ] && cp "$state_home/bach/$f" "$out/"
    done
  fi
  echo "Bach's log and what the test left are in $out"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

args=()
if [ "$tty_mode" = 1 ]; then
  args=(--tty)
  [ -n "$minutes" ] && args+=(--for $((minutes * 60)))
  [ "$safe" = 1 ] && args+=(--safe-mode)
  [ -n "$draw" ] && args+=(--draw "$draw")
  echo "Bach takes the screens${minutes:+ for $minutes minutes}. Ctrl+Alt+Backspace ends it."
fi

"${bach_env[@]}" "$bin/bach" "${args[@]}" >>"$log" 2>&1 &
bach_pid=$!

socket=""
for _ in $(seq 100); do
  socket="$(sed -n 's/.*Wayland clients can connect to \(wayland-[0-9]*\).*/\1/p' "$log" | head -n 1)"
  [ -n "$socket" ] && break
  kill -0 "$bach_pid" 2>/dev/null || break
  sleep 0.1
done
if [ -z "$socket" ]; then
  echo "Bach did not open a Wayland socket; its log:"
  cat "$log"
  exit 1
fi

rc="$out/shell-rc"
cat >"$rc" <<RC
[ -f ~/.bashrc ] && . ~/.bashrc
export PATH=$(printf '%q' "$bin"):"\$PATH"
guide() { less -R $(printf '%q' "$guide"); }
echo
echo "This shell runs inside Bach on $socket. Type 'guide' to read the guide again."
[ "$tty_mode" = 1 ] && echo "Bach's settings file: \$BACH_SETTINGS, the window manager's: \$BACH_WM_SETTINGS"
[ "$safe" = 1 ] && echo "Bach runs in safe mode: it ignores that file and the kept changes."
RC
inner="less -R '$guide'; exec bash --rcfile '$rc' -i"

term_env=(env -u DISPLAY -u LIBGL_ALWAYS_SOFTWARE WAYLAND_DISPLAY="$socket" XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-}")
[ "$software_gl" = 1 ] && term_env+=(LIBGL_ALWAYS_SOFTWARE=1)
case "$terminal" in
kitty) cmd=(kitty --title "Bach hands-on" -o remember_window_size=no -o initial_window_width=100c -o initial_window_height=40c bash -c "$inner") ;;
foot) cmd=(foot --title "Bach hands-on" --window-size-chars=100x40 bash -c "$inner") ;;
alacritty) cmd=(alacritty --title "Bach hands-on" -e bash -c "$inner") ;;
wezterm) cmd=(wezterm start --always-new-process -- bash -c "$inner") ;;
esac

started=0
opened() {
  "${term_env[@]}" "${cmd[@]}" >>"$out/terminal.log" 2>&1 &
  term_pid=$!
  started=$SECONDS
}

if [ "$tty_mode" = 0 ]; then
  echo "Bach runs on $socket; the terminal opens in its window. Close Bach's window or press Ctrl+C here to stop."
fi
opened
reopened=0
while kill -0 "$bach_pid" 2>/dev/null; do
  keep_small "$log"
  keep_small "$out/terminal.log"
  if [ -n "$term_pid" ] && ! kill -0 "$term_pid" 2>/dev/null; then
    wait "$term_pid" 2>/dev/null
    term_pid=""
    if [ $((SECONDS - started)) -lt 5 ]; then
      if [ "$reopened" -gt 0 ]; then
        reopened=20
        continue
      fi
      echo "the terminal ended at once; its log:"
      cat "$out/terminal.log.old" "$out/terminal.log" 2>/dev/null | tail -n 50
      exit 1
    fi
    if [ "$tty_mode" = 1 ] && [ "$reopened" -lt 20 ]; then
      reopened=$((reopened + 1))
      opened
    fi
  fi
  sleep 1
done
wait "$bach_pid"
code=$?
bach_pid=""
echo "bach ended with code $code: $(cat "$log.old" "$log" 2>/dev/null | tail -n 1)"
exit "$code"
