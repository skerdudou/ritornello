**Nothing to do** — replace the binaries. A device on 0.3.0 updates from the
page, with "Offer prereleases" ticked.
<!-- Line 1 is checked by scripts/release-notes-guard.sh: it must open with
     "**Action required** — <what to do by hand>" when a systemd unit, a polkit
     rule, the updater or the mount helper changed since the previous release,
     or when the bootstrap PROTOCOL_VERSION or a contract major moved (wire
     break: install the core and every plugin together). -->

**Ritornello 0.3.1-beta.1 — YouTube covers, M.A.L.P., and a sleep timer that stops with the track.**

## What's new since 0.3.0

- **Sleep timer** — "After the track" goes to standby as soon as the track ends, instead of fading out over the next one.
- **Web streaming** — YouTube covers are back: the folder's, each track's, and the one shown while playing. YouTube now answers png or webp pictures; they are kept as they are, so a folder may hold `cover.png`. A webp cannot go inside an m4a: it is put beside the file.
- A Mix, which has no picture of its own, takes its first video's.
- An mp3 keeps its YouTube address when its cover is put inside.
- "Failed to fetch" no longer stays on the page once the connection is back, and a failed yt-dlp download says why.
- **Files** — a downloaded m4a or mp3 shows its YouTube link while it plays.
- **MPD clients (M.A.L.P.)** — playing a playlist's track plays that track, not the source's last preset; the play button works after a stop.
- Covers for songs without an album (the title stands in for it), and an elapsed time that no longer restarts every 30 s on a stream.

Tracks already downloaded are not changed: download them again to get their cover.

## What this release carries

Only the components that changed since the previous release. A component
missing from the assets below is unchanged, not removed.

The version in an attached file's name is that **component's** own version,
not this release's tag. Only `ritornello-plugins-<version>`, the bundle of
every plugin, is named after this release's own tag.

## Architectures

- `armv7` — Raspberry Pi 2 and similar, the reference hardware.
- `x86_64` — PC/server; the target this project's tests and end-to-end
  journeys run on.
- `arm64` — Pi 3/4/5 class. **Cross-compiled but never started on hardware**,
  for lack of a device to try it on.
