# Installation and operations

## Portability

Nothing in the code is specific to the Raspberry Pi: the remote control
goes through `evdev` (the generic Linux input API, not GPIO), sound through
ALSA/mpv, IPC through Unix sockets — all of which run on any Linux, x86_64
and ARM alike. The Pi 2 is this project's historical reference hardware,
not a technical constraint — the examples below merely illustrate it.

## Installing on a device, without building anything

Everything is installed, updated and removed from your own computer by one
program, `ritornello-install`, which talks to the device over ssh. It is
built for five systems and has releases of its own, apart from the product's:
the newest installer is always at
`https://github.com/skerdudou/ritornello/releases/download/installer/<file>`,
whatever the product's own releases are doing (the README links exactly
these). Take the file for yours:

| Your computer | File |
|---|---|
| Windows (64-bit) | `ritornello-install-x86_64-pc-windows-msvc.zip` |
| macOS, Apple Silicon (M1 and later) | `ritornello-install-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `ritornello-install-x86_64-apple-darwin.tar.gz` |
| Linux or WSL, x86_64 | `ritornello-install-x86_64-unknown-linux-musl.tar.gz` |
| Linux, 64-bit ARM | `ritornello-install-aarch64-unknown-linux-musl.tar.gz` |

The Linux builds are linked statically against musl, so they do not
depend on the distribution's C library — not yet measured on an old one. The
`SHA256SUMS` beside them lists each of these files, if you want to check the
download.

The installer prints its own number on its first line (and at the top of
`--help`; `--version` is not for that, it selects the product release to
install). When the release list it reads anyway shows a newer installer, it
says so in one line on stderr — with the link for your system — and carries
on. It never updates itself: it is an unsigned program that runs commands as
root on your device, so replacing it stays a step you take. An older installer
is found among the numbered releases, `installer-vX.Y.Z`, on the project's
releases page.

Then, in a terminal, in the directory where you extracted it:

    ./ritornello-install --host dietpi@192.168.0.57      # macOS, Linux, WSL
    .\ritornello-install.exe --host dietpi@192.168.0.57  # Windows

Without other arguments it asks what to install, and fetches every archive
it needs from GitHub itself, checking each against the release's
`SHA256SUMS`. The [Deploying](#deploying) section below describes the same
program in detail — its screens, its options, removal.

Running it again is safe and cheap: what the device already has at the
release's version is neither downloaded nor placed again, and on a device
that is entirely up to date the program says so and stops — no sudo
password, no archive downloaded (only the release list, its inventory and
its `SHA256SUMS`), and the radio keeps playing. When only some of it
changed, only that is fetched and placed (the service is still stopped and
restarted around it). To place everything again anyway — a unit or a rule
changed by hand — use `--reinstall`, or "Repair" on the first screen.

**`--version`.** Without it, the newest final release is installed — or,
while the project has published prereleases only, the newest prerelease.
Name a tag (`--version v0.2.0-beta.2`) to install that release instead;
in a terminal, a screen also offers the choice.

**What the device needs**: an ssh server, an account allowed to use `sudo`,
and a Debian-like system — GNU coreutils, util-linux and systemd; the exact
list is under [Deploying](#deploying), and a busybox-only system is not
supported. Debian, Raspberry Pi OS and DietPi qualify as installed. Nothing
is compiled on the device. The device also needs the `ca-certificates`
package (see [Certificates for HTTPS](#certificates-for-https)): the installer
refuses to install or update without it.

**On your computer**, an `ssh` client:

- **Windows** ships one (the OpenSSH client, an optional feature turned on
  by default since Windows 10 1809). There, ssh cannot keep one connection
  open for several steps, so **without an ssh key it asks for your password
  at each step**. Setting up a key once (`ssh-keygen`, then add the public
  key to `~/.ssh/authorized_keys` on the device) avoids that. Windows
  SmartScreen may warn about an unsigned program on first launch: "More
  info", then "Run anyway".
- **macOS** ships one. The program is not signed by Apple, so the first
  launch is refused until the quarantine mark the browser put on it is
  removed: `xattr -d com.apple.quarantine ./ritornello-install`.
- **Linux** distributions ship one, or it is the `openssh-client` package.

## Building

The web interface is a SPA (Vue 3 + shadcn-vue) embedded into the core
binary: **Node 20+** is therefore a development prerequisite, where `cargo`
used to be enough. The reference procedure is `deploy/build.sh`, which
always runs the three steps in this order:

    ./deploy/build.sh                 # npm, then cargo x86_64, then cross ARM
    TARGET=aarch64-unknown-linux-gnu ./deploy/build.sh

The npm build runs only once: its output is read at compile time by both
cargo steps. This is what lets `cross` work with a Docker image that has no
Node.

A `cargo build` run on its own, without building the UI first,
**succeeds**: a placeholder is embedded instead, and the served page
invites you to run `npm run build --workspaces`. This is not a failure.
The tests (`cargo test --workspace`) stay green in that situation; on the
browser side, `npm test --workspaces` covers the UI and `npm run e2e -w app`
the full journeys (see [development.md](development.md)).

The workspace compiles natively for the architecture of the machine
running the command (x86_64 on a typical Linux PC/server), and for ARM by
cross-compilation with [`cross`](https://github.com/cross-rs/cross) (which
needs Docker):

    # Native (e.g. x86_64) — also used for tests during development
    cargo build --workspace
    cargo test --workspace

    # ARM cross-compilation (e.g. Raspberry Pi 2, 32-bit)
    cargo install cross --locked
    cross build --release --workspace --target armv7-unknown-linux-gnueabihf

Both paths are exercised on every project change. Other ARM targets are
possible with `cross`: `aarch64-unknown-linux-gnu` (64-bit ARM boards, Pi
3/4/5 class — untested on this project for lack of hardware, but with no
reason not to work).

## Installing from a release

Pushing a tag `vX.Y.Z` builds a **draft** GitHub release carrying prebuilt
archives, one per architecture and per component:
`ritornello-core-<version>-<arch>.tar.gz`, `ritornello-plugins-<version>-<arch>.tar.gz`
(every bundled plugin together) and one
`ritornello-plugin-<name>-<version>-<arch>.tar.gz` per plugin, for installing
or upgrading a single one. `<version>` is not one number shared by the whole
release: the core's archive and each plugin's own archive carry **that
component's own** version, which moves only when that component changes,
while the all-plugins bundle carries the release's own number. There is
nowhere else to look it up — read it where it already sits, in the name of
the file attached to the release page. The release also carries
`catalogue.json`, a description (kind and one-line summary) of every
installable component, read by the "Add a plugin" dialog —
not a per-architecture archive, so there is only one, whatever the
architecture. The workstation installer is not attached to these releases:
it has its own (see
[Installing on a device, without building anything](#installing-on-a-device-without-building-anything)
and [Publishing the installer](#publishing-the-installer)).
A single `SHA256SUMS` covers every archive of the release, plus
`catalogue.json` and `inventory.json`, whatever the architecture. A release is
installed with
`ritornello-install`, the same program `deploy.sh` runs against a local
directory built like a release (see [Deploying](#deploying) below); an
archive is for putting a specific tagged version onto a device with no
build toolchain at all.

**Before tagging, whatever the tag — finished or prerelease: remove the
`next` marks from the section headers of
`crates/ritornello-proto/tests/wire-fingerprint.txt`**, in the commit that
prepares the release. A mark says a contract version is still being written;
the release publishes it, so `scripts/changed-components.sh` refuses the
release while any mark remains (and refuses a published section changed under
its published version). The refusal comes from the tag-gated `publish` job,
after every build has run: the mark is cheaper to remove before the tag than
after it.

If one architecture leg of the `release` job fails on a tag (a runner hiccup), the
draft is not created: use "Re-run failed jobs" on that workflow run
rather than pushing the tag again.

**A draft is not yet a release, and pushing the tag is therefore not the
last step.** The workflow deliberately stops at a draft — publishing is the
green light, and the notes are read before anything can install from them —
so the gesture ends with a human publishing it:

```sh
gh release edit vX.Y.Z --draft=false     # or the "Publish release" button
```

Until that happens, **no device can see it at all**: GitHub lists drafts
only to a reader holding push access, and the core polls with no token, so
what the update card reports is "No release published yet" — correctly, and
indistinguishably from a repository that has never released anything. A tag
pushed, a green workflow and 37 attached archives are not evidence a device
can reach any of it. If a device says nothing is published, look first at
whether the release is still a draft.

**The first release built with reqwest 0.13 must say, in its notes, that
the device needs `ca-certificates`** (`sudo apt install ca-certificates`):
from that release on, the core and the plugins trust the device's own
certificate store, and a device updated from the page without it loses every
HTTPS request, the update check included (see [Certificates for
HTTPS](#certificates-for-https)). `scripts/release-notes-guard.sh` does not
catch this — it watches units, polkit rules, the updater and the mount
helper only — so reviewing the draft is where it is checked.

Six different numbers are at play here, and they answer six different
questions. The **product number** — `vX.Y.Z`, the git tag — names the
release and carries the generation: `0.2.7` is the seventh delivery of the
`0.2` generation. Each shipped component (the core, each plugin) declares
**its own** version, so a fix confined to one plugin does not
renumber everything else and does not make the updater think ten unrelated
components changed too. The **contract versions**, a third number, are the
wire compatibility between the core and a plugin (see
[plugins.md](plugins.md)): one `major.minor` per wire contract (`source`,
`display`, `input`, `metadata`, `admin`), whose major moves at a break of that
contract and whose minor at a compatible addition, plus the bootstrap
`PROTOCOL_VERSION` that guards the announcement's own format (it moves at a
break of that format, or when a contract is added). They do not move
on every release, nor with every component's own patch bumps. Only the **major** ties
the core, the plugins and the language packs to the product number: an
unchanged component may keep a number from an earlier minor (`0.2.4` inside
product `0.3.0`), and it may never carry a number from a release that does
not exist yet (`0.4.0` inside `0.3.0` is refused). Before 1.0 the major stays
`0`, so nothing forces republishing everything; what keeps the core and the
plugins in step is the contract rule below: a break of a wire contract must
move the core and every plugin that speaks it.

The **fourth number** belongs to a root-privileged companion
(`ritornello-files-mount`, see [plugins.md](plugins.md)). It is its own
independent version number, like `PROTOCOL_VERSION`: it answers "did the root
helper change?", is never shown in the UI, is tied to neither the product's
major nor its prerelease suffix, and moves only when the companion
itself changes. That is what lets an unchanged companion keep its number
across every release, so that updating `files` from the web UI never sends
the operator to `ritornello-install` for nothing: only that program can place
the companion.

The **fifth number** is the workstation installer's own, in
`crates/ritornello-install/Cargo.toml`. It names the tag `installer-vX.Y.Z` of
a publication channel of its own, is always a finished `X.Y.Z`, is tied to
neither the product's major nor its suffix, and moves only when the installer
itself changes. No device ever fetches the installer, so nothing compares it
for equality, and a person simply takes the newest.

The **sixth number** is the privileged updater's, in
`crates/ritornello-updater/Cargo.toml`: the crate that builds
`ritornello-update`, the binary root runs to place what the page installs. It
travels inside the core's archive, but only `ritornello-install` places it, and
the core compares this number, for equality, with the one the installer
recorded before updating itself from the page (see [The core updates itself
only while its root files stay](#the-core-updates-itself-only-while-its-root-files-stay)).
Its bytes could not serve: they differ at every build even when its code does
not. It is a finished `X.Y.Z`, tied to neither the product's major nor its
suffix, and moves only when that crate changes — `scripts/changed-components.sh`
refuses a release that changed the crate, its tests included, without moving
it.

The release gesture, then: bump the version of whichever component you
changed, and tag with the next product number. The workflow publishes
exactly the components whose declared version moved since the release the
tag is measured against (a finished tag against the previous finished
release, a prerelease tag against the previous published release,
prereleases included: see [Publishing a prerelease](#publishing-a-prerelease);
`scripts/changed-components.sh`, run from a development
machine against an arbitrary ref — see [What has not been
verified](#what-has-not-been-verified) below for how much of this has
actually been exercised). Forgetting to bump a component's version is not a
silent no-op: that component ships nothing this release, and if *no*
component moved the script exits 2 and fails the job loudly rather than
publishing an empty release that looks like success.

**What republishes, and what does not.** A device decides what to install
by comparing versions and nothing else, so an archive rebuilt under its old
number is fetched by nobody. The script therefore does not republish a
component whose current binary still works with the new core. A component
is published when

1. its own version moved (its code changed, as always);
2. the bootstrap `PROTOCOL_VERSION` changed: the announcement's own format
   broke, or a contract was added (an older core cannot read a contract name
   it does not know), so old binaries can no longer be read. Every component that links
   `ritornello-proto` (the core and the plugins; not a companion, which
   depends on no shared crate, nor a language pack, which is data) **must**
   have moved its version, and the script refuses the release, naming those
   that did not;
3. a wire contract's **major** changed: a break of that contract. The core and
   every plugin that speaks it **must** have moved, and the script refuses the
   release naming those that did not. "Speaks" is read from the plugin's
   `[package.metadata.ritornello]` table (`kinds`, and `admin = true`), through
   `scripts/packaging.py speaks`. A plugin that does not speak the contract is
   not asked to move. A contract's **minor** requires nothing;
4. the product's **major** changed: everything is republished.

A *compatible* change to a shared crate (`ritornello-proto`,
`ritornello-i18n`, `ritornello-plugin-sdk`, `ritornello-updater`) republishes
nothing by itself: the script prints a note on stderr. If the fix must reach
plugins, bump those plugins by hand: that is a delivery choice, not a
compatibility matter. The decision between "break" and "compatible" for the
wire is forced by a test, `crates/ritornello-proto/tests/wire_fingerprint.rs`,
which compares a sample of every wire message, section by contract, with a
committed fixture (see [development.md](development.md#the-wire-fingerprint)):
a contract's content cannot change without that contract's version going up,
unless its section is marked `next` (a version no release carried yet), which
may still change in place. The release script refuses a release that still
carries a `next` mark, or that changed a published section under its published
version.
A plugin whose contract major differs from the core's is shown "incompatible"
on the System page, naming the contract; one whose minor is newer is shown
"limited", wired and working with some features inactive.

The **first finished release** republishes everything: a finished product
refuses any prerelease component (see below), so every component still on a
beta number moves once. While only prereleases exist there is no finished
release to measure against, so a finished tag behaves as for a first release
and publishes everything; a prerelease tag is measured against the previous
prerelease, and only the first prerelease ever published carries everything.

Detection reads a single page of the GitHub releases API — one hundred
releases (`per_page=100`). A component that has not shipped a new archive of
its own within the last hundred deliveries would drop off that page and out
of the catalogue: distant at this project's pace, but not impossible, and
worth knowing about rather than discovering it the day it happens.

A published release that is still some component's home must never be
deleted, nor its attached files removed. The archive of a component that has
not changed in a long time lives only in the release where it last changed,
and that is where the device installs or repairs it from. A release is no
longer any component's home once every archive it carries, language packs
and `files-mount` included, has been republished in a later published
release. Then, to keep the list short:

- a **prerelease** may be deleted at once, and **every prerelease is deleted
  once a finished release is published**: measured against the previous
  finished release, it republishes everything its prereleases shipped, so
  none of them is anyone's home any more. A component dropped or renamed
  along the way loses its last home with them; that is accepted, since what
  replaced it ships in the finished release;
- a **finished release** is kept while it is one of the three newest
  finished releases, home or not, so that a previous stable version can still
  be installed on purpose.

Keep the git tag (`gh release delete <tag>` without `--cleanup-tag`). What a
deletion costs is installing that exact old version on purpose
(`ritornello-install --version`). A device's own rollback is not affected: it
restores the backup the updater kept, and downloads nothing.

**This is an upgrade path, not a fresh install.** The archives carry
binaries, units and polkit rules — nothing else. A language pack is never
part of a component's archive; see [Installing a language
pack](#installing-a-language-pack) below for that archive's own shape. They
do not
create the `ritornello` system user, install `mpv`/`cd-discid`/`eject`/
`cifs-utils`, create `/var/lib/ritornello` or `/mnt/ritornello`, nor enable
any unit. Extracting them
onto a virgin machine leaves a device that cannot start, and the very first
command below (`chown -R ritornello:`) fails outright for want of that user.
Prepare the device once as [Example: Raspberry Pi 2](#example-raspberry-pi-2)
describes — the packages, the audio, then a first `deploy.sh` that provisions
`/etc/ritornello`, creates the user and enables the units — and use release
archives from then on.

The common case — the core and every plugin, from a fresh download (this
section is the recipe's only home: the release notes do not repeat it):

    sha256sum -c SHA256SUMS --ignore-missing
    sudo tar --no-same-owner -C / -xzf ritornello-core-<version>-<arch>.tar.gz
    sudo tar --no-same-owner -C / -xzf ritornello-plugins-<version>-<arch>.tar.gz
    sudo chown -R ritornello: /etc/ritornello
    sudo systemctl daemon-reload && sudo systemctl restart ritornello

`--no-same-owner` is belt and braces rather than a workaround. The archives
are produced with every entry owned by `root` and `scripts/package-release.sh`
refuses to emit one that is not — but extracting as root restores whatever
ownership an archive happens to carry, so the flag also protects an operator
handed an older archive. What it protects: `/etc/polkit-1/rules.d/*.rules`
are JavaScript that `polkitd` evaluates as root, and a rules file writable by
a non-root uid is a local privilege escalation. The same reasoning covers
`/usr/local/bin/ritornello-core`, the plugin binaries, the root-run
`ritornello-media-mount` helper and the systemd units — which is why
`deploy.sh` installs every one of them `-o root -g root`.

Replacing a single plugin (an upgrade, or a fix confined to one binary) is
the same two commands with that plugin's own archive in place of the bundle.

One plugin needs a second archive and a unit enabled by hand the first time
it is installed this way — `files`. Its own archive carries only the plugin
binary; the root mount helper `ritornello-media-mount`, its unit and its
polkit rule ship in the companion archive
`ritornello-files-mount-<version>-<arch>.tar.gz` (the bundle carries both).
Installing `ritornello-plugin-files-*.tar.gz` alone leaves network shares
unable to mount. Extract the companion the same way, then:

    sudo systemctl enable ritornello-media-mount.service

Enabled, **not** started: what it is enabled for is machine boot, where it
reconciles the declared network shares (see [Network
shares](#network-shares)). `deploy.sh` does this for you; an archive cannot,
so a `files` plugin installed from a release and never enabled this way stops
reconciling shares at the next reboot, in silence.

### Installing a language pack

Not by the recipe above. A language pack's archive is **flat** —
`pack.toml` plus one `<module>.toml` per plugin it covers, no leading
path at all — because it is meant to be read by the core's own pack
reader (`crates/ritornello-core/src/langpack/archive.rs`), never
extracted directly onto a device. Running the same
`sudo tar --no-same-owner -C / -xzf ritornello-lang-<language>-<version>.tar.gz`
against it drops `pack.toml` and every module file straight into `/`,
which is not a mistake this project's own tooling ever makes and not one
this recipe should invite either.

The ordinary way to install one is from the config page, where the core
fetches, verifies and writes it itself — no privileged step at all (see
[interface.md](interface.md)). A device with no French installed simply
reads its interface in English until that gesture is made, which is the
correct and unremarkable state of a fresh install, not a fault to chase.

Installed by hand instead — for a device with no network path to
GitHub — a pack extracts into its own directory under
`/etc/ritornello/language-packs/ritornello-lang-<language>/`, replacing
whatever was there, and **never at `/`**:

    sudo mkdir -p /etc/ritornello/language-packs/ritornello-lang-<language>
    sudo tar --no-same-owner -C /etc/ritornello/language-packs/ritornello-lang-<language> \
      -xzf ritornello-lang-<language>-<version>.tar.gz
    sudo chown -R ritornello: /etc/ritornello/language-packs/ritornello-lang-<language>

The core picks it up at its next sweep of that directory (a restart, or
the same resweep an install or removal from the page already triggers);
nothing needs to be declared anywhere else for it.

### Enabling automatic updates (once, by hand)

An update can replace binaries. It can never write a
systemd unit or a polkit rule — that is what stops a forged archive from
gaining root, and it is why this feature's own installation is manual.

**On a device deployed with `deploy.sh`, it is not:** the script installs
the four files below itself, alongside the two polkit rules and the units
it already placed. Deployment over SSH is a privileged gesture by nature;
an update is not, and that asymmetry is the whole point. What follows is
for a device installed from release archives.

From a release archive of the core, extracted as described above, four
files are new:

    sudo tar --no-same-owner -C / -xzf ritornello-core-<version>-<arch>.tar.gz \
      ./usr/local/lib/ritornello/ritornello-update \
      ./etc/systemd/system/ritornello-update.service \
      ./etc/systemd/system/ritornello-rollback.service \
      ./etc/polkit-1/rules.d/52-ritornello-update.rules

The updated `ritornello.service` carries the start limit and the
`OnFailure=` line that arm the rollback, so install it too, then:

    sudo systemctl daemon-reload
    sudo systemctl restart ritornello

Without the polkit rule the page still checks and still reports, and every
install fails with `systemctl`'s own refusal, shown verbatim in the card:
`Access denied`, or `Interactive authentication required`. **It does not name
the rule that is missing** — systemctl knows nothing about which `.rules` file
would have granted the action — so if an install refuses with either of those
two sentences and this file has not been installed, that is the cause. (A
missing *unit* is a different failure and does name its file: `Unit
ritornello-update.service not found`.)
Without the `OnFailure=` line everything works and there is no safety net.

**Why a blind `sudo tar -C /` cannot clobber a configuration.** Each
archive's tree holds files only at the exact path they occupy on the
device — the binary, its systemd unit, its polkit rule —
and never `stations.toml`, `input-bindings.toml` or `plugins.toml`, the
three files that hold what an operator produced (stations added from the
browser, bindings learned, which plugins to launch). Those are structurally
absent from the tree, the same guarantee `deploy.sh` gives by never
overwriting a file that already exists (see [Deploying](#deploying)): there
is nothing to guard against, because there is nothing there to overwrite.

What an archive carries **beside** its tree, to be copied by hand rather
than extracted onto the device: the example config for the plugins that
have one (`stations.example.toml`, `media-roots.example.toml`, and so on),
and — for a single plugin's archive — `plugins.toml.fragment`, the
`[[plugin]]` block that `deploy/plugins.example.toml` would otherwise carry
for it. A plugin installed on its own has no other way to tell the core to
launch it: appending that fragment to `/etc/ritornello/plugins.toml` is what
actually starts the new binary (see [Declaring the
plugins](plugins.md#declaring-the-plugins)).

Three architectures are built for every release: `armv7` (Raspberry Pi 2
and similar, the reference hardware), `x86_64` (this project's own test and
end-to-end target, exercised on every commit rather than merely
cross-compiled) and `arm64` (Pi 3/4/5 class) — cross-compiled on every
release but **never started on real hardware**, for lack of a device to try
it on.

### The core updates itself only while its root files stay

The core's archive carries, besides its binary, what only root may place: its
systemd units, its polkit rules and the updater. An update from the page places
none of them. So the core updates itself from the page **only while each of
them is the one `ritornello-install` recorded placing**; otherwise the row says
which files changed and to update with `ritornello-install`, before anything is
pressed, and the night-time update leaves it alone. A grouped break whose core
is refused this way waits whole.

How a file is recognised: the release's `inventory.json` (format 2) gives each
privileged file an identity — `sha256:<hex>` of a unit or a rule,
`version:<number>` of the updater (its own number, above) — and
`ritornello-install` records the identity of every file it places in
`/var/lib/ritornello-install/installed.toml`. The core compares the two for
equality. At the gesture it asks again, and holds the downloaded archive to its
inventory: a unit or a rule that hashes otherwise refuses the install.

Every unknown refuses: a release without an inventory, a registry absent or
written before identities existed, a file placed by hand rather than by the
installer. **A device installed from the archives by hand therefore never
updates its core from the page**; one run of `ritornello-install` records what
it placed and lifts that. A device deployed before this rule existed is in the
same case until its first run of an installer that records identities (0.3.0
or later); that run places the core's root files again, once, to record them.

### A breaking core is installed with its dependents

Most updates move one component at a time. A **break** does not: it is
a core whose bootstrap `PROTOCOL_VERSION`, or the major of a contract, differs
from the running one's. A plugin on either side of that move is refused by the
other core, so no order of one-at-a-time installs is safe. The device
recognises a break by itself and installs it as one gesture:

- **What it reads.** Each component's wire versions come from the
  `contracts` entry of the `catalogue.json` of the release that carries
  *that component's archive* (see [Publishing a
  prerelease](#publishing-a-prerelease) and [plugins.md](plugins.md#writing-a-plugin-of-your-own)),
  fetched by the update worker during the check, never by a route. A
  component whose release has no catalogue, or whose catalogue has no
  entry for it, **is not installable from the device**: the row says so and
  only a manual install remains. It is never treated as compatible by
  default.
- **Who goes together.** The plugins the **running** core accepts in their
  offered version install first, one by one, as for any update. The **dependents** — the
  ticked plugins the *running* core refuses to see updated alongside the
  offered core (their new version speaks a wire the running core does not) —
  then go in one privileged request with
  the core, **the core last**, and the plugins are not restarted (the new core
  starts them). A dependent the owner left unticked is not added: the core
  installs anyway, the dialog having warned that the plugin will be refused
  until it is updated.
- **Nothing is half-placed by the worker.** Every member is downloaded,
  verified and staged before any request is written, and room is checked for
  the **total** of the group. If staging any member fails, no request is
  written, the page names that member and says the rest waits, and the
  plugins already installed in the compatible step stay; so it does when
  the group as a whole lacks room. Once the single
  request is written the privileged helper applies it entry by entry:
  a failure in the middle can leave some plugins placed and the core not.
  Those plugins are not restarted: their old processes keep running, and
  after the next restart of those plugins the running core refuses them,
  until a new click on Install finishes the job. When the group fails, the
  page reports the group's failure even if a compatible plugin failed before
  it; that plugin's failure is in the log.
- **Before this mechanism existed.** It works only once the core doing the
  install carries it, and none published before it does: the first break
  (`PROTOCOL_VERSION` 1 to 2) is installed by an old core, component by
  component, with a rollback that restores the core alone, and under either
  "Check and install" setting it installs that break unattended on its next
  scheduled run. Set the automatic policy to Off or Check on every device
  before that release is published; see [What has not been
  verified](#what-has-not-been-verified) for what that means and how to cross
  it safely.
- **Never at night.** The automatic policy installs neither the breaking core
  nor any plugin the running core would refuse — the latter whether or not
  the core breaks; a plugin the running core
  accepts (and only the offered core refuses) is kept, since the core is not
  installed and that plugin keeps running under the old one. The update card
  says that a major update waits for a manual gesture, and lists what the new
  core would refuse as things stand (a third-party plugin the release does
  not update, a companion the device cannot place).
- **One net for the group.** The rollback keeps its own conditions: it fires
  only when the new core does not start (the start limit of
  `ritornello.service`: five failures in 120 s, then `OnFailure=`). It
  restores the core **and the plugins that request replaced, together**, from
  the same backup, so the old core is not left running against a plugin built
  for the new wire. A plugin gesture (install or uninstall) within the ten
  minutes after the group disarms the net, as for any plugin gesture
  (see [interface.md](interface.md#automatic-update-policy)).

What the dialog shows is described in
[interface.md](interface.md#update-card).

### Publishing a prerelease

For trying a redeployment before it reaches anyone, or for offering an edge
channel to whoever wants it. A prerelease is an ordinary release in every
respect but one flag, so the path it exercises is the production path: the
same archives, the same `SHA256SUMS`, the same rollback net.

**The shape of the tag decides.** A tag carrying a semver prerelease
suffix — `v0.2.1-beta.1` — is created as a prerelease; anything else is a
finished release. There is no checkbox to forget and no second place where
the same intent is stated. Like any release it lands as a **draft** first,
so the notes are read before it can be installed by anything.

Two rules, and neither is a convention that can be bent (they apply to the
core and the plugins; a companion has a number of its own, see above):

1. **The tag equals the product number**, suffix included. So the beta is
   prepared by setting `[workspace.package] version` to `0.2.1-beta.1` and
   tagging `v0.2.1-beta.1`. A workflow step refuses a tag that disagrees.
2. **No component may declare the number the finished release will
   carry.** The device decides by version *equality*, never by order: a
   component shipped as `0.2.1` inside `v0.2.1-beta.1` and shipped again as
   `0.2.1` in the finished `v0.2.1` looks identical to a device that already
   has the beta's bytes, and the tester keeps the older binary for ever,
   silently. So a component the beta delivers carries the beta's own full
   number, suffix included.

   An unchanged component keeps its number across prereleases, with an
   **older** suffix of the same target (`0.2.0-beta.2` inside
   `v0.2.0-beta.3`) or a lower target altogether (`0.2.0-beta.3` inside
   `v0.3.0-beta.1`): never a newer suffix on the same target, never a target
   above the product's, never another major. A finished release refuses any
   suffix, so at the first finished release of a target every component still
   on a beta number moves once. A companion is outside all of this: it moves
   only when it changes itself.

   A component the beta does **not** deliver simply stays where the last
   finished release left it — `0.2.0` while the product prepares
   `0.2.1-beta.1` — and that is the normal shape of a narrow beta: only what
   differs is offered, so there is nothing to be stranded on. A beta may
   therefore ship one component and leave the other twelve alone, which is the
   cheapest way to try the machinery.

   Three guards, and they now agree. `version_coherence.rs` refuses a suffix
   that is newer than the product's or on another target number, refuses any
   suffix at all in a finished product (what stops a leftover `-beta.2` from
   riding into a real release), and refuses a component declaring the
   finished number inside a prerelease. `scripts/package-release.sh`
   re-checks the same rules without cargo, since it names the archives; run
   `scripts/package-release.sh --self-test` to see its case table. A
   companion is exempt from all three.

The preparation commit also removes the `next` marks from the wire
fingerprint, as for any release (see
[Installing from a release](#installing-from-a-release)).

**What a prerelease carries.** Only what moved since the previous published
release, prereleases included (`release-tags.sh base-for <tag>` decides, and
`--self-test` holds its cases): a beta no longer republishes components
that the previous beta already delivered. Nothing is lost by that. A device
that ticked "Offer prereleases" resolves each component to the newest
release carrying its archive, prereleases included, so a component unchanged
since beta.3 is found in beta.3. `ritornello-install` does the same, per
archive, from the release that carries it. `inventory.json`, and the
`components` part of `catalogue.json`, describe every component whatever the
release carries; the `contracts` part of `catalogue.json` lists only the
components that release ships, and a device reads each component's contracts
from the release that carries its archive. The
bundle of all plugins is attached to every release regardless. The one
visible consequence is for someone assembling an install by hand from a
beta's assets: it may need an archive from an older beta; the installer
finds it by itself.

The finished release then needs no special handling beyond the gesture every
release asks for (the `next` marks, above): its components differ
from the beta's, so every device installs them, testers included. That
holds because the finished tag is measured against the last *finished*
release and not against the last beta, so anything a beta shipped is shipped
again by the delivery it prepared.

On the device, prereleases are only ever *offered* to an owner who ticked
"Offer prereleases" (see
[interface.md](interface.md#prereleases-and-how-a-device-asks-for-them)).
The switch is off by default, and a device that has never been told
otherwise cannot be offered one.

### Publishing the installer

The installer rarely changes, so it is not re-attached to every product
release. Its releases are made apart:

1. Bump `version` in `crates/ritornello-install/Cargo.toml` (a finished
   `X.Y.Z`; the installer's own number, not the product's) and merge. Nothing
   moves it for you: a change to a crate the installer links
   (`ritornello-i18n`, `ritornello-manifest`, `ritornello-updater`) reaches
   people only if you bump it, exactly as for a plugin.
2. Push the tag `installer-vX.Y.Z` on the commit that carries it. A workflow
   step refuses a tag that disagrees with the manifest
   (`scripts/release-tags.sh check-installer-tag`, which has a self-test) or
   that is not a finished number: its releases are never prereleases.
3. The `publish-installer` job, after the five `installer` legs pass, creates
   the release `installer-vX.Y.Z` — published at once, not a draft, titled
   "ritornello-install X.Y.Z", with the five archives and their own
   `SHA256SUMS` — and marks it **not** "latest", so that GitHub's "latest"
   keeps meaning the newest final product release. Its notes come from
   `.github/installer-release-notes.md`; say what changed on the release page
   afterwards.
4. The same job then moves the fixed release tagged `installer` onto this
   commit and replaces its assets by this version's. That fixed release is the
   address the README links, and the only published release this repository
   ever rewrites: no device fetches the installer, so nothing depends on what
   it held before. GitHub needs unique asset names, so the replacement deletes
   and re-uploads each asset: for a few seconds per publish a README link can
   answer 404. That window is inherent, not a defect to fix.

A failed `publish-installer` is re-run with "Re-run failed jobs", never
re-tagged: both release steps are safe to run again over what a previous
attempt left.

**The three newest numbered releases are kept**, with the fixed `installer`,
as for the product's finished releases: once `installer-vX.Y.Z` is published,
older `installer-v…` releases beyond the third are deleted (git tags kept).
No device fetches the installer and the README links the fixed release; the
installer tells a person that a newer one exists by reading the numbered tags,
which needs the newest one at least, and the two before it let a previous
installer still be taken on purpose.

Nothing in the README changes when the installer's number does. The device's
update logic and the product's baseline queries ignore every release tagged
`installer` or `installer-v…` (`scripts/release-tags.sh newest-product`,
and `parse_releases` in the core), so these releases never count as a
product release. The installer itself reads the same list and does the same.

## Example: Raspberry Pi 2

Two distributions are exercised on this project's hardware: Raspberry Pi
OS Lite and DietPi. Both work identically for everything that matters
(Debian base, systemd, same packages, same `deploy.sh`, same unit) — only
the initial tuning tools differ.

On **Raspberry Pi OS Lite**:

    sudo apt install mpv cd-discid eject cifs-utils ca-certificates
    # analog jack as default output + hardware volume at maximum
    sudo raspi-config nonint do_audio 1
    amixer set PCM 100%

No configuration to copy: on first deployment, `deploy.sh` provisions
`/etc/ritornello/plugins.toml` and every bundled plugin's own data
directory under `/var/lib/ritornello/plugins/` with the defaults (all
bundled plugins declared, two starter stations, MCE remote bindings — the
`deploy/*.example.toml` files), then everything is adjusted from the
browser or by editing those files. An existing configuration is never
overwritten (see [Deploying](#deploying)).

Wifi: `sudo raspi-config` (System Options > Wireless LAN).

`cifs-utils` provides `mount.cifs`, which the `files` source needs to mount
a network share; it is only useful if you intend to play files from a NAS
(see [Network shares](#network-shares)). `ca-certificates` is usually there
already; it is named because nothing reaches HTTPS without it, and the
installer refuses a device that lacks it (see [Certificates for
HTTPS](#certificates-for-https)).

On **DietPi**, one package more (`sudo apt install mpv cd-discid eject
cifs-utils ca-certificates polkitd`), and three differences to know about:

- polkit is **absent** on a DietPi image, where it is present on most other
  Debian-based systems — hence `polkitd` in the line above — **and
  `systemd-logind` is masked**, to save memory. Both are needed by the
  System tab's shut-down and restart buttons, and polkit alone is not
  enough: those two actions are logind methods, so unmask logind as well
  (`sudo systemctl unmask systemd-logind && sudo systemctl start
  systemd-logind`). Mounting a network share needs polkit only, never
  logind. None of this fails at install time — only once the device is in
  service. See [Shutdown and reboot from the web
  UI](#shutdown-and-reboot-from-the-web-ui);
- no `raspi-config`: the sound card is **enabled and picked** through
  `dietpi-config` (Audio Options) — DietPi ships with onboard sound
  disabled, so this step is required before anything plays; `amixer`
  comes with `alsa-utils` if missing;
- mDNS is not installed by default: target the device by IP, e.g.
  `RITORNELLO_HOST=dietpi@192.168.1.20 ./deploy/deploy.sh` (see
  [Deploying](#deploying)), or
  install `avahi-daemon` to keep using a `<hostname>.local` name.

## Example: generic x86_64 Linux machine

Same packages, minus the Pi-specific steps (no `raspi-config`, the audio
output is picked directly through `/api/audio-output`):

    sudo apt install mpv cd-discid eject cifs-utils ca-certificates

Configuration is provisioned by `ritornello-install` here too (see
[Deploying](#deploying)). `deploy/deploy.sh` works identically:
`TARGET=x86_64-unknown-linux-gnu RITORNELLO_HOST=user@host
./deploy/deploy.sh`. The script still runs `cross` through `build.sh`,
whatever the target.

## Deploying

Every installation goes through one program, `ritornello-install`, which
runs on your workstation and drives the device over ssh. It is what a user
runs against a published release, and it is what a developer runs against
their own checkout: there is no second way in.

    RITORNELLO_HOST=pi@raspberrypi.local ./deploy/deploy.sh

`deploy/deploy.sh` is the development wrapper. It chains `build.sh` (the
npm UI build **then** the cross-compilation — the order guarantees the
embedded SPA is fresh), packages the result with the same
`scripts/package-release.sh` calls the release job makes, writes
`inventory.json` and `SHA256SUMS` beside the archives in `release/install/`,
builds `ritornello-install` **for the workstation** (not for the device),
and hands over: `ritornello-install --from-dir release/install "$@"`. Every
argument you give the script reaches the installer. `TARGET` names the
compilation target (see [Building](#building)) and defaults to the Pi 2's.
`DEPLOY_STOP_BEFORE_INSTALL=1` stops once `release/install/` is complete
and the installer built, without contacting any device. **The wrapper
reinstalls everything by default**: it adds `--reinstall` to the
installer's arguments, because a development build ships changed code
under the version numbers the checkout already declares, which an ordinary
run would leave alone (the installer compares versions, not bytes). It
does not add it when the arguments already say `--reinstall` or
`--remove-all`. `./deploy/deploy.sh --self-test` checks that rule without
building anything; the Rust suite runs it. Nothing in the
script places a file on the device: every path, unit and rule comes from
the inventory, generated from `deploy/packaging.toml` like the archives.

Web interface: http://<host>:8080 — logs: `journalctl -u ritornello -f`.

Prerequisites on the workstation: Docker running and `cross` (the script
always goes through `build.sh`, whatever the `TARGET`, and installs `cross`
itself when absent), npm, `python3`, `sha256sum` (GNU coreutils; absent from
stock macOS) and `ssh`.

What the device needs: the installer's script runs on the device under
`sh` and relies on GNU coreutils and util-linux behaviour — `mv -T`,
`rm --one-file-system`, `timeout` and `mountpoint` — plus `tar`,
`systemctl`, `useradd`/`userdel`, and `sudo` when the account is not root.
Debian and DietPi have all of them. A busybox-only system is not
supported.

### Certificates for HTTPS

The core and the plugins that talk to the outside (radio-browser, Radio
France, MusicBrainz, the lyrics, the updates) reach it through `reqwest` over
`rustls` — no OpenSSL on the device — with the **aws-lc** crypto provider and
**the device's own certificate store** (`rustls-platform-verifier`): no root
certificates are compiled into the binaries any more, so a certificate
authority the system trusts, or stops trusting, is followed by an ordinary
`apt upgrade`. On Debian that store is `/etc/ssl/certs/ca-certificates.crt`,
from the `ca-certificates` package. Without it **every** HTTPS request fails,
so `ritornello-install`'s survey looks for that file, and when it is missing
or empty, installing, updating and repairing through `ritornello-install` are
refused — right after the first screen, before any version or download —
with the command to run: `sudo apt install ca-certificates`. Removing
everything is not refused for it.

**Only `ritornello-install` checks.** The core and the plugins updating
themselves from the web page do not: a device whose bundle is removed after
installation, or a device updated from the page to the first release that
carries this change without ever running the installer, loses every HTTPS
request — radio-browser searches, metadata, covers, lyrics, and the update
check itself, so the page cannot bring a fix either. The covers fail with a
warning in the journal (`cover HTTP client could not be built`). The repair
is on the device: `sudo apt install ca-certificates`, after which the next
request works (the core's cover client is not cached while it fails). The
lyrics plugin (lrclib) builds its client once at start and exits when it
cannot, so restart the service after installing the package:
`sudo systemctl restart ritornello`.

### The options

    ritornello-install [--host account@host] [--plugins a,b|none]
        [--packs fr,de|none] [--grants power,timezone|none] [--keep]
        [--remove-all] [--purge-data] [--reinstall] [--version <tag>]
        [--from-dir <dir>] [--yes]

- `--host`, or `RITORNELLO_HOST`: the device, as `account@host`.
- `--plugins`, `--packs`: what is wanted, comma-separated; `none` is the
  core alone, respectively no language pack. Whatever is left out is kept
  as it is on the device.
- `--grants`: the system permissions to give the service, comma-separated
  from `power` (shut down and restart the machine) and `timezone` (change the
  device's time zone); `none` gives neither. Whatever is left out is
  **declined**. Without the option the previous choices stand, and a first
  install grants both. It is refused with `--remove-all`, which grants
  nothing. See [System permissions](#system-permissions).
- `--keep`: keep exactly what is installed — a plain update.
- `--remove-all`: remove everything Ritornello placed. `--purge-data` also
  erases the data of what is removed.
- `--reinstall`: place every component and language pack again, including
  those the device already has at the offered version, which an ordinary
  run leaves alone. It is the answer to a unit, a polkit rule or a binary
  damaged or edited by hand (the version has not moved, so nothing else
  would replace it). A downgrade does not need it as a rule — the versions
  differ, so the older one is placed — except when the registry already
  records the target version while the device runs another (the web UI's
  updater moved past it) and the updater's own memory does not say so. It
  combines with `--keep`,
  `--plugins`, `--packs` and `--version`, and is refused with
  `--remove-all`. On its own, in a terminal, the screens ask the rest.
- `--version`: the release (a tag) to install; the newest final release by
  default. The wrapper never uses it: it installs its own directory.
- `--from-dir`: install from a directory of local archives instead of a
  release. It must hold `inventory.json`, `SHA256SUMS` and the archives;
  only files `SHA256SUMS` lists are ever read, and each is verified against
  it first.
- `--yes`: do not ask for confirmation.

### What it asks

Without arguments, in a terminal, it asks; with arguments they describe the
state wanted. Every question comes before anything is changed on the
device: the device address and ssh account, what to do with an installation
that is already there, the version, the plugins and the language packs (as
checklists), the data of anything about to be removed, a summary and its
confirmation ("Go ahead?"), and last the sudo password when one is needed.
When an answer is missing and no terminal is there to give it, the run
stops and names it before anything is downloaded or sent.

The address question shows the shape it expects (an IP address such as
`192.168.1.20`, a name such as `dietpi.local`, or `account@address` to skip the
account question). Right after the survey, the installer says which version of
the core the device runs, asked of the running core itself on port 8080 (its
`/api/update`); when it does not answer, the installer says so and names the
versions its own registry and the web page last recorded, for what they are.
Every yes-or-no question waits for an explicit `y` or `n`: Enter alone answers
none of them.

From the first question after the survey to the confirmation, **Esc** (or
`q`) goes back to the previous question, and every answer given is kept:
the question asked again shows it, and so does each one after it. Esc at
"Go ahead?" returns to the last question; nothing has been sent by then. A
question that is not shown — the version with `--version`, the permissions
with `--grants`, a checklist with nothing to offer — is skipped both ways.
Going back stops at the first question after the survey: the address
belongs to another run. Changing the version reads that version's inventory
again.

What to do with an installation that is already there has three answers:
"Install or update", "Repair (reinstall everything)" — the same as
`--reinstall` — and "Remove everything".

After the plugins and the packs comes a checklist of **system permissions**,
every one checked by default: shut down and restart the machine, and change
the time zone. On a device that already has an installation the boxes start
as the registry recorded them: a permission recorded as declined starts
unchecked, any other starts checked. Without `--grants`, a run that does not
ask keeps the recorded choices.

The summary says every permission the release carries, allowed or not, and
marks "(unchanged)" one whose state the device already recorded: a summary
that named only the permission that changed read as a refusal of the other.

The summary names what is installed, updated and removed, and what is
**already up to date** and left exactly as it is. When everything is — no
component or pack to place, nothing to remove, `plugins.toml` and the
registry unchanged — the run says that the device is already up to date
and stops there, before the confirmation, the sudo password and any
archive download (the release list, its inventory and its `SHA256SUMS`
are still fetched, to know what is offered): nothing is sent to the device
and the service is not stopped. That holds without a terminal too, even
on a device whose `sudo` asks for a password: the missing password is
only an error once the plan has something to do.
A plugin the registry still records but `plugins.toml` no longer declares
(uninstalled from the web interface) is listed as "no longer on the device,
record cleared": what may be left of its binary is removed and its record
forgotten. A language pack removed from the web interface only loses its
record; a run whose only change is the registry writes it without stopping
the service.

### Removal and total removal

Removing a plugin (by leaving it out of `--plugins`) removes what the
installer placed for it and, when asked, its data. `--remove-all` removes
everything Ritornello placed — the core, every plugin, the units, the
polkit rules and the packs — and `--purge-data` (or its prompt) also erases
`/var/lib/ritornello` and the `ritornello` account. A removal is planned
from the registry below together with the release's inventory, so it also
removes a file an older version placed and the current one no longer lists.

A total removal also removes the mount root `/mnt/ritornello` itself, after
unmounting and removing every share under it — and only a total removal
does: an install, an update and the removal of just the `files` plugin leave
it in place. The root goes with `rmdir` and nothing stronger, since a
recursive delete of a mounted share would delete the NAS's content. If the
root is still a mount point, or holds anything, the installer stops and
names it; a root already absent is fine. Before anything changes the
installer also refuses a root that is itself a mount point (a share or bind
mount placed right on `/mnt/ritornello`), for the removal of `files` as well,
and on a total removal a file or hidden entry sitting directly in it.

### The registry

`/var/lib/ritornello-install/installed.toml` on the device records every
component `ritornello-install` placed — the core, each plugin, each
companion, each language pack (under its pack id, `ritornello-lang-fr`) —
with the version of that component it placed and the privileged files it
placed for it (none, for most plugins). It does not record which release a
component came from: a component's version is its own, and moves only when
it changes. It is what an update, a removal and a change of channel are
computed from, and what lets a run leave alone a component already at the
offered version; do not edit it by hand. If it no longer parses, the
installer says so and stops: restore it from a backup rather than deleting
it. A device with no registry, or one written by an older installer that
recorded only the components with privileged files, simply has everything
it does not record placed again on the next run.

Only this file, which root owns, can make a run skip a component: what the
`ritornello` account can write — the in-app updater's
`/var/lib/ritornello/staging/placed.json`, `plugins.toml`, a pack's
`pack.toml` — can only ever make it place more. In particular, when the web
UI's updater has placed a version of a component other than the one
recorded here, the next run places that component again. A registry that
is not owned by root, or that its group or anyone else may write, is not
trusted at all: the run treats the device as unrecorded and places
everything.

The installer never rewrites the updater's memory. So after going back to
an older release (`--version <older>`, with `--reinstall` or not), that
memory still names the newer version the web UI had placed, and every
later run places that component again — expected, and safe — until the web
UI's updater writes the memory again.

It is also the one file the core reads from `ritornello-install`, for one
field: the version of `files-mount`, the companion that carries the root
mount helper, its unit and its polkit rule. `ritornello-install` alone
installs, updates and removes that companion, always together with
`files`. The web UI updates `files` only when the release offers
`files-mount` at **the same version** as the one recorded here; any other
answer, including no registry or no record of it, sends you to
`ritornello-install`, which updates both (see
[interface.md](interface.md#plugins-table)). A release that changes the
helper therefore says **Action required** in its notes
(`scripts/release-notes-guard.sh` watches `crates/ritornello-files-mount`).

Configuration is provisioned only **when the file is absent** — a first
installation needs no manual copy, and a file that exists is **never
overwritten**, whatever it contains. That is what keeps `stations.toml`
and `input-bindings.toml` (stations added from the browser, learned
bindings) yours. Data written by an older layout is not moved for you:
[Moving data by hand](#moving-data-by-hand) has the old-to-new table.

### Moving data by hand

**There is no automatic migration, and none is planned.** A device
deployed before every plugin moved to its own data directory keeps its
files exactly where they were — `deploy.sh` and the plugins never delete
anything on their own — but nothing reads them from there any more, and a
plugin restarted after an upgrade starts as if it had never run: an empty
station list, no learned bindings, no saved playlist. Move each file by
hand, with the service stopped, before restarting it:

| Old location | New location |
|---|---|
| `/etc/ritornello/stations.toml` | `/var/lib/ritornello/plugins/radio/stations.toml` |
| `/etc/ritornello/input-bindings.toml` | `/var/lib/ritornello/plugins/generic-input/input-bindings.toml` |
| `/etc/ritornello/mpd.toml` | `/var/lib/ritornello/plugins/mpd/mpd.toml` |
| `/etc/ritornello/ouifm-metas.toml`, `radiofrance-metas.toml`, `nrj-metas.toml` | the same file name, under `/var/lib/ritornello/plugins/<plugin-name>/` |
| `/etc/ritornello/media-roots.toml` | `/var/lib/ritornello/plugins/files/media-roots.toml` |
| `/etc/ritornello/media-credentials/` | `/var/lib/ritornello/plugins/files/credentials/` |
| `/var/lib/ritornello/plugin-radio.json`, `plugin-cd.json`, `plugin-musicbrainz.json` | `/var/lib/ritornello/plugins/<plugin-name>/state.json` |
| `/var/lib/ritornello/plugin-files.json` | `/var/lib/ritornello/plugins/files/state.json` |
| `/var/lib/ritornello/plugin-files.m3u` | `/var/lib/ritornello/plugins/files/playlist.m3u` |
| `/var/lib/ritornello/playlists/` | `/var/lib/ritornello/plugins/files/playlists/` |

**Ownership is yours to fix after a hand move.** Neither `deploy.sh` nor
`ritornello-install` runs a recursive `chown` over existing data: the
installer changes the owner only of directories it creates itself, and of
a plugin's data directory when it places an initial configuration there.
A file or directory you moved in as root stays root's, and a plugin cannot
write into what it does not own. So, once everything is moved, you MUST
run

    sudo chown -R ritornello:ritornello /var/lib/ritornello/plugins

and keep `/var/lib/ritornello/plugins/files/credentials/` at mode `0700`
with the files inside it at `0600`.

### The operator's own locales layer is gone

`/etc/ritornello/locales` is no longer read by anything (owner's decision,
2026-09-23, no backward compatibility): a device deployed before this
delivery may delete it by hand.

`plugins.toml` is the exception, because it holds no such thing: it lists
which of the binaries just installed the core is to launch. It is
provisioned the same way when absent, and otherwise **completed in
place** — the entries of `deploy/plugins.example.toml` whose `name` the
file does not already declare are appended, and the script prints which
ones. Everything already there is left alone: a hand-edited `exec`, a
metadata chain reordered on purpose, a plugin of your own. So an update
that introduces a plugin no longer needs an edit on the device — but a
plugin you deleted from the file on purpose comes back, and appended
`metadata` entries land at the end of the chain, hence last in priority
(see [plugins.md](plugins.md)).

## Unprivileged service

The service does not run as root. Nothing in the code needs root — only
device access, which comes through groups. `ritornello-install` creates a
dedicated `ritornello` system user on first deployment, and the systemd
unit (`deploy/ritornello.service`) grants the groups and applies the
usual hardening (`NoNewPrivileges`, `ProtectSystem=strict`,
`PrivateTmp`, `ProtectHome`):

| Access | How |
|---|---|
| HTTP port 8080 | nothing needed (unprivileged port) |
| sound (ALSA/mpv) | `audio` group |
| remote control (`/dev/input/*`) | `input` group |
| CD drive (`/dev/sr0`, `eject`) | `cdrom` group |
| HDMI console (`/dev/tty1`) | `tty` group |
| OS shutdown / reboot | polkit rule + logind (see the next section) |
| plugin and mpv sockets (`/run/ritornello`) | `RuntimeDirectory` |
| persisted state (`/var/lib/ritornello`) | `StateDirectory` |
| a writable `/tmp` (mpv's PulseAudio probe wants one before falling back to ALSA) | `PrivateTmp` |
| firmware under-voltage flag (`/dev/vcio`, read-only) | `video` group |

Every group above is granted by `SupplementaryGroups=` in the unit — the user
itself is added to none, so the unit stays the single place to audit, and each
privilege belongs to *this service's processes* rather than to anything that
ever runs as `ritornello`. `video` is the newest of them: it grants read
access to the firmware's mailbox, `/dev/vcio`, which `vcgencmd get_throttled`
uses. The kernel publishes no sysfs or procfs equivalent (`find /sys -name
"*throttled*"` finds nothing on a real Pi, only `soc:firmware:vcio` shows up),
so this is the only way to ever learn that an under-voltage episode has
occurred since boot. No udev rule is needed: `/dev/vcio` already ships as
`crw-rw---- root video`. Without the group, `under_voltage_since_boot` in
`GET /api/system` stays `null` and the System tab shows "—" for it, the same
as any other sensor a machine does not expose — nothing else breaks.
`/etc/ritornello` is owned by the service
user: the core itself persists `plugins.toml` there through atomic writes
(`.tmp` then rename) — enabling, moving or removing a plugin from the admin
UI rewrites it — which requires write access to the directory itself.
`/var/lib/ritornello` is owned the same way: every plugin keeps its own data
directory there (`RITORNELLO_PLUGIN_DATA_ROOT`, `/var/lib/ritornello/plugins/
<name>/` by default — see [plugins.md](plugins.md#where-a-plugin-keeps-its-data)),
created and rewritten by the service.

Installing by hand instead of through `ritornello-install`? The installer
creates the user and creates the directories it needs owned by it; it never
changes the owner of a directory that already exists. By hand, these are
the two commands:

    sudo useradd --system --home-dir /var/lib/ritornello --no-create-home \
      --shell /usr/sbin/nologin ritornello
    sudo chown -R ritornello: /etc/ritornello

An installation deployed before this change ran as root. The next
`ritornello-install` creates the user and replaces the unit, but it does
**not** change the owner of a tree that already exists: run
`sudo chown -R ritornello:ritornello /etc/ritornello /var/lib/ritornello`
yourself, or the service cannot write there.

## System permissions

Two things the web UI can do act on the machine rather than on Ritornello:
shutting it down or restarting it, and changing its time zone. The service
is unprivileged and runs with `NoNewPrivileges=true`, so both go through
polkit, and each has a rule of its own that `ritornello-install` places:

| Permission | Rule | What it grants |
|---|---|---|
| `power` | `deploy/50-ritornello-power.rules` | the six logind power-off and reboot actions ([below](#shutdown-and-reboot-from-the-web-ui)) |
| `timezone` | `deploy/53-ritornello-time.rules` | `org.freedesktop.timedate1.set-timezone`, and nothing else: not the clock, not NTP |

Both rules are written for the user `ritornello` alone. The installer asks
before placing them (the checklist above, or `--grants`), because a rule
that lets a network page power the machine off or change its zone is a
decision about the device that its owner should make, not one to discover
afterwards. **Declining is a normal outcome, not an error**: the rule is not
placed — or is removed, when an earlier run had placed it — and the page
greys the matching controls with a sentence saying it was not allowed at
install time. A permission is granted again by running the installer with it
checked. That sentence is not proof of a refusal, though: without polkitd the
controls grey too, and the page cannot always tell (see
[below](#shutdown-and-reboot-from-the-web-ui)).

The registry records the choice. A declined rule's path is kept in the core's
record with the identity `"declined"` in place of a hash, and the core
accepts that value, and only that value, when it decides whether it may
update itself from the page (see
[The core updates itself only while its root files stay](#the-core-updates-itself-only-while-its-root-files-stay)):
a file that is absent *by choice* is not a file someone altered. The
exemption is for that one path: a difference on any other privileged file
still sends the operator to the installer, and so does a rule that was never
recorded at all.

The `"declined"` identity reaches the registry only when a run completes. A
run that stops midway leaves the provisional registry without it, so a later
run that does not ask (`--keep`, or no `--grants`) finds no recorded refusal
and grants the permission again — not silently, since the summary lists the
rule being placed, but without a question. Pass `--grants` explicitly after
an interrupted run that declined something.

polkit must be installed for either rule to matter (see the next section for
the package names), and `systemd-timedated` must exist for the time zone:
the second is checked at startup, the page greys the Time card when
`systemd-timedated` does not answer, and it says which of the two causes it
is. Both answers are cached for the life of the process, so a change takes
effect at the next start of the service. A run that changes a grant places the
core again (its recorded identities no longer match), and placing the core
stops and starts the service, which is the restart that makes it take effect.

The time zone is read without any privilege, from the `/etc/localtime` link
(`/etc/timezone` when that is a copied file). Setting it calls timedated's
`SetTimezone` through `busctl` with no interactive authentication: polkit must
answer from its rules alone. How the page uses it is in
[interface.md](interface.md#time-card).

## Shutdown and reboot from the web UI

The System tab offers three power actions. Two of them act on the machine
and need an authorisation; the third needs none. Like every other route of
the appliance, these routes carry no authentication: anyone who can reach
port 8080 can power the machine off. This is the accepted design of this
project, not an oversight to fix — the appliance is meant to sit on a
trusted network, the same way its other routes do. A cross-origin HTML form
cannot reach them regardless, though: the request body is JSON, and a plain
HTML form has no way to set the `content-type: application/json` header
the endpoint requires.

| Action | Mechanism | Prerequisite |
|---|---|---|
| Shut down / restart the **system** | `systemctl poweroff` / `reboot` → logind → polkit | the polkit rule below |
| Restart **Ritornello** | the process exits, systemd starts it again (`Restart=always` in the unit) | none |

`ritornello-install` installs `deploy/50-ritornello-power.rules` into
`/etc/polkit-1/rules.d/`, unless the operator declined the `power` permission
([System permissions](#system-permissions)): then the rule is absent on
purpose, logind answers "no", and the page says it was not allowed when
Ritornello was installed — or that polkit is missing, because logind answers
the same "no" when there is no polkitd to ask and the core cannot tell the
two apart. The rule grants the `ritornello` user the six logind
actions involved — power-off and reboot, each in its plain,
`-multiple-sessions` and `-ignore-inhibit` form. All six, because logind
checks the plain action only when nothing else is going on: it switches to
`-multiple-sessions` as soon as another session exists (an open SSH connection
is enough, which is the usual situation while testing) and to
`-ignore-inhibit` when an inhibitor is held — which also means a confirmed
shutdown overrides shutdown inhibitors and will not wait for an in-progress
`apt`/`dpkg` run to finish.

polkit itself is not installed by `ritornello-install` — it installs no
package — and it is not present everywhere. Neither the power rule nor the
time-zone rule does anything without `polkitd` running:

- **DietPi**: absent by default, `sudo apt install polkitd`;
- **Raspberry Pi OS Lite**: normally already there; if not, same command;
- **other Debian-based distributions**: `polkitd`, or `policykit-1` before
  Debian 12;
- **Arch, Fedora, openSUSE**: `polkit`, generally already installed.

For the time zone the core asks polkit directly, so it does tell a refusal
from silence: when polkit does not answer its startup probe within 3 s —
polkitd absent, or bus-activated and slow on a cold start — the Time card
says polkit did not answer and sends here, not to the installer. Restarting
Ritornello once polkitd is installed and running asks again.

To check, on the device:

    sudo -u ritornello busctl --system call org.freedesktop.login1 \
      /org/freedesktop/login1 org.freedesktop.login1.Manager CanPowerOff

`s "yes"` means the rule is in effect. `s "challenge"` or `s "no"` means it
is not: polkit is missing, or the rule did not land.

**A third answer means something else entirely**, and no polkit rule will
fix it:

    Call failed: Unit dbus-org.freedesktop.login1.service failed to load
    properly, please adjust/correct and reload service manager: File exists

That is not a refusal — it is the D-Bus **activation** of logind failing.
Nobody owns the `org.freedesktop.login1` name, so dbus tries to start
`dbus-org.freedesktop.login1.service`, the alias of `systemd-logind.service`,
and that load fails.

**On DietPi, the cause measured on the device is a masked unit** — the image
ships `systemd-logind` masked, to save memory:

    $ systemctl is-active systemd-logind; systemctl is-enabled systemd-logind
    inactive
    masked
    $ ls -l /etc/systemd/system/systemd-logind.service
    ... /etc/systemd/system/systemd-logind.service -> /dev/null

The repair, then a Ritornello restart because the probe is cached:

    sudo systemctl unmask systemd-logind
    sudo systemctl start systemd-logind
    systemctl is-enabled systemd-logind      # `enable` it if it says disabled
    sudo systemctl restart ritornello

Fix this **before** looking at polkit: shutting down and rebooting *are*
logind's own methods, so no polkit rule can help while logind is down. A
share mount is not affected — it goes through systemd's `manage-units`,
never logind, and works with polkit alone. The same `File exists` can also
come from a stray
`/etc/systemd/system/dbus-org.freedesktop.login1.service` competing with the
one in `/lib` (which is the alias shipped by the `systemd` package and
belongs there) — `sudo rm` then `sudo systemctl daemon-reload`. That second
case is reasoning, not something seen here.

Nothing breaks without any of it: the core asks logind the same question at
startup, and the two system buttons stay **disabled**, with the reason shown
on the page — and the page distinguishes the two causes, since they call for
different repairs (`logind_reachable` in
[interface.md](interface.md#system-page)). That answer is cached for the lifetime of the process, so
installing polkit takes effect at the next service start —
`sudo systemctl restart ritornello`, or simply the next `deploy.sh`.

"Restart Ritornello" depends on none of this: the process exits and systemd
starts it again two seconds later. Run **outside** systemd (development),
the same action merely stops the process — there is no supervisor to bring
it back, and because the restart works by exiting the process, it leaves
mpv and the plugin processes behind: only systemd's cgroup sweeps them when
it manages the unit. Their sockets are harmless — the core wipes and
recreates `{runtime_dir}/sockets` on every start (`prepare_sockets_dir` in
`plugins.rs`) — but left running, the orphaned processes keep holding the
ALSA device, the input devices, and the CD drive, which makes the next
manual start fail confusingly. And systemd's start rate limit applies: five restarts
within ten seconds leave the unit failed, cleared with
`sudo systemctl reset-failed ritornello`.

## Network shares

The `files` source plays audio files from a folder of the device or from
an SMB share. Only the share needs anything installed:

    sudo apt install cifs-utils smbclient

`cifs-utils` provides `mount.cifs`, without which a share fails to mount and
is refused rather than declared (see below); `smbclient` is **optional** —
it is what lets the page browse a share *before* declaring it, and without
it the wizard opens straight into manual entry, which keeps working just the
same. [plugins.md](plugins.md) says what each one degrades when absent.

Beyond those packages, a share needs the two files `deploy.sh` puts in
place —
`/etc/systemd/system/ritornello-media-mount.service` and
`/etc/polkit-1/rules.d/51-ritornello-media.rules`. The script also creates
`/mnt/ritornello`, and enables the mount unit so shares come back
after a reboot. `/var/lib/ritornello/plugins/files/credentials` (mode
`0700`, owned by the service) is not the script's doing: the plugin creates
it itself, on first use. On a device already in service, the `files` entry
of `plugins.toml` is appended by the same run — see [plugins.md](plugins.md).

**Declaring a share** happens in the browser, at
`http://<host>:8080/plugins/files/`. Give the server address, connect, and
the wizard lists the shares it exposes; pick one, walk down to the folder
you want, and confirm. Nothing is mounted until you do.

You are not asked to name anything. The internal name is derived from the
share and de-duplicated, because it becomes both a directory name and a
credentials filename — deriving it guarantees a valid one, where typing it
allowed a refusal with no way to see why.

Confirming writes `/var/lib/ritornello/plugins/files/media-roots.toml` and
`/var/lib/ritornello/plugins/files/credentials/<name>.cred`, then asks
systemd to run the mount unit on its own. The mount point is not yours to
pick: it is always `/mnt/ritornello/<name>`.
`deploy/media-roots.example.toml` documents the file for the rare case of
editing it by hand.

The service does not mount anything itself — it is unprivileged, with
`NoNewPrivileges=true`. It asks systemd to start
`ritornello-media-mount.service`, a `oneshot` running as root that
reconciles the declared shares (mounts what is missing, unmounts what is
no longer declared). Why the boundary is drawn there, and what the root
side revalidates, is in [plugins.md](plugins.md).

**A refused mount** shows in the declaration popin, which stays open with
what was just typed still in it, and the share is not declared: the table
entry and the credentials file that were tentatively written are both
undone. The message carries `systemctl`'s own error output, copied
verbatim. A polkit refusal reads as such — "Interactive authentication
required", or "Access denied" — and means the rule is missing or did not
land: reinstall `51-ritornello-media.rules` into
`/etc/polkit-1/rules.d/` (a `deploy.sh` run does it), and check polkit
itself is installed (see the previous section — it is absent by default on
DietPi). There is no capability probe here, unlike the power buttons:
systemd offers no "CanStartUnit" equivalent to logind's `CanPowerOff`, so
the plugin tries and reports. To check by hand, on the device:

    sudo -u ritornello systemctl start ritornello-media-mount.service
    journalctl -u ritornello-media-mount -n 30

Any other error — bad password, unreachable host — appears in that same
log, one line per share, since a share that fails does not fail the
whole unit.

**A missing `cifs-utils` is checked before mounting**, and reported as
`mount.cifs not found in /sbin or /usr/sbin: install cifs-utils`. The check
exists because the error `mount` gives on its own names nothing useful:
`mount -t cifs` does not mount by itself, it hands over to `mount.cifs`,
the only side that reads a `credentials=` file. Without that program `mount`
calls mount(2) directly, nobody reads the option, the session opened is
anonymous — and the NAS refusing it surfaces as

    mount: /mnt/ritornello/music: cannot mount //192.168.1.15/music read-only.

which mentions neither authentication nor the missing package. Observed on
DietPi bookworm; if you meet that line on an older build, install
`cifs-utils` and start the unit again.

**The service sees the shares through a namespace of its own.** The mount
unit itself is deliberately left unhardened, so that it mounts in the
host's own namespace. `ritornello.service`, on the other hand, *is*
hardened (`ProtectSystem=strict`, `ProtectHome=true`) and runs in a mount
namespace that systemd builds once, at start, with everything read-only
but the paths it lists as writable. Measured on the Pi:

- a share mounted **after** the service started reaches it with its own
  options (the namespace is `rslave`), so a `rw` share is writable;
- a share **already mounted** when the service starts — after every boot,
  and after every restart of the service, an update's included — was
  frozen read-only inside it: the cover archive failed with `Read-only file
  system` on a share `/proc/mounts` showed `rw`.

So `ritornello.service` lists `-/mnt/ritornello` in `ReadWritePaths=`: the
service then sees each share with the mode it was mounted with, and a share
declared not writable stays read-only because `mount.cifs` mounts it `ro`.
The `-` lets the unit start on a device without that directory. A device
installed before this line needs the unit installed again
(`ritornello-install`): an update never writes a unit.

To tell the two apart on a device, compare the share's line in
`/proc/mounts` with the same line in `/proc/<pid>/mountinfo` of the core.
The first column of options is the namespace's view; a `ro` there over a
`rw` mount is this case.

A point still to confirm against the NAS in use: no SMB dialect is forced
(`vers=` is deliberately left out, the kernel's negotiation ageing better
than a pinned version).

## Audio dropouts

Two distinct buffers protect playback, and they do not address the same
problem. Confusing them wastes time.

| Variable | Default | What it protects |
|---|---|---|
| `RITORNELLO_AUDIO_BUFFER` | `0.2` | the **output**: an ALSA write deadline missed because the machine was busy |
| `RITORNELLO_NETWORK_READAHEAD` | `1` | the **input**: network jitter draining an internet stream's read-ahead |

Both are in seconds and apply when mpv is launched (`--audio-buffer` and
`--demuxer-readahead-secs`). The defaults are **mpv's own**: with no
variable set, playback behaves exactly as if these options were not passed.
An unreadable or out-of-range value is ignored with a warning in the logs,
without preventing startup.

Before turning a knob, **identify which one** — the two symptoms sound the
same but are not fixed in the same place:

    mpv --no-video --msg-level=ao=v,cache=v <station-url> 2>&1 \
      | grep -iE "underrun|buffering|cache"

`underrun` lines point at the output: raise `RITORNELLO_AUDIO_BUFFER`, for
example to `0.5`. `buffering` lines point at the input: raise
`RITORNELLO_NETWORK_READAHEAD`, for example to `10`, or even `30` on a
flaky link — ten seconds of 128 kbit/s MP3 weigh about 160 KB, negligible
even with 1 GB of RAM.

One case to rule out from the start: during development under **WSL**,
audio crosses the WSLg bridge to Windows, whose own jitter produces
dropouts that neither of these settings will fix. Only draw conclusions
about the buffers after listening on the target machine.

Increasing the **output** buffer helps against dropouts caused by machine
load, at the cost of the same amount of latency on volume or mute taking
effect. **Reducing it makes dropouts worse**: it is the direction of the
change that matters, not its magnitude.

mpv itself writes nothing to the journal: it runs with `--no-terminal`. The
core watches its `paused-for-cache` instead, and a silence on the **input**
leaves two lines in `journalctl -u ritornello` (and in the System tab's log
card):

    WARN playback stalled: no data from https://…/station.mp3
    WARN playback stall over after 57.3 s without data from https://…/station.mp3

Their timestamps date the silence, and the second line gives its length. A
silence of a second or two is the read-ahead running dry: that is what
`RITORNELLO_NETWORK_READAHEAD` absorbs. A silence of tens of seconds is the
station or the path to it sending nothing at all, and no buffer covers that.
A dropout with **no** such line is not the input: look at the output buffer.
Measured against mpv 0.37 with a server that goes silent without closing:
the first line comes about 0.25 s into the silence, the second about 1.25 s
after data is back, while the read-ahead refills.

## What has not been verified

Self-update and plugin management were built and tested on a development
machine, never on the device they are meant to run on. This section names
each gesture, rather than leaving one blanket disclaimer that a reader could
mistake for caution instead of fact.

**A `ritornello-plugin-generic-input` older than the per-binding load still
empties the whole key table** when a key is bound to "Lock (long press)"
(`ToggleInputLock`): it does not know the command and drops every binding.
That happens after a rollback or a channel switch to such a binary. The
tolerant load protects the future only: it skips a binding it cannot read
and keeps the rest.

**The web-streaming page that saves every change at once, and its Add
dialog, were never run on real hardware.** They were built and tested on a
development machine only; the links the plugin reads in the background, and
the choice between a video and a playlist, were never tried against the Pi's
yt-dlp.

**Playlist number ranges, and their liveness, have never run on the Pi.**
Numbering one number per video of a playlist (up to 255), the cut of a
playlist that would overrun the ceiling, the move of the later rows when a
playlist's refreshed list changes its count, and the configuration page's
range column were built and tested on a development machine only, never
against a real playlist read by the Pi's yt-dlp.

**The sleep timer's countdown on the device's clock has never been seen on
the Pi.** That the Pi's clock (no real-time clock, NTP at boot and daily)
and a browser's differ, and that the key now reads the device's, was
established in tests with stamped frames; and **the zero-minute timer**
(due at once, how "end of track" is asked with little of the song left) has
never run on the Pi either.

**The equalizer has been measured on WSL only, never on the Pi, never
listened to.** The prototype ran on a development machine with mpv 0.37 and
ffmpeg 6.1.1:

- a per-band `af-command` does not click, while a `set_property af` during
  playback does;
- the gains set by `af-command` are lost at every new file, which is why the
  core rewrites the chain on `start-file` when the setting changed since it
  was last written; an idle mpv refuses every `af-command`, so a change made
  while nothing plays waits for that rewrite; a loading mpv refuses them too,
  from `start-file` until `playback-restart` (up to 3 s for a radio), so a
  change made then is sent at `playback-restart`. That catch-up is tested
  against a fake player only; a real mpv was only shown to accept a command
  right after `playback-restart`;
- the preamp is a high shelf at 10 Hz, not a `volume` filter: `volume`
  clicked on any change faster than about 2.5 dB/s, while the shelf jumped
  0 to -12 dB and back without a measurable click. That was measured on WSL
  only, never heard on the Pi's output. The shelf is flat within 0.21 dB from
  31 Hz up and attenuates less below (half its gain at 10 Hz); the automatic
  compensation is computed on the shelf's real curve together with the
  bands, down to 10 Hz; the compensation does not look below 10 Hz. The
  shelf's formula was checked against the WSL measurements only, never
  against the Pi. Whether a biquad this low stays stable in the Pi's float
  path is unverified;
- whether changing the audio output keeps the live gains is unknown: mpv may
  rebuild the chain from `af` when it reloads the output, so the core rewrites
  the chain after every output change while the equalizer is on, or while a
  lock chime is mixed in (equalizer off included, to drop the chime) — a
  rewrite that the output change's own cut hides, but whose need nobody has
  observed;
- the full chain cost about +3 % of one core on WSL. **That is not measured
  on the Pi 2 B (mpv 0.40)**, where it may be 10 to 20 times more, and the
  Audio dropouts section applies;
- nobody has listened to it on the living-room installation: that the curves
  sound right, that compensation prevents clipping in practice and that a
  change during playback is inaudible are all unheard;
- a rollback to a core without the equalizer drops its `equalizer` block,
  user presets included, from `state.json` the next time that core writes it.
  This is accepted.

**The system permissions have never run on a Pi.** The installer's question,
the two rules and the time-zone change were built and tested on a
development machine, with a stand-in for `busctl`:

- the output of the polkit `CheckAuthorization` call the startup probe makes
  for `org.freedesktop.timedate1.set-timezone`, on a real device: the code
  reads the boolean out of the reply, and a reply of another shape counts as
  polkit not answering (not allowed, with the polkitd sentence);
- polkitd's own bus activation on a cold start: slower than the probe's 3 s,
  it leaves the Time card saying polkit did not answer until the service is
  restarted;
- `SetTimezone` through `systemd-timedated` as the `ritornello` user, with the
  rule in place: that the zone actually changes, that `/etc/localtime` is
  re-linked as the reader expects, and that the scheduler and the console
  clock follow without a restart;
- whether `systemd-timedated` exists, and starts, on DietPi, which removes
  services to save memory (logind is masked there, see above);
- timedated being **bus-activated**: nothing owns its name until the first
  call starts it. A cold activation slower than the probe's 3 s leaves
  `timedated_reachable` false, and so the Time card greyed, until the service
  is restarted;
- a `SetTimezone` call that times out (5 s) may still have applied the zone,
  since the call already sent is not cancelled; the page reports a failure
  and the next poll shows what is actually set;
- the declined path end to end: an installer run with a grant declined, then
  an automatic core update from the page, which must accept the `"declined"`
  identity and refuse anything else;
- polkitd picking up the new rule file, or noticing its removal, without a
  restart. It watches `rules.d`, but here the service restart that follows
  is what has been relied on.

**TLS through aws-lc and the system store has never run on a Pi.** Moving to
reqwest 0.13 (see [Certificates for HTTPS](#certificates-for-https)) was built
and tested on a development machine only:

- the armv7 binaries were cross-compiled (`cross`, the whole workspace; the
  core and the radio plugin about 0.7 MB larger each, the same shared
  libraries needed, no newer glibc symbol), as was the release job's
  x86_64-unknown-linux-gnu workspace and the aarch64-unknown-linux-gnu core,
  but **aws-lc has never run on the armv7 device**: its handshakes there,
  their speed on a Pi 2, and its start-up cost are unmeasured;
- every `reqwest::Client::builder().build()` now loads and parses the whole
  system store, synchronously, before the client exists. Several are built
  per use — each radio directory search, each MusicBrainz request, each
  web-streaming fetch, the core's update download client (the
  `fetch_catalogue` route included) — so that read is paid each time; its
  cost on a Pi 2 is unmeasured, and so is
  whether it matters for a route that must not block;
- **rustls-platform-verifier against DietPi's certificate store** — that it
  finds `/etc/ssl/certs/ca-certificates.crt` from the unprivileged
  `ritornello` service (under `ProtectSystem`) and accepts radio-browser,
  Radio France, MusicBrainz, lrclib and GitHub — has not been observed;
- the installer's refusal of a device without `ca-certificates` is tested
  against a fixture root only, never against a device lacking the package;
- the installer's Windows build relies on the prebuilt NASM objects
  `aws-lc-sys` ships (its `prebuilt-nasm` feature, on by default through
  rustls), never built on a Windows machine by hand, and that executable has
  not been run against a device;
- the core and the plugins updating themselves from the page to this
  release on a device without `ca-certificates`: nothing refuses it there
  (only `ritornello-install` checks), and its consequence — every HTTPS
  request failing, lrclib exiting at start — has been read from the code,
  not observed.

**Nothing else has run on a Pi.** Installing, uninstalling and reordering a
plugin, and updating the core itself, all rewrite
`/etc/ritornello/plugins.toml` and ask the privileged
`ritornello-update.service` to place the files. None of the following has
been observed for real:

- `ritornello-install` placing the updater's binary, its two units and its polkit
  rule — the block exists and a test holds it to `packaging.toml`, but no
  deployment has run since it was written, so the first one is also its
  first trial;
- `systemctl start ritornello-update.service` running with the actual
  polkit rule in place;
- a running binary being replaced on disk while its own process is live;
- systemd restarting `ritornello.service` after an update, rather than a
  test process exiting on its own;
- the rollback firing;
- updating `files` from the web UI on the Pi, while its companion
  `files-mount` keeps its version. The comparison of the release's
  companion version with the one `ritornello-install` recorded in
  `installed.toml` has only run against a test release and a test
  registry, and no device has yet read a registry an actual installer run
  wrote;
- a release carrying a companion, since the two prereleases that shipped
  `ritornello-files-mount-<version>-<arch>.tar.gz` (beta.2 and beta.3): no
  device has yet had the core recognise one in GitHub's own listing, nor
  `ritornello-install` place one fetched from a release. The companion has
  since moved to its own numbering (`1.0.0`), which no release has carried
  yet;
- `ritornello-install` removing a plugin on the Pi (unchecking it) and then
  placing it again (checking it back). Each direction is covered by tests
  that run the generated script for real, but the round trip has not been
  run on the device;
- the note of what an install placed being written **before** the process
  leaves. On a device that write is followed by an exit that does not
  return, and the note is what stops a release that fails to start from
  being reinstalled every night; here the exit is a test closure that
  returns like any other, so the ordering is a property of the code's
  shape rather than something observed;
- `ritornello-install` leaving an up-to-date device alone. The comparison
  with the registry, the "already up to date" stop before any question,
  and the survey reading the updater's `placed.json` are tested against
  computed plans, a fake of the steps that follow, and the survey run
  under `sh` on a temporary root — never against the Pi, whose registry
  was written by an installer that recorded only the core and the
  companion, so its first run with this one places every plugin and pack
  once more. What has been measured on the Pi, read-only: its
  `placed.json` (`ritornello:ritornello 0644`, in a `0755` directory) is
  readable by the `dietpi` account, and its content, captured, is what the
  survey's parser is tested on.
- `files-mount` 1.0.1 remounting a share whose "writable" toggle changed.
  The predicate is tested against the `/proc/mounts` line captured on the
  Pi in the state it fixes (declared writable, mounted `ro`), but no
  `umount --lazy` followed by `mount.cifs` has run on the device: neither
  the remount while a track of that share is playing, nor the cover
  archive writing once the share is back `rw`.

Every one of those is covered by unit and integration tests that fake the
privileged step; none is covered by the privileged step itself.

**The release workflow has never run**, on this repository or before this
project's own self-update work began — it fires only on a `git tag`, and no
tag has been pushed since. Consequently:

- "publish only what changed" is proven by running
  `scripts/changed-components.sh` by hand against a handful of refs on this
  checkout, and by reading `.github/workflows/ci.yml`, not by a real
  release. The first `git tag` pushed to this repository is the first real
  test of the whole workflow;
- `fetch-depth: 0` on the `publish` job is load-bearing and unproven:
  without it, the checkout has no tag history, `git show <ref>:...` finds
  nothing, `changed-components.sh` receives no previous ref, and the
  release publishes **every** component instead of only what changed. That
  failure mode is safe — nothing is lost or corrupted — but silent, and
  from the outside it looks exactly like the feature working;
- the guard added by this task, which refuses to draft a release that
  changed a systemd unit, a polkit rule or the updater without the notes
  saying "Action required" (`scripts/release-notes-guard.sh`), has been run
  by hand against commits of this repository, never inside the actual
  GitHub Actions job;
- nothing about the per-component versioning scheme itself — three
  archives named after different numbers, a catalogue read from one
  page of a hundred releases — has been exercised by an actual device
  fetching an actual release.

**Repeat-one: partly measured on a bench, never on the device.** Two things
are unverified:

- Repeat-one on a CD: the seek back to the playing track's start lets an
  instant of the next track through; its length has never been measured (no
  CD drive was available);
- mpv's `loop-file`, which the core arms for the files source under
  repeat-one, was measured on the development bench (mpv 0.37.0 under WSL),
  never on the Pi: a file in a playlist loops without being reloaded, and an
  unreadable entry is tried once, after which mpv moves on to the next
  entry. The mpv version the device runs may differ.

**The CD insertion handling has never met a real drive.** The plugin reports
an open tray, treats an open tray (seen by its two-second poll) or
Ritornello's own Eject as a confirmed removal, and then forgets the resume
point, in memory and in `state.json`, and the shuffle order. A readable disc
read after a confirmed removal, or one with a different TOC, counts as an insertion; the
same TOC with the tray closed is a presence flicker and changes nothing; the
first disc seen after startup is not an insertion. All of it is proven only by
tests that inject drive events, since the owner has no CD drive. The same holds
for what an insertion then does: the notification that announces the disc
carries a play request (switch, wake and switch, or play if active, per the
"on insertion" setting) and the core's answer to it, a `Play` from the start of
the disc, has never been seen with a drive. One limit is
known in advance: a slot-loading drive may never report `CDS_TRAY_OPEN`, so
the same disc pulled and pushed back by hand would read there as a flicker (no
insertion, resume point kept). Ritornello's own Eject is unaffected.

**Armed tracks (Stop keeps what Play would start) have never run on the
device.** The behaviour is proven by tests with fake sources and a fake core
loop; four things remain unobserved:

- the cd on a real drive: a known disc arming its track at insertion, then the
  MusicBrainz lookup at insertion (a network round trip while nothing plays),
  and Next and Previous moving the armed track without any mpv action;
- the radio on the Pi: Next and Previous while stopped moving the armed station
  without tuning it, and the table reshuffle following the armed station by URL;
- a **playing** file described from the path `files` declares with the identity
  (`source` contract 1.4) rather than from mpv: the race it closes (mpv naming
  the next file before the source declares it) was measured on the Pi, the fix
  only reproduced with ffmpeg-made files in tests. Embedded lyrics are now read
  by `lofty`, not FFmpeg, and were compared to FFmpeg's reading only on files
  tagged on a development machine;
- an armed file read on a **sleeping NAS**: the tags and the embedded cover are
  read from the share under a deadline, and what the owner sees while the share
  spins up, and the late answer being dropped, were exercised only with a read
  made slow on purpose;
- what a real MPD client shows while stopped. Traced in the code only: `status`
  answers `state: stop` without a song, and `currentsong` answers the armed
  track; no client has been pointed at it in that state.

**The sleep timer and the alarms have never run on the Pi.** Both are proven
by tests with a fake player and tokio's paused clock, the console's rendering
by tests on composed lines; nothing below has been observed on the device:

- the fade's **audibility** on the real output: twenty linear steps of 500 ms
  on mpv's volume, whether that sounds like a fade or like steps on the Pi's
  card or a Bluetooth speaker, and whether a step that mpv answers late
  stretches it;
- the **order of mpv's events** the end-of-track wait relies on. Two cases
  are read from the code, not measured: after a Play, if mpv does not notify
  the initial `playlist-pos`/`chapter`, the first real track change only
  records the position and one boundary is swallowed (the 5-minute cap then
  ends the wait); and on a CD resume, a `playlist-pos` 0 arriving before the
  disc is open could read chapter 0 against the resumed chapter as a
  boundary and start the fade one track early;
- **stations whose ICY never changes** — a fixed slogan in place of the
  title, a stream whose `metadata` plugins stay silent, a third-party source
  that declares no identity — find no boundary and always reach the
  5-minute cap before fading;
- the **alarm catch-up after a real update**, and after a **rollback**. The
  rollback consumes the installer's marker and the restored core reads the
  rollback's own report, whose instant is the rollback's, not the original
  stop's: an alarm whose minute fell between the original stop and the
  rollback, more than about a minute before the latter, may be missed.
  Closing that gap needs the updater to carry the first instant, and the
  updater is outside this feature's bounds;
- the **marker's freshness window** (ten minutes, see [the update
  restart](interface.md#automatic-update-policy)): a crash or a manual
  restart inside it is taken for the update's restart, so the sleep timer
  is resurrected and missed alarms are caught up, where any other restart
  would drop the one and catch up nothing;
- **the Pi's clock before NTP sync.** A Pi has no battery-backed clock;
  until the network sets it, `fake-hwclock` gives the time the device last
  saved, and an alarm due meanwhile rings late — or, its minute passed by
  the time the clock jumps forward, not at all. A firing minute recorded
  while the clock was far ahead is treated as stale rather than blocking,
  but that path too is tested, not observed. A sleep timer armed before the
  sync keeps a wrong wall-clock deadline (`ends_at_unix_s`): the countdown
  the displays show and the deadline written to `state.json` are off by the
  jump, while the timer itself, on the monotonic clock, still ends on time;
- **a rollback to a core without alarms.** That core does not know
  `settings.alarms` and rewrites `state.json` without them on its first
  write: the alarms are lost, and coming back to a core that has them does
  not bring them back. Read from serde's behaviour, not tried.

**The rollback only recognises "does not start."** It watches the service
failing to come up — systemd's start-limit plus `OnFailure=` on the unit —
which is what a marker-and-restart scheme can cheaply detect. A core that
starts, stays up, and misbehaves quietly (a bad decode, a protocol
mismatch nobody wired for, a corrupted file it degrades under rather than
rejecting) triggers nothing at all. There is no health check beyond "the
process is alive."

**`arm64` has never started on real hardware.** It is cross-compiled on
every tagged release like the other two architectures (see
[Architectures](#installing-from-a-release) above), but nobody owns a
board of that class to try it on.

**The contract refusal, and the "limited" state, are proven only by tests.**
The core refuses a plugin whose contract major differs from its own, or that
announces from before contract versions (see [plugins.md](plugins.md)), but
no contract major has ever moved in this project's history — there has been no
real wire break to refuse. The same goes for "limited", a newer minor of a
contract the core also speaks: no real plugin is in that state at release.
Both paths are exercised by unit tests that fabricate an announcement, not by
an actually incompatible plugin built against another version of the
protocol.

**The upgrade across the bootstrap break (`PROTOCOL_VERSION` 1 to 2) has
never run on a device**, and neither has a rollback across it. It is this
project's first real wire break: a core and a plugin on either side of it
refuse each other.

**That first break is not grouped.** A device installs an update with the
core it is *running*, and every release published so far predates the
grouped update: the core that will install 1 to 2 is an old one, and it does
what it has always done. From its code, traced and not observed:

- one privileged request per component, the plugins first, each restarted
  under the old core (which refuses them from then on), the core alone and
  last;
- if the new core does not start, the rollback restores **the core only**:
  the backup holds the last request's entries, and the last request placed
  the core alone. The new plugins stay, the old core refuses them, and **the
  device stays silent until someone acts**;
- the old core has no notion of a break, and its automatic policy installs
  everything out of step. **A device on "Check and install" or on "Check and
  install, third-party plugins included" that runs a published core will
  install the 1 to 2 break unattended and ungrouped**, at its first scheduled
  run after the release is published — the following night on a daily
  cadence — with the consequences above and nobody watching.

The safe way across that first break: **before publishing that release**, set
the automatic policy of every device to Off or Check (see
[interface.md](interface.md#automatic-update-policy)); then install it with
`ritornello-install` (see [Deploying](#deploying)), which places the core and
the plugins from the workstation, or with an Install pressed on the device by
someone watching that the new core starts.

**The grouped update applies to breaks installed by a core that carries it**
— the break after the next one at the earliest. What the code says it will
do then, traced and not observed (see [A breaking core is installed with its
dependents](#a-breaking-core-is-installed-with-its-dependents)):

- the compatible plugins install first, one by one. The dependents and the
  core then go in **one** privileged request, the core last, so the old core
  never meets a new plugin it would refuse for long (`install_group` in
  `crates/ritornello-core/src/update/mod.rs`). The request is applied entry by
  entry: a failure in the middle can leave some plugins placed under the old
  core but not restarted. Their old processes keep running; once those
  plugins restart, the old core refuses them until a second click finishes
  the group;
- if staging any member fails, no request is written and the old core keeps
  running with whatever the compatible step placed;
- a **rollback** (the new core failing to start, see below) restores the core
  and the plugins that request replaced, together
  (`undoing_a_grouped_update_restores_the_plugins_it_replaced` in
  `crates/ritornello-updater/src/rollback.rs`);
- the nightly update never installs the break, nor any plugin the running
  core refuses. **The grouped update and its
  rollback have never run on a device**: the whole of the above is covered
  by tests with a faked privileged step, a fake restart and a temporary root,
  and the real one-request group, the real `systemd` start limit and the real
  restoration of several plugins at once have not been watched. Nor has the
  old core's ungrouped path across 1 to 2 described above: it is read from
  the code of the releases already published, not observed.

The same holds, on a smaller scale, for a contract's major: a core and a
plugin speaking that contract on either side of the move refuse each other.

**The language-packs chantier has not been verified on real hardware,
physical display included.** Sixteen tasks rebuilt how text is resolved —
a plugin now emits only `(key, params)`, the core holds every language
layer and resolves through chosen language → fallback → English → the key
itself — and the whole rebuild is covered by the Rust and web test suites,
plus a parity test proving the core's own resolver and the browser's agree
on the same catalog. None of that has been watched happening on the
Raspberry Pi this project targets. In particular, the twenty-column console
display (`ritornello-plugin-console`) is exactly what an earlier defect
report on this project described as broken, and nobody has yet watched its
`no disc` become `pas de disque` on the real screen after a language
change — until that observation is made, this line stays, per this
project's own rule against shrinking this section on faith.

**No language pack has ever been installed on the device.** Building one,
publishing it, fetching it, verifying its digest, refusing a malformed one,
writing it, resweeping the registry and removing it are all covered by
tests that fake the network and use a temporary directory; none has run on
a Pi, and the pack job of the release workflow has never run at all — like
the rest of that workflow.

**Sources — third-party repositories — have never met a real third party.**
The list of sources, the fresh install of a third-party plugin, the
per-language install of third-party packs and the fourth automatic policy are
covered by tests that fake the network and by the web suites. Specifically:

- no third-party repository exists. Nothing of this has run against a real
  stranger's release, and nothing has run on the Pi;
- the parallel sweep's 20-second deadline is proven under a paused clock, plus
  one test over local sockets on the real clock with a short injected
  deadline; it has not been observed against slow hosts on a real network;
- a real third-party `catalogue.json` has never been read, so the install
  dialog's descriptions of a stranger's plugin have only met fixtures;
- **while only prereleases are published, a device on the stable channel is
  offered no fresh third-party plugin at all** — and the same holds while
  nothing is published. Whether a name is ours cannot be judged without our
  release list (`Worker::settle_without_release`), and a name that merely
  looks free would let a stranger be the only owner of one of ours; the core
  chooses to offer nothing fresh and to declare no conflict. This is deliberate
  and is today's situation for a stable-channel device, since no stable release
  has been published: a device that ticked "Offer prereleases" sees our
  release list and so sees the offers. Updates to third-party plugins already
  installed, and third-party language packs, are still offered in that state;
- a third-party language pack the pack reader refused is marked "do not retry"
  in memory only (`remember_manual_step` on the row), so the automatic policy
  does not fetch the same refused archive every night; the mark is forgotten
  when the core restarts, which costs one extra download per restart;
- `ritornello-install` leaves `ritornello-xlang-*` packs to the core: its
  per-pack step neither installs nor removes them, and it removes them only
  with the rest of `/etc/ritornello` on `--remove-all`. That is unit-tested
  against a generated plan, never run on a device;
- a core older than the one that introduced the fourth policy (reached by a
  rollback, or by a channel switch that installs an older core) discards the
  whole of `state.json` when it meets that value (see [the update
  policy](interface.md#automatic-update-policy)); this has been reasoned from
  the old loader and never tried by rolling a device back.

**The German, Spanish and Italian packs have not been reviewed by a native
speaker.** They were translated from the English catalogs, with the French
pack as a reference for meaning, and the only thing checked mechanically is
what the parity tests check: the same keys as English, the same `{named}`
parameters in every value. Wording, register and terminology (what a
preset, a source or a plugin is called) are unverified, and so is whether
the short status words still fit the twenty-column console display. The
first native reader to open one of these interfaces is its first review.

**The removal of the operator's own locales layer has been exercised on
exactly one device, by hand, and nowhere else.** The owner deleted
`/etc/ritornello/locales` on the one real Raspberry Pi this project has
(verified); the code and script changes that make that path unreadable
and unwritable everywhere else — the narrowed archive rule
(`update::archive::ETC_PREFIXES`), the trimmed `deploy.sh`, a fresh
deployment never creating that directory at all — have run only in this
repository's own test suite, never against a real deployment from scratch.

**The System alerts have never been seen on the Pi.** The warning triangle,
the processor alert and the under-voltage acknowledgement ([System
page](interface.md#alerts)) were checked by unit and component tests and by
screenshots of the built page served against a fake `/api`, nothing more:
no runaway process has been watched raising the triangle on the device, and
the acknowledgement file has never been written into the real
`StateDirectory`, nor read back across a service restart, nor voided by a
reboot.

**The privileged-plugin refusal has never been seen on the Pi.** Refusing
to install or uninstall `files` from the web UI — the route returning
403 before it stops the plugin, the archive check refusing its download,
the table and the dialogs showing the sentence instead of a button — is
covered entirely by unit and component tests built against fakes; nobody
has clicked "Uninstall" for the files plugin on the real device to watch
it stay running and declared, nor tried installing it from a release
archive to watch the refusal actually name `ritornello-install`. That
program now exists in this repository (see the next paragraph), but the
hand-off to it has not been seen on a device either.

**`ritornello-install` has never completed a cycle on a device.** It is
built, unit-tested and driven against fakes. The full `deploy/deploy.sh`
chain (`npm ci`, the builds, the `cross` build for armv7, packaging, the
inventory and `SHA256SUMS`) has been run in WSL up to the hand-over and no
further: the install step itself has not run. No install, update,
removal or total removal has run on a real Raspberry Pi until the end of
the delivery's own device trial, so nothing in [Deploying](#deploying) is
proven on hardware. In particular:

- it has never been launched from Windows or macOS, only from a Linux
  workstation (WSL). Since the `installer` job of `ci.yml`, it is
  **compiled and unit-tested** on Windows on every change, and on Apple
  Silicon macOS only when the installer's own crate changes or is tagged,
  so a macOS breakage coming from a dependency can stay unseen until then,
  and may first appear on the day an installer is to be published (the
  Intel macOS build is
  compiled only; the tests that
  replay the device script for real run on Linux alone, since that script
  needs the GNU tools of the device, not the workstation's), but never run
  against a device from either; in particular the Windows path, where ssh
  runs one connection per step and the terminal screens draw on the
  Windows console, has never been seen working end to end;
- going back with Esc has only been driven through scripted screens
  (`wizard.rs`'s tests): that `dialoguer` reads the key as "back" on the
  Windows console and on a unix terminal, and how the question asked again
  is redrawn under the answer it replaces, are read from its source, not
  watched;
- the installer's own publication channel has never run: the
  `publish-installer` job (the numbered release, the fixed release `installer`,
  the moved tag, the replaced assets) runs only on an `installer-v*` tag, and
  none has been pushed since it was written — the first one is its first
  trial, and the README's five links do not resolve until then. Whether the
  repository's release settings allow the fixed release to be edited, and a
  release created with `--latest=false` to stay out of "latest", has not
  been observed either. The instructions in
  [Installing on a device, without building anything](#installing-on-a-device-without-building-anything)
  describe files that do not exist until then;
- the newer-installer notice has only been tested against canned release
  lists. It reads the one page (100 releases) the installer fetches for the
  product release; an installer tag older than the hundredth newest release
  would not be seen, and nothing is said then;
- `sudo -S` (reading the password from its standard input) and `sudo -k`
  (dropping the cached credential) have never been measured on a device,
  whatever their documented behaviour;
- the ssh `ControlMaster` socket path it builds has never been measured on
  macOS, where the length limit on Unix socket paths is tighter;
- `inventory.json` has never been produced by a real publish job: the
  installer reads one generated locally by `scripts/install-inventory.py`,
  and the release workflow's own run of that step, and the `SHA256SUMS`
  line covering it, have not yet happened;
- the registry, `/var/lib/ritornello-install/installed.toml`, had never
  been written or read on a real device when this was first written. It
  has since been seen on the Pi (read-only, 2026-10-06: `root:root 0644`,
  recording the core and `files-mount`), but no installer run reading it
  back has been observed there.

**The move to one data directory per plugin has never run on a device.**
Every plugin now writes only inside its own
`/var/lib/ritornello/plugins/<name>/`, in place of the mix of fixed
`/etc/ritornello/*.toml` files and `/var/lib/ritornello/plugin-*.json`
files it used before — covered by the Rust test suite (including the
static guard that scans every plugin crate's own source for a stray path
outside that scheme) and by the end-to-end harness, never by a real
upgrade. In particular: `deploy.sh` creating each plugin's directory
(`mkdir -p`) and copying its default configuration into it **only when
absent**, an update archive's `initial-config/` entries landing in the
plugin's own directory rather than the old fixed locations, and the core
actually creating `/var/lib/ritornello/plugins/<name>` before a plugin's
first launch in service — none of it has been watched happening on a
Raspberry Pi, on a fresh install or an upgrade from an older release. See
[Moving data by hand](#moving-data-by-hand) above for what an operator
upgrading an already-deployed device would need to do themselves: there is
no automatic migration, and none is planned.

**Reading a switched-off plugin's version from its binary has never run on a
device.** The manifest block is read as bytes, bounded in size and time, and
covered by tests on fixtures and on binaries built on a development machine.
Reading it from the release binaries built for armv7, on the Pi, with their
real file sizes and the SD card's timings, has not been done.

**Known edges and debts in the code, recorded here rather than fixed or
dressed up as design:**

- The **four** places that rewrite `plugins.toml` on a live device — behind
  declaring a plugin, removing one, reordering the list, and the update
  worker appending the block of a plugin it has just installed — each read
  the file, transform the text and write it back, with no lock across the
  three steps. **An earlier version of this note claimed they were safe
  because none of them awaits anything between the read and the write; that
  reasoning is wrong and is corrected here.** Not awaiting keeps one task
  from yielding mid-window, but these run on *different* tasks of a
  multi-threaded runtime — three axum handlers and the update worker — so
  two windows can overlap in wall-clock time regardless. The atomic rename
  makes a torn file impossible; it does nothing about a **lost update**: the
  worker appends a block (reads V0, writes V0+block) while a move handler
  reads V0 and writes V0+move, and whichever renames last wins.

  Reach is narrow — the worker only writes this file on a *fresh* install,
  so it takes an operator acting on a different plugin from a second tab
  during one — and every loss is visible and undoable: a lost declaration
  shows as "Installed but not declared" and re-declares, a lost move is
  redone with one arrow. It is left unfixed deliberately, at the end of this
  project, because the fix is a refactor of three request handlers rather
  than a lock added in four places: they build their messages with
  `catalog.read().await` inside the very window that has to be locked, and a
  synchronous mutex cannot be held across that. The shape it should take is
  written out at `plugins::write_atomic`, where the next person to touch this
  file will meet it.
- `run_privileged_unit` (`crates/ritornello-core/src/update/mod.rs`)
  hard-codes the string `"systemctl"` rather than going through
  `SystemInfo::systemctl`, the field that exists precisely so a test could
  substitute `/bin/true` or `/bin/false` for it, the way the power-button
  tests already do. It is no longer untested — a `cfg(test)` red light inside
  that function lets a test answer for the unit, which is how the "the note
  of what was placed is on disk before the process leaves" and "a binary that
  could not be erased says so on the page" tests reach the code they are
  about — but the real `systemctl` is still never run here, and on a real
  failure the page shows systemctl's own generic message ("Job for
  ritornello-update.service failed", or a polkit `Access denied`), while the
  actual cause sits only in the journal.
- `archive::read` decompresses up to 64 MiB synchronously inside an async
  worker task, sharing the tokio runtime with the HTTP handlers. On a Pi 2
  that can hold one runtime thread for several seconds during an update. A
  comment on `run_privileged_unit` already notes that an I/O left without a
  deadline has made a page of this product disappear once before; this is
  the same shape of risk in a different place. Not observed to cause a
  problem on this project's own hardware, not fixed — flagged rather than
  silently carried.

`generic-input`'s rescan every five seconds (see
[plugins.md](plugins.md#ritornello-plugin-generic-input--inputs)) has only
run against fake nodes — regular files that `Device::open` refuses — on a
simulated clock. Nothing has yet observed, on the Pi, the infrared receiver
unplugged and plugged back in and the remote answering again within a tick
without a click on "Refresh", nor the single `warn` of a node that opens but
whose event stream cannot be started: no test reaches that path, since it
needs a real evdev device.

The two "playback stalled" lines (see [Audio dropouts](#audio-dropouts))
have been observed from the real core driving a real mpv 0.37, against a
local server that goes silent for 8 s, but not yet on the Pi, whose mpv is
0.40, nor against a real station cutting out. The pure logic behind them is
covered by tests that fail when it is broken; their timings in that
section are mpv 0.37's.

The core refusing to update itself while its root files moved (see [The core
updates itself only while its root files
stay](#the-core-updates-itself-only-while-its-root-files-stay)) has run against
a fake release server and a registry written by the tests, never on a device:
no `inventory.json` of format 2 has been published yet, no installer that
records identities has run on the Pi, and the one run that places the core's
root files again to record them has not been watched.

**Lyrics have never been seen on the device.** Everything in [the lyrics
chain](plugins.md#the-lyrics-chain) is covered by tests — the parser
against a real LRCLIB answer, the plugin's lookup and matching against
captured LRCLIB answers, the files plugin against temporary files on a
local disk, the page and the files journey of the end-to-end harness against a
`.lrc` beside a track — but none of it has run on the Pi:

- lyrics **embedded in tags** have been read from test files tagged on a
  development machine (mp3 `USLT`, flac `LYRICS` and `UNSYNCEDLYRICS`, m4a
  `©lyr`), with ffmpeg 6.1.1 and mpv 0.37 — never from the NAS's own files,
  as tagged by whatever tool tagged them, and never through the Pi's mpv
  0.40, whose key names could differ;
- a `.lrc` **read from the SMB share** — its encoding (the Windows-1252
  fallback is covered by tests on real bytes, `’`, `œ` and `…` included, but
  no file actually written by a Windows tool on the NAS has been read), its
  case on a share mounted case-insensitively, and the circuit breaker's
  bound on a NAS that has to spin up — has not been tried;
- **archiving a `.lrc` onto the share** has never written a file there: not
  the `archive_lyrics` switch on the page, not `files-mount` 1.0.2 (which
  only adds that field to the roots table) on the device, not the write
  through a temporary and a hard link on a cifs mount — nor, where that
  mount refuses hard links, the exclusive-create fallback;
- **the plugin's preferences moved out of the root helper's `Root`** (the
  `files` plugin now writes `archive_covers` and `archive_lyrics` from a row
  of its own, beside the share's fields): no device has yet run a helper
  built from that split against a table carrying them, nor had its real
  `media-roots.toml` rewritten by such a plugin — the tests cover the
  layout byte for byte, and the old flat row's reading of it, on fixtures
  only;
- **LRCLIB under real use**: its behaviour is known from a handful of
  requests made by hand on 2026-11-02 (the 503 for an unknown song, the
  ±2 s tolerance, the twenty versions of "Get Lucky"). Nobody has watched
  a day of radio go through it: how often a real station's song is found,
  whether the ten-minute spacing and the pause after a 503 are enough for
  LRCLIB not to throttle the device, or what `Retry-After` it actually
  sends — none has been observed. Nor whether three seconds is long enough
  for the Pi's first measured duration of a file on a sleeping NAS; past it,
  the song is searched without a duration and the version LRCLIB picks is
  cached;
- the **switch from `lrclib` to `lrclib-lyrics`** (the plugin's name in
  beta.9, and its name since) has been read from the code, not performed:
  uninstalling `lrclib` from the page and adding `lrclib-lyrics`, or the
  same through ritornello-install, where `lrclib` shows as a third-party
  plugin once the release no longer lists it;
- the **`lyrics` display frame** has no consumer: no bundled display asks
  for it, so the relay has only run in tests;
- the **dialog following the song** has been checked in the end-to-end
  harness (a desktop browser, a local file) — not on a phone, not against a
  radio whose position a plugin anchors, and not for how far the highlight
  drifts from the singer on a real stream's buffering.

**`ritornello-plugin-web-streaming` (see
[plugins.md](plugins.md#ritornello-plugin-web-streaming--web-streaming)) has
not yet been run, as a whole, on the device.** What has been measured on the
Pi (a 32-bit armv7l Raspberry Pi 2, mpv 0.40, Python 3.13.5) is the
yt-dlp zipapp's start-up and resolution times, the same times under the
service's hardening, that mpv 0.40 honours `script-opts` set at run time,
and the cost of the network guard (about 0.15 s per `-J`). Nothing else of it has been seen
there. In particular:

- the `ytdl://` addresses handed to mpv were measured on **mpv 0.37 only**
  (WSL): that mpv goes to the hook and makes no direct connection first;
  mpv 0.40, the device's, has not been observed doing the same;
- how the core steers mpv's hook (the hook script never unloaded, `http(s)`
  excluded from its fallback at launch, one `script-opts` change per `Play`
  naming the plugin's yt-dlp or `/bin/false`) was measured as a whole on
  **mpv 0.37 only**, 25 runs per case with no delay between commands (`ytdl://`
  loads reach the wrapper 100/100, against 25/100 with the former toggle);
  that the option change reaches the hook before the load on the device's
  0.40 has not been observed;
- that `ytdl_hook-exclude=.` neutralises every non-`ytdl://` load (a failing
  radio stream never runs yt-dlp) is **reasoned from mpv's source, not
  measured**, on 0.37 or 0.40: every non-web load ran `/bin/false` in the
  measurements, which the counters could not see. Likewise, during a web
  Play, the http entries of a flat playlist the hook expands are excluded, so
  they do not reach the wrapper and simply fail; that has not been tested;
- the plugin has **not been run on the device at all** yet: the owner will
  test it from a beta release;
- the **record of a failed playback** (`last-playback-failure.json`) is
  written by the wrapper from yt-dlp's stderr, and was tested with a stand-in
  `yt_dlp` that writes there the way yt-dlp's `write_string` does; its codes
  come from yt-dlp's wording (`Requested format is not available`, `No video
  formats found`), not from a capture of each case;
- the **progress lines** of `--progress-template` that the download reads
  are hand-written, not captured from a real yt-dlp, and no download to a real
  `rw` share has been run;
- the **residual mpv exposure** is accepted, not closed: everything mpv
  fetches itself (redirects, m3u/pls playlists, HLS/DASH manifests, the
  second resolution of a host) escapes the guard, and can be made to send
  GET requests to hosts of the local network (see
  [plugins.md](plugins.md#never-the-local-network)). A guarding proxy owned
  by the plugin is a planned follow-up;
- the **deno path** (the plugin's own deno, a fallback runtime on x86_64 and
  aarch64) has never run on x86_64 or aarch64 hardware, and deno's integrity
  rests on a published sum only. On the device, no runtime that helps exists
  (node 20 is unsupported, node 22 is about 4 times and QuickJS about 20 times
  slower than none), so the fallback has only been exercised with stand-ins;
- the **plugin's own node on armv7** has never been installed by the plugin
  on the device: its chain was checked on a workstation against the real
  signed list of v22.23.4 and the real 25 MB tarball (signature, sum, and the
  107 563 500-byte `bin/node` taken out alone), but that binary has never been
  run by the plugin, the time its extraction and its first `--version` take
  on the Pi has not been measured, and its update to a newer node 22 has only
  been exercised with stand-ins. The node 22 measured on the device (28.8 s
  for a video that needs a JavaScript challenge) was one installed by hand;
- the wrapper runs Python with **`-S`** (no site-packages) and relies on the
  **system CA store** (`ca-certificates`) for TLS; whether the device has it
  and that yt-dlp still plays without site-packages there is to be checked;
- the plugin's **admin page has never been seen rendered** in a browser: it
  is tested in jsdom only, and the end-to-end journeys do not open it;
- the **headphones key** of the source bar (the source's icon) has never
  been looked at either, on the page or on a device;
- about 6.5 s before the sound of each video, playlist entries included, is
  a measured limit (mpv resolves each entry when it reaches it), not a
  verified-good behaviour of the whole chain;
- the **player cache** the wrapper switches on (yt-dlp's preprocessed
  YouTube player, 29.7 s down to 15 s per video with a JavaScript challenge)
  was measured by hand on the device, not through the service: that the
  plugin's `--cache-dir` is then written by the service user, and the time
  saved under mpv and in a download, are to be checked. The import it adds
  to every run (YouTube's extractor package) has not been timed on the Pi
  for a run of another site;
- **downloads in mp3 or m4a** have been converted by a real ffmpeg (6.1.1) on
  a workstation only: how long ffmpeg takes on a Pi 2 for a track and for a
  long mix (the deadline is an hour), and whether Debian's ffmpeg on the
  device has `libmp3lame`, are not measured. An m4a straight from YouTube
  (DASH, which yt-dlp would have repaired with the ffmpeg it is denied) is
  kept as it comes; that it plays and takes an embedded cover has not been
  checked;
- a **cut** (the part of a single video kept) was made by a real ffmpeg
  (6.1.1) on a workstation only, on tones it generated: 2 to 5 s of 10 s
  kept 2.9 to 3.1 s in opus, m4a and mp3 copied, and in a webm converted to
  mp3. Debian's ffmpeg on the device, a real YouTube download, and how long
  a copy of a long mix takes on a Pi 2 are not checked; nor has the dialog's
  row of fields been looked at on a phone;
- **covers written into the file** were read back with `lofty` on
  workstation files (mp3, m4a, opus); that the core shows them for a
  downloaded track, and that `files` shows a track's own `<name>.jpg` on the
  device, have not been seen.

**The remote lock has never been tried with the real receiver.** Its long
press (the key that toggles the lock, while generic-input ignores the other
keys) was built and tested with injected key events, never with the MCE remote
on the Pi. Whether that remote's key reports a hold the way the 2-second long
press assumes is unobserved: a press, then the kernel's autorepeat, then a
release. The kernel's input core drops a repeated press on a key that is
already down, so through evdev two presses are always separated by a release.
The real risk is the reverse: a receiver whose held key arrives as release and
press pairs (an RC5 or RC6 toggle bit flipping, say) restarts the hold on each
pair, so the long press might never reach 2 seconds. The console's LOCKED and UNLOCKED
displays have not been seen on the device either. No preset binds a lock key;
the owner binds one with Learn on the generic-input page ("Lock (long press)").

**Reordering by finger has only run in Chromium's touch emulation.** Dragging
a row by its handle with a finger (plugins table, `files` playlist, radio
stations, web-streaming presets) is covered by Playwright journeys that
dispatch touch gestures through the Chrome DevTools Protocol, in Chromium
only. It has never been tried on a real phone or tablet, in iOS Safari, or in
Firefox. Neither has the auto-scroll near the window's edge on a touch screen,
nor the 0.4 s press a finger now needs before a row is grabbed (its length, and
the vibration that marks the grab, were chosen without a real phone in hand).
The `ReorderList`/`ReorderHandle` kit components were added without bumping
`UI_CONTRACT`, so a `files`, `radio` or `web-streaming` page built against
this kit does not load on an older core; that was accepted, and the behaviour
(a page shown as unavailable) has been read from the code, not observed.

Not something left unverified, but worth recording here for whoever meets
its traces in the history: `plugin_action_refusal`, the scaffold that made
every not-yet-wired plugin gesture refuse honestly instead of silently
doing nothing, was retired once the last gesture (reordering) was wired.
Nothing depends on it any more; it was dismantled on purpose, not
forgotten.

**The lock sound was measured on mpv 0.37 / FFmpeg 6.1 only, and never heard
on the Pi (mpv 0.40 / FFmpeg 7.1).** The Task 1 spike chose to mix the chime
into what plays (the music is never lowered): with mpv's `ao=pcm` output and
a residual (notch) detector, 20/20 add/remove cycles were clean at 48 kHz with
the equalizer on, and 5/5 for each variant (48 kHz equalizer off, 44.1 kHz
equalizer on and off, sound C, a stereo bed, the rock preset); the largest
residual was 0.0033 against a threshold of 0.01, with no gap, no lost sample
and no output reinitialisation. `ao=pcm` cannot show ALSA underruns or
latency, so neither the live mix nor the idle chime was heard through a real
sound card (under `ao=pcm` the idle chime runs untimed). Unverified on the Pi:
the mix rebuild, the idle load's event order behind the gate, and the
`loadfile` named options there; and whether a seek within the ~1.2 s the chime
stays in the chain replays it. After a band moved live (`af-command`, which
mpv's `af` never records), the core mixes the chime into the chain `af`
holds, not the setting's, so the equalizer's entries are written with the
arguments they already had. That mpv then keeps those entries, and the live
gains in them, was measured on the same machine (20 chimes after a live
`af-command`, rock preset, 48 kHz): no click at the add nor the removal
(largest residual 0.0023 against 0.01), and the 1 kHz level stayed at the
live gain (0.3885, against 0.2750 for the gain written whole) through both.
Rebuilding the entries from the setting instead clicked at every chime
(20/20, residual up to 0.237), and any whole write that changes an entry's
arguments clicked 19/20.
**The chime while paused** was measured on the same machine only (mpv 0.37,
`ao=pcm`), never heard on the Pi. A seekable file at 48 kHz with the equalizer
was clean 20/20: no music in the chime section (1 kHz energy 0 against a 3e-4
threshold), the chime bit-identical to a pure render, the position restored to
0 or -1 sample; 44.1 kHz with the equalizer off and unlock sound C, 5/5 each.
That needed a flush seek (`absolute+keyframes`) before unpausing and waiting for
the restored chain's `audio-reconfig` before the exact seek back; without the
wait the restore seek was lost once in about 49, and the guard is reasoned, not
proven. A non-seekable stream (radio) is not seeked: the listener may hear about
one audio buffer of music (about 0.2 s on the device, unverified) at the unpause
before the chime, and the stream ends up about 1.4 s further behind live. A
radio paused long enough for its server to drop the connection, woken by a
paused chime, may reach the end of what it holds: mpv would then go idle and
the core's stream retry would restart the radio by itself. Not measured; the
~1.4 s the chime consumes is likely covered by the read-ahead. Each
step of a paused chime runs on the core loop within a total budget of its
own (the route's questions 1 s, the start 1.5 s, the end 1.5 s), so an mpv
that stops answering holds the loop at most about 4 s on a lock press; an
end that gave up has still written its pause, chain and seek for an mpv
that answers late, and the resume rewrites the chain before the music can
be heard. Tested against a scripted socket that stops answering, on the dev
machine; the budgets were never spent against a real mpv, and how long the
Pi's mpv takes to answer these commands under load is not measured. A chime
mixed into
playback is built on the filter chain mpv actually holds (rebuilding the
equalizer entries after a live band change clicked 20/20).
A second chime during an idle one replaces it
(the core does not ask mpv, which answers then as for a real file); that was
run on WSL against mpv 0.37 with the timed `ao=null` output only, and a chime
asked for in the few milliseconds between an idle chime's load and its
`start-file` still goes by mpv's own answer.
