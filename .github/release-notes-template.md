**Nothing to do** — replace the binaries. A device on 0.3.1-beta.1 updates from the
page, with "Offer prereleases" ticked.
<!-- Line 1 is checked by scripts/release-notes-guard.sh: it must open with
     "**Action required** — <what to do by hand>" when a systemd unit, a polkit
     rule, the updater or the mount helper changed since the previous release,
     or when the bootstrap PROTOCOL_VERSION or a contract major moved (wire
     break: install the core and every plugin together). -->

**Ritornello 0.3.1-beta.2 — downloading a long YouTube list.**

## What's new since 0.3.1-beta.1

- **Full share** — a download stops at once and says the share is full, or that the quota of its NAS account is reached, instead of failing on every remaining track with yt-dlp's words.
- **YouTube refusals** — a track refused for the moment ("Requested format is not available", "Sign in to confirm you're not a bot") is tried again, twice.
- **Starting a list again** — tracks already there in the format asked (mp3 or m4a) are skipped: only the missing ones are downloaded.
- Partial files of a failed track are removed.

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
