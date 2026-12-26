# 0470: bachctl crab is a small game of its own

Status: Accepted

## Context

`bachctl crab` is a small meditative game in the terminal: simple like the dinosaur game in Chrome, but with a crab, to the music of Bach's crab canon.

That canon, from the Musical Offering of 1747, is 18 bars for two voices. The second voice is the first one played from its end to its beginning. "Crab" is the old name for this.

`bachctl` is also the tool a person reaches for when something is wrong. Sound and drawing do not belong in it.

## Decision

1. **The game is a program of its own, `bach-crab`, in a crate of its own.** `bachctl crab` becomes that program. It takes the one beside `bachctl`, else the one in `PATH`, and says so when there is none. The game never talks to Bach and works in any other session too.
2. **It uses no library but `rustix`,** which the repository has already, with its `pipe` part switched on.
3. **The run has the shape of the canon.** The crab goes along the beach for 9 bars, turns round and comes back over the same ground, past the same obstacles in reverse order. Light, water and sky come back the same way.
4. **Obstacles stand where a note of the theme begins,** at least two beats apart, so that a jump fits the music. Which notes get one is drawn by lot for each run.
5. **Nobody loses.** A stumble silences the note that comes next. The same note is silent when the other voice plays it on the way back. A star in the sky stands for each note of the theme, and a silenced one goes out.
6. **The game makes the sound itself** from the notes and the lengths in `score.rs`. It holds no recording. It hands the sound to `pw-cat`, else `pacat`, else `aplay`, whichever is there and plays. Without any of them the game runs silently and says so on its first screen.
7. **The picture follows the sound.** The game knows how much sound it handed over and how much of that still waits, and moves its own clock gently to it. When the sound stops or stands still, the clock goes on alone.
8. **It draws with block characters in 24-bit colour,** or in 256 colours when the terminal does not promise more, and sends only what changed. It refuses the kernel's own console and terminals without UTF-8. ADR 0421 keeps `bachctl` to the terminal's basic colours; that does not hold for the game.

## Consequences

- One run takes a minute. An eighth note is exactly 20,000 samples of sound, so nothing drifts.
- `pw-cat` learned to take plain samples in a later version than 1.0. With an older one the game goes on to `pacat`.
- Most terminals tell when a key goes down but not when it is let go. Every jump is therefore the same height.
- When the game is killed with a signal, the terminal keeps its settings until `reset`. Leaving with `q`, Esc or Ctrl+C puts them back.
- The rules, the music and the picture are pure and have tests; only `player.rs` and `terminal.rs` touch the machine.

## In plain words

`bachctl crab` opens a small game. A crab walks along a beach while Bach's crab canon plays, turns round in the middle and walks back, just as the music does. You press space to jump. If you stumble, one note goes missing, and nothing worse happens.
