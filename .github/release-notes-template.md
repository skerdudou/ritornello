**Nothing to do** — replace the binaries. A device on 0.2.0 or on a 0.3.0
beta updates from the page once "Offer prereleases" is ticked.
<!-- Line 1 is checked by scripts/release-notes-guard.sh: it must open with
     "**Action required** — <what to do by hand>" when a systemd unit, a polkit
     rule, the updater or the mount helper changed since the previous release,
     or when the bootstrap PROTOCOL_VERSION or a contract major moved (wire
     break: install the core and every plugin together). -->

**Ritornello 0.3.0-beta.6 — the right title on a slow share, a louder lock chime, MPD clients in steps of 5, and the kind of a switched-off plugin.**

**Before rolling back generic-input to 0.2.0**, remove the lock key's binding:
the old binary would otherwise ignore every key of the remote. A rollback of
the core to 0.2.0 forgets the alarms: note them first.

## What's new since 0.3.0-beta.5

- **Files on a network share** — after "next" then "previous" on a slow share, the screen no longer shows the other track's title and cover; the enlarged cover falls back to the thumbnail when the full size cannot be read.
- **Lock chime** — louder at every level; level 2, the default, now sounds as level 4 did.
- **MPD clients (M.A.L.P.)** — volume moves in steps of 5; the speaker icon mutes and restores the volume; covers show up for album tracks.
- **Plugins page** — a switched-off plugin shows its version, and its kind once the plugin is from this release.
- **Presets** — swiped pages are as far apart as the columns, a short last page keeps its rows at the top, and the list's scrollbar sits in the margin.
- **Other** — alarm volume in steps of 5; equalizer bands packed together on a wide screen; web streaming can clear its last playback failure.

Not yet verified on a real device: everything above, the share fix in
particular, and the MPD changes with a real M.A.L.P.

## What's new since 0.2.0

- **Equalizer** — 10 bands on the Configuration page, for every source; seven presets plus your own; automatic anti-clipping compensation.
- **Remote lock & chime** — hold a key bound to "Lock (long press)" 2 s, or tap the padlock in the Player card: the remote ignores every other key.
- The displays show LOCKED / UNLOCKED; a soft chime (five to choose from, or none, with a preview, four volume levels) plays on each change.
- **MCE remote preset** — Clear is the lock key; red and green toggle random and repeat; Video, Audio and TV pick the cd, files and radio sources.
- **On a phone** — every page fits a 412 px screen; reorder lists by finger with the ⠿ handle.
- Presets as a scrolling list or swiped pages; pinch, pan and double tap on the enlarged cover; volume in steps of 5, heard while dragging.
- **Sleep timer & alarms** — a sleep timer beside the standby key (immediate, fade, end of track), with a typed duration and +15 min.
- Phone-style alarms on the config page: time, days, source, volume, optional "turn off after"; the console shows the timer and the next alarm.
- **Web streaming** — links are added from a dialog and progress in the list; every change is saved at once (no Save button).
- Keep part of a single video (cut times to the millisecond, needs ffmpeg).
- The square album art of an album track; a playlist can take the folder's `cover.jpg` alone.
- Downloaded tracks are tagged with the site's own title, author and description.
- **Files** — a track's embedded cover, tags and lyrics now follow every track change; a cover on a slow share is retried, and the title stays right when the share drops.
- **MPD clients** — volume in steps of 5, mute that restores, covers for album tracks.
- **Other** — an **auto** theme that follows the system; a switched-off plugin shows its version and kind; the empty Length column of files is gone.
- The journal names who asked for an update; French, German, Spanish and Italian cover the new texts.

Never tried on the Pi: the equalizer, the remote lock and its chime, the sleep
timer and alarms, the phone pages on a real phone, the web streaming add
dialog, the embedded-cover and slow-share fixes, the MPD changes (see
docs/installation.md, "What has not been verified").

## What this release carries

This release carries the components whose own version moved since the
previous one. When the bootstrap `PROTOCOL_VERSION` or the product's major changed, every
component moved; when a wire contract's major changed, the core and every
plugin that speaks it moved (the release script refuses a break that left one
of them on its old number). A component missing from the assets below is
unchanged, not removed — do not read its absence as a regression.

**If a shared crate changed** (`ritornello-proto`, `ritornello-i18n`,
`ritornello-plugin-sdk`, `ritornello-updater`) compatibly, nothing was
republished for it: devices install on version inequality alone, so a
component only reaches them under a new number. If the fix must reach a
plugin, that plugin's version must have been bumped by hand in the same
commit.

The version in an attached file's name is that **component's** own version,
not this release's tag: `ritornello-plugin-radio-0.2.1-<arch>.tar.gz` says
nothing about the tag it ships under. Only `ritornello-plugins-<version>`,
the bundle of every plugin, is named after this release's own tag.

**Never delete a release that still holds some component's current
archive.** The appliance goes back to fetch, from there, the components that
have not changed since.

## Architectures

- `armv7` — Raspberry Pi 2 and similar, the reference hardware.
- `x86_64` — PC/server; the target this project's tests and end-to-end
  journeys run on.
- `arm64` — Pi 3/4/5 class. **Cross-compiled but never started on hardware**,
  for lack of a device to try it on.
