# 0053: Bach follows no link to a file it owns

Status: Accepted

## Context

Bach owns two files in `$XDG_STATE_HOME/bach`: the copy of the settings that worked (ADR 0044) and the memory of where the screens sat (ADR 0052). It writes both the same way: a new file beside the old one, then a rename over the old one.

ADR 0052 rule 3 decided, for the memory, that a link at the file's place is not followed: a rename would replace the link itself, and whoever put the link there would lose what it pointed at, perhaps a disk that is not there at the moment. The settings copy was built earlier and still read through a link. A link that led nowhere looked like "no copy yet", and the first settings that worked were then written over the link.

The lock files and the files a write is prepared in never followed links (ADR 0044 rule 4).

## Decision

1. **One rule for every file Bach owns.** A link at the place of such a file is neither followed nor replaced, whether it leads to a file or nowhere. Bach reads these files without following a link, and looks before every write: the look is part of the one step that both the copy and the memory are written with, taken while the writer holds the file's lock. So a link that someone puts there while Bach runs is left alone too. When Bach cannot tell what sits there, because the look itself fails for another reason than "nothing is there", it does not write either.

2. **The settings copy.** With a link where the copy belongs, there is no copy to fall back on: a mistake in the settings file brings the built-in settings, and Bach says that a link sits where the copy belongs instead of saying that nothing is kept. Settings that worked are not kept in that run, and Bach says why there too. The link and what it points at are left as they are.

3. **The settings file is not such a file.** Bach never writes `config.kdl`, and people keep it in a folder of their own with a link to it. It is still read through a link.

4. **The warning about a late last write says what Bach knows.** When Bach stops, it waits 2 seconds for the last write of the memory (ADR 0052 rule 4). When that time is over, the record may already be in place with only the flush of the folder outstanding, or it may land a moment later. So Bach says that the last change may not have been written down, not that it is missing.

## Consequences

- ADR 0044 rule 4 gains this for the copy itself; nothing else of it changes.
- Between the look and the rename someone could still put a link there. The rename then replaces that link. Bach's folder is for its owner only, so this takes the owner's own doing in that instant, and nothing of Bach's is lost by it.
- Tests in `bach-core`: a link where the copy belongs is not read, also when it leads to a good copy; the fallback says that a link is in the way; keeping refuses, and the link and its target stay. A link put where the memory belongs after Bach has written it once, leading nowhere or to a good record, is not written over, and nothing is left under the staging name. A place that cannot be looked at is not written to.

## In plain words

Bach keeps two small files of its own: a copy of your last good settings, and where your screens sat.

If you put a link in the place of one of them, Bach now leaves it alone. It does not read through it, and it does not replace it with a file. It tells you once that a link is in the way.

Your settings file is different. You may keep it anywhere and link to it; Bach only reads it.
