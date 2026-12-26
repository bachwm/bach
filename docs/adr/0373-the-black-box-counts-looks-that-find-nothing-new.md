# 0373: The black box counts looks that find nothing new

Status: Accepted

## Context

The black box keeps at most 8 MiB (ADR 0045). Bach looks at the monitors every 5 seconds, and each look was written down whole, with every mode of every monitor. The whole output model followed every 10 seconds. On a laptop with three screens that came to 3.5 MB in the first 34 minutes, so the black box reached back between 40 and 80 minutes. Nearly all of it said the same thing again.

Bach now runs until it is ended (ADR 0371). Someone who looks at the recording once a day, or the morning after a fault, has to find the hours in between.

## Decision

- **A look that finds what the look before it found is counted, not written.** This holds only while nothing else reached the output model in between. The answer to the first look after a plug, a finished command, a console switch or a sleep is always written whole, also when it equals the last one.
- **The count is written as a record of the kind `quiet`**, such as `12 looks at the monitors found nothing new, the last ScanId(84)`: about once a minute, before the next event that is written, and when Bach stops, also when it stops with a failure. It is the sign of life. The count is written at the first chance 50 seconds after the last one or the last look written whole, so that no full minute goes by between two such records while looks are answered every 5 seconds. A minute with no `quiet` record and no other event is a minute in which no look was answered.
- **Each look that is sent off is still written, as a `command`**, before it is made. If Bach dies in one, the recording ends with it.
- **The model is written down when it changed, looked at every 10 seconds, and every 30 minutes even when it did not.** What moves with each look (its number and time, and whether the answer to a look just sent off is still to come) is no change. A look that is still unanswered when the next one is due is a change. The half-hourly record gives each file of the recording a full picture of the screens.
- **When records were lost, the next look, the next count and the next model are written whole.** Otherwise a count could refer to a record that never reached the disk. Each count therefore goes to the writer in two forms, short and with everything the counted looks found. Only the writer knows what reached the disk, also for a count that waited behind a write that then failed, so it is the writer that picks the full form for the first count after a loss. It does the same for the first count in each new file, so that a file can be read when the one before it is gone.
- The size, the format and every other kind of record stay as they are. The `smooth` lines are not joined: each speaks of its own minute.

## Consequences

- The same 34 minutes come to about 0.2 MB, half of it from the start and the plugging. A quiet minute takes about 2.5 kB, so the black box reaches back one to two days instead of about an hour. A day with much plugging reaches back less far.
- After a crash, up to a minute of looks can stand there as sent off with no answer. They were answered; only their count was not written yet. An answer that does not come shows within about 15 seconds as a model that waits for a look with the next one already due.
- A change of the model that comes and goes within 10 seconds is seen only in its events, as before.

## In plain words

Bach's recording of what happened used to write "the monitors are still the same", with every detail, every few seconds. That filled it in about an hour, and older entries fell out.

Now it writes that about once a minute in one short line: "12 looks at the monitors found nothing new". Anything that does change is still written in full. The recording has the same size as before, but reaches back one to two days.
