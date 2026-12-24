**Nothing to do** — replace the binaries. A device on 0.3.1-beta.2 updates from the
page, with "Offer prereleases" ticked.
<!-- Line 1 is checked by scripts/release-notes-guard.sh: it must open with
     "**Action required** — <what to do by hand>" when a systemd unit, a polkit
     rule, the updater or the mount helper changed since the previous release,
     or when the bootstrap PROTOCOL_VERSION or a contract major moved (wire
     break: install the core and every plugin together). -->

**Ritornello 0.3.1-beta.3 — clearer downloads, covers inside m4a files, and a clear version number.**

## What's new since 0.3.1-beta.2

- **Web streaming** — "Inside the file" now works for an m4a downloaded from a YouTube list: its cover goes in as a jpeg instead of being put beside the file.
- A download says what it holds before it starts, and its overall progress while it runs; a long one is folded.
- A click outside the download window no longer closes it and loses what was typed.
- **Updates card** — it names the release the device is up to date with, then the core's own version, and says when the release did not change the core.
- The release notes link opens the newest release's notes.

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
