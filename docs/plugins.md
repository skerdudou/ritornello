# The plugins

Plugin architecture: the core (`ritornello-core`) orchestrates plugins —
separate processes communicating over Unix sockets (line-delimited JSON
protocol) — of four kinds: **source** (content to play: radio, CD, audio files),
**input** (remote control), **display** (screens) and **metadata**
(now-playing metadata). Each kind has a stable interface; adding a new
plugin (e.g. a Bluetooth source, an OLED display) does not touch the core.

`ritornello-core` loads `/etc/ritornello/plugins.toml` at startup (see
`deploy/plugins.example.toml`): each entry only needs a `name` and the
path to its `exec`utable. The kind(s) a plugin serves (`source`,
`display`, `input`, `metadata`) and whether it ships an **admin page**
are not written in the manifest — they are properties of the *binary*,
which announces them to the core itself when it starts (see [Declaring
the plugins](#declaring-the-plugins)). The admin page, when there is
one, is served by the core under the same origin, with a link shown on
the home page (`http://<host>:8080/`) — no configuration line to know
about, hence nothing to forget.

A plugin's death is tolerated: it is marked unavailable on the config
page, the others keep working. None of these plugins is Pi-specific:
`ritornello-plugin-radio` and `ritornello-plugin-cd` are pure portable
Rust, `ritornello-plugin-generic-input` and `ritornello-plugin-console`
only depend on generic Linux hardware (respectively a USB infrared
receiver recognized by `evdev`, and a `/dev/ttyN` console) — not on GPIO
or any Pi-specific bus.

## Declaring the plugins

`plugins.toml` is not user data — it is the list of which installed
binaries the core launches — and `deploy/deploy.sh` treats it as such.
Each entry now needs only two keys:

```toml
[[plugin]]
name = "radio"
exec = "/usr/local/lib/ritornello/plugins/ritornello-plugin-radio"
```

There is no `kind` key. The kind(s) a plugin serves, and whether it has
an admin page, are announced by the *binary* over a **register socket**
that the core opens before launching a single plugin:

1. The core binds its register socket first, then launches every
   plugin. Each one receives three arguments: `--register <path>` (the
   core's register socket), `--name <name>` (the name under which the
   manifest declared it — the plugin echoes this back verbatim in its
   announcement rather than inventing its own identity), and
   `--socket-prefix <prefix>` (the base path for the sockets *it* is
   responsible for binding).
2. The plugin binds its own sockets — `{prefix}-{kind}.sock` for each
   kind it serves (`source`, `display`, `input`, `metadata`), plus
   `{prefix}-admin.sock` if it has an admin page — and **only then**
   connects to the register socket and writes a single line of JSON
   describing exactly what it just bound, e.g. (trimmed: the SDK also
   sends `catalog`, the plugin's own translations, described below, and
   omitted here for length):

   ```json
   {"name":"mpd","kinds":["input","display"],"admin":true,"covers":true,"protocol":2,"contracts":{"display":{"major":1,"minor":0},"input":{"major":1,"minor":0},"admin":{"major":1,"minor":0}},"version":"0.2.0","repository":"https://github.com/skerdudou/ritornello"}
   ```

   before closing the connection. That last flag is a display's opt-in for
   the bytes of album covers, described with the display protocol
   below — like `admin`, it is **derived** from what the binary actually
   implements rather than asked of its author, which is the invariant of
   this handshake: an announcement cannot lie.

The announcement carries five more fields, `protocol`, `contracts`, `version`,
`repository` and `catalog`, all **derived** the same way `admin` and
`covers` are — the SDK writes them, never the plugin's author, so an
announcement cannot misreport any of them. The version is
`env!("CARGO_PKG_VERSION")` and the repository is
`option_env!("CARGO_PKG_REPOSITORY")`, both expanded in the *plugin's own*
crate by the `ritornello_plugin_sdk::declare_runtime!()` macro: written inside
the SDK instead, they would report the SDK's, since that is whose `Cargo.toml`
a Rust binary compiles against. The macro expands them into a block embedded
in the binary (see [The manifest block in your
binary](#the-manifest-block-in-your-binary)) and the announcement is built
from that block, so the two cannot disagree. That is also why it is a macro
rather than extra parameters — `env!` expands where it is written, and the
next derived field then costs nothing at ten call sites.
`contracts` holds one `major.minor` version per wire contract the plugin
speaks: one for each kind it registered (`source`, `display`, `input`,
`metadata`) and `admin` when it serves an admin page. `protocol` is
`ritornello_proto::PROTOCOL_VERSION` as the plugin was built: the
**bootstrap** number, which only guards the announcement's own format (it
carries the contract versions, so it cannot be versioned by them) and moves
when that format breaks or a contract is added.

### Where a plugin keeps its data

**One directory per plugin, and nothing written anywhere else.** The core
launches every plugin with `RITORNELLO_PLUGIN_DATA_DIR` set to
`{RITORNELLO_PLUGIN_DATA_ROOT}/<name>` — `/var/lib/ritornello/plugins/<name>`
by default — and creates that directory before the plugin's first launch.
A plugin reads it with `ritornello_plugin_sdk::data_dir()` and writes every
file it owns underneath: its settings, what the operator produced through
its admin page, its state, its caches. Nothing else — no other path under
`/etc/ritornello` or `/var/lib/ritornello` — is a plugin's to spell.

This is a convention, not a lock: every plugin runs under the same account,
in the same sandbox, and nothing at the OS level stops one from writing
elsewhere. It is held instead by `ritornello-core`'s own test suite
(`no_plugin_spells_a_data_path_of_its_own`), which scans every plugin
crate's production source for a literal path under either root and fails,
naming the file and the line, the day one appears outside
`ritornello_plugin_sdk::data_dir()`.

**One directory, and removing a plugin's data is removing it.** This is why
it matters beyond tidiness: a third-party plugin uninstalled from the admin
UI, or a bundled one whose data an operator wants gone, is one `rm -rf`
away — not a hunt through `/etc/ritornello` for files nobody remembers the
name of.

Two things are not plugin data, and stay where they have always been:
`plugins.toml` (`/etc/ritornello/plugins.toml`), which the *core* reads and
rewrites — it says which binaries to launch, not what a plugin produced —
and `RITORNELLO_INPUT_PRESETS` (`/etc/ritornello/input-presets`), the
bundled remote-control presets the repository ships and `deploy.sh`
installs, read by `generic-input` but never written by it. The `files`
plugin's own data directory is also the root helper's one fixed, documented
location (`/var/lib/ritornello/plugins/files`, `FILES_DATA_DIR` in
`crates/ritornello-files-mount/src/bin/media-mount.rs`), spelled out rather than derived at runtime because the
helper consumes no archive, and no environment except `RITORNELLO_USER`: it
reads `media-roots.toml` under that one fixed path, `/etc/passwd` (to turn
`RITORNELLO_USER` into the `uid`/`gid` the mounts get) and `/proc/mounts`
(what is already mounted), hands `credentials/<name>.cred` to `mount.cifs`
as an option — it is `mount.cifs` itself that reads that file's content,
never the helper — and forms the one other path that is its to form,
`/mnt/ritornello/<name>` (never read from `media-roots.toml`, see [The
privilege boundary](#the-privilege-boundary) below).

Each plugin's own files, below, in its section.

One rule is worth stating here rather than there, because it is a trap: **a
cache that cleans its own directory needs a directory of its own.** `lrclib-lyrics`
keeps its lyrics cache in `cache/` under its data directory, never in the
data directory itself: opening the cache and emptying it from the admin page
both delete every file they do not recognise as one of their entries, and
anything a later version put beside them — a settings file, a state file —
would go with them.

### Writing a plugin of your own

A plugin built outside this repository is a **third-party** plugin, and the
core tells one from its own by the `repository` it announces and nothing else:
there is no flag to set and nothing for an operator to configure. Parsed as a
GitHub `owner/repo` pair it either is ours or it is not.

**A manifest with no `repository` key announces nothing, and the core then
treats the plugin as one of its own.** That is not an oversight, and it is the
one thing to get right when writing a plugin. "Announced nothing" is also the
state of every plugin that is switched off, dead, or not installed yet, and
those rows have to stay installable — so a component the core knows nothing
about is judged against the core's own release. If your plugin's name happens
to match one of ours, its row will offer our version of that name — to the
operator who clicks Install, and, while your plugin is running and therefore
announcing a version, to the automatic policy as well.

What stops it there is a second check, and it is worth knowing because it
decides whether the collision is a nuisance or a replacement: an install is
refused unless the binary the archive carries is named exactly as the `exec`
your `plugins.toml` entry declares. Our archives carry
`ritornello-plugin-<name>`, so a plugin of yours called `radio` but running a
binary named anything else is refused with its cause named, not overwritten. It
is only if you also named your binary `ritornello-plugin-radio` that ours
replaces it. Declaring `repository` avoids the whole question, and it is one
line. Four things follow; the rest of the contract — release assets, names
that are refused — is in [Publishing from your own
repository](#publishing-from-your-own-repository):

1. **Build the runtime with the macro**, `ritornello_plugin_sdk::declare_runtime!()?`,
   and give your crate a `repository = "https://github.com/<owner>/<repo>"` in
   its `Cargo.toml`. The core checks that repository's own releases for you:
   at most sixteen third-party repositories per check (those plugins
   announce, those installed language packs name and those the operator
   added), all asked at once under one 20-second deadline — one slow host
   costs only its own rows, never the whole check — and a repository that is
   not an
   `https://github.com/<owner>/<repo>` URL is left alone rather than guessed
   at: the updater speaks one API, and your row then reads "unknown" rather
   than claiming to be up to date.
2. **Name your archive the way ours are named**:
   `ritornello-plugin-<name>-<version>-<arch>.tar.gz`, where `<name>` is the
   name the device declares in `plugins.toml`, `<version>` is three
   dot-separated runs of digits — optionally followed by a semver prerelease
   suffix, `1.4.0-beta.1` — and `<arch>` is `armv7`, `arm64` or `x86_64`.
   Publish a `SHA256SUMS` beside it in the same release: an archive with no
   published digest is refused rather than installed unverified.

   A plugin name may contain a dash and so may a prerelease suffix, which is
   why the boundary between the two is found by reading from the left and
   keeping the first split whose right-hand side is a whole version. The
   practical consequence for you: do not end your plugin's **name** with
   something that parses as a version.

   If you publish your release with GitHub's **prerelease** flag, it reaches
   only the devices whose owner ticked "Offer prereleases" — that switch
   applies to every repository a device reads, yours included. A **draft** of
   yours reaches nothing at all: the core polls anonymously, and GitHub does
   not list drafts to a reader without push access.
3. **Your archive may carry your plugin binary and nothing else** — one file
   under `usr/local/lib/ritornello/plugins/`, no subdirectory, no second
   binary. No systemd unit, no polkit rule, no locale catalog, no initial
   configuration and no `plugins.toml.fragment`. Official archives may carry
   some of those because the core writes them itself, unprivileged, into
   `/etc/ritornello` and into `plugins.toml`; a third-party archive is refused
   if it carries any, and the refusal is shown on the page. You do not need a
   fragment to be installed fresh: when an operator installs your plugin from
   the page, the core writes your `[[plugin]]` block itself, from the name
   your repository offered and the device's plugins directory, never from
   anything in the archive (see [Publishing from your own
   repository](#publishing-from-your-own-repository)).
4. **That binary must be named after your own plugin**, not after somebody
   else's: the core refuses an archive whose binary is not the file
   `plugins.toml` declares as this plugin's `exec`, and refuses one whose
   declared `exec` lives outside `usr/local/lib/ritornello/plugins/` — the
   only directory the privileged installer writes to. Both refusals apply to
   official archives too; nothing here is a rule for strangers alone.

**Your log lines reach the owner's System page**, with nothing to do on your
side but write them. The core reads your plugin's stdout and stderr, tags
every line with your plugin's name, passes it on to journald, and keeps the
last 5000 in its "Full journal" (see [interface.md](interface.md#system-page)).
A `tracing_subscriber::fmt()` subscriber, as every official plugin uses, is
read as it is: its colour codes are removed and its timestamp is kept first.
A WARN or ERROR line, and anything written to stderr, also lands in "Recent
errors" — so keep stderr for what really is one. Each line is cut at 1 KB.
A plugin started by hand, outside the core, logs wherever its own output
goes, as before.

The automatic policy reaches a third-party plugin only under its fourth
setting, "Check and install, third-party plugins included", and then only to
**update** one the device already has from the repository it announces. No
setting ever adds a plugin or a pack by itself: a device does not fetch bytes
from a repository nobody vetted that it was never told to want.

The core judges every announcement with one function, at both doors an
announcement can come through — the startup rendezvous and a plugin
re-announcing hot, hours or months later — so the two can never disagree. The
verdict is one of three, taken from the first rule that applies:

- **refused** when the plugin is a *legacy* binary (its `protocol` is not the
  core's `PROTOCOL_VERSION`: built before contract versions, or for another
  core), when it declares a kind or an admin page **without** the matching
  contract in `contracts`, when it announces a contract it does **not**
  declare, or when the **major** of any contract differs from the core's. One
  refused contract refuses the whole plugin: a half-wired plugin is a state
  the core avoids everywhere else;
- **limited** when a contract's major is the core's but its **minor** is
  newer: the plugin is wired, connected and working, and the features added
  by the newer minor are inactive. Its other contracts stay normal, so a
  plugin speaking several (mpd: display, input and admin) is limited on one
  line only;
- **normal** otherwise, including a minor *older* than the core's.

A refusal wires nothing of the plugin, and its process is terminated when the
core owns it (`SIGTERM`, the same grace as switching a plugin off); when the
core does not own it, the log says so rather than pretending it stopped
anything. Either way the core keeps running and every other plugin is
unaffected — the same tolerance a merely dead plugin already gets. A plugin
refused at startup and re-announcing hot with a good announcement is wired:
the refusal is lifted. The configuration page names the cause and the
contract, for instance "Incompatible display contract: built for 2.0, this
core speaks 1.0", or "Limited — display contract 1.2, this core speaks 1.1:
some features of this plugin are inactive; update the core". The versions and
the contract's name are placed by the language rather than concatenated into
the sentence, and the name is translated (the same words the page uses for a
plugin's kinds, plus one for `admin`), never the wire word. `/api/status` carries
the core's own contract versions under `contracts`.

This refusal is deliberately **not** the `enabled` switch described below,
and persists nothing: no file is written, so a plugin refused today is
simply wired again the moment a matching binary replaces the incompatible
one — there is no manifest entry to undo, because there was never one to
write.

**What each number means.** Each contract's *major* moves at a break of that
contract (a rename, a removal, a changed type); its *minor* moves at a
compatible addition (an optional field, a variant nobody old receives), which
a serde default absorbs, so an older plugin and a newer core (or the reverse)
keep understanding each other. The contract versions live in
`crates/ritornello-proto/src/contract.rs`. `PROTOCOL_VERSION` is a separate,
nearly frozen number: it moved once, from 1 to 2, to introduce the contracts,
so that a pre-contract core and a post-contract plugin refuse each other; it
moves again only if the **announcement's own format** breaks, or when a
**contract is added** (a contract name is a closed enum in the announcement,
so an older core cannot even read an announcement that names a new one: it
logs it as unreadable and shows the plugin as silent). Either move
republishes everything. The decision is forced: the wire fingerprint test of
`ritornello-proto` serializes a sample of every message, one section per
contract plus the announcement, and compares it with a committed fixture. The
content of a contract's section cannot change unless that contract's version
goes strictly up — the test refuses to regenerate it otherwise — so a rename,
a removal or a changed type cannot ship without a bump. A bump of a major
republishes the core and every plugin that speaks that contract
(`scripts/changed-components.sh` refuses the release otherwise, reading what
a plugin speaks from `[package.metadata.ritornello]`: `kinds`, and
`admin = true`); a bump of a minor republishes nothing by itself. There is no
backward compatibility to maintain: breaks stay free, they are only
signalled. The wire is no longer a single version inherited by every crate,
nor is the product: the core and each plugin declare their own version, so a
device legitimately runs its components at different patch levels from each
other and from the core — that is not a misconfiguration to repair, it is the
point of the per-component release scheme. `ritornello-proto`,
`ritornello-plugin-sdk`, `ritornello-i18n` and `ritornello-updater` are the
exception and keep inheriting the workspace version, since none of them ships
as its own archive.

This "bind first, announce second" order is not merely a convention:
the SDK's `Runtime` enforces it structurally (see [Writing a `metadata`
plugin](#writing-a-metadata-plugin)) — each kind-specific builder method
binds its socket the instant it is called, and only `run()` writes the
announcement, once every requested socket already exists. The
announcement line is therefore a **readiness barrier**: once the core
has read it, it can connect to every socket it names with a single bare
`connect`, no retry loop needed. This replaces two guesses the core used
to make: retrying `connect` up to a hundred times, 100 ms apart, because
a plugin's socket might not exist yet; and probing the filesystem for up
to 2 s to learn whether a plugin had an admin page. Both of those delays
were paid **on every healthy startup**; a plugin that dies before
announcing, or never announces within the core's 10 s grace period, is
now named in the logs, and the delay is paid only on that failure.

That 10 s grace period **no longer condemns anyone**. The core owns the
register socket, so it keeps accepting on it for the whole life of the
process: the deadline only decides when startup stops waiting, never
what ends up wired. A plugin that announces at t+12 s — a cold boot from
an SD card, eight Rust binaries bringing up their runtimes at once — is
wired the moment it speaks, and so is a plugin restarted by hand weeks
later (its status lines are then **replaced**, not added to). A
`metadata` plugin arriving late takes its place **from the file**, not
the last one: the arbitration list is recomputed in full from
`plugins.toml` rather than appended to.

The status page therefore reports four states rather than two: wired
(`connected: true`), dead before announcing (`connected: false`),
**starting** (`starting: true`) — launched moments ago and not yet heard
from, which is normal and not yet worth reporting as a fault — and
**stalled** (`connected: false`, `stalled: true`) — the process is
alive, said nothing by the deadline, and may still speak. Only the last
two are worth waiting on; the first two are worth acting on.

Four, and `busy` is not a fifth: it sits on a different axis. These four
describe whether a *process* is alive and has spoken, and they are stored
state. `busy` describes whether an already-wired plugin's *admin page*
answers right now, is computed on every `/api/status` rather than stored,
and says nothing about liveness — see [A plugin's UI](#a-plugins-ui),
which describes the admin protocol's budgets and its `Ping`.

Starting and stalled are the same silence read at two different ages, and
they are mutually exclusive: a plugin gets ten seconds of benefit of the
doubt, after which its line is downgraded — but only if it still says
"starting" at that moment, re-read rather than assumed. A plugin that
announced itself, died, or was switched off in the meantime already says
something truer, and overwriting that would replace a fact with a guess.

**The death of a plugin the core did not launch is noticed too.** A
plugin restarted by hand escapes supervision — the core is not its
parent, so it will never see its exit code — and its death used to
produce nothing but a log line, leaving the page showing it as connected
forever. What the core does own are its sockets, and their closing is
now reported: the line flips to disconnected, and the name becomes
manageable again, so switching it on from the admin UI launches a real,
supervised process instead of being refused. Closing proves the peer
closed, not that the process died — either way it is no longer
reachable, which is what the page claims and all it claims.

Its **admin page goes with it**: the status lines stop advertising one, so
the entry leaves the top menu, and the core forgets the plugin's admin
backend along with any UI assets it had cached — `/plugins/<name>/`
answers a plain 404 instead of reaching for a closed socket. That last
part also fixes a development annoyance that had nothing to do with
death: the asset cache promised to last only "for the lifetime of the
plugin's process" but was never cleared, so a plugin restarted by hand
with a rebuilt `ui.js` kept serving the old one until the core itself
restarted. Re-announcing now clears it, which is the same act.

A dead `source` is also **unwired** from the core, exactly as it is when
the core watched the process exit itself: the two death paths must leave
the same state, or behaviour would depend on who launched the process.
Nothing switches to another source, though — nobody asked for this
shutdown. The music keeps playing, the active source keeps its name, and
it is the conjunction "active source X, plugin X not connected" that
carries the diagnosis.

This register/announce handshake is exercised end to end by the Rust
test suite (bind ordering, a plugin dying mid-registration, an unknown
or duplicate announcement, `metadata` ordering — see
`ritornello-plugin-sdk::runtime` and `ritornello-core::register`), but
has not yet been run on the actual Pi deployment: treat it as verified
by tests, not by hardware, until it has.

`plugins.toml`'s **order** still arbitrates one thing for `metadata`, and
it is now the only thing it arbitrates: between two plugins that both
*overwrite* the same track, the one declared **first in the file** wins,
whatever order they actually announced themselves in at startup —
network and process-start jitter would otherwise make the display
non-reproducible from one boot to the next. It no longer decides anything
beyond that tie — a plugin that only fills in what is missing never
competes with one that overwrites (see [Now-playing
metadata](#now-playing-metadata-the-metadata-kind)).

### Publishing from your own repository

Nothing in this section has run against a real stranger's release: no
third-party repository exists yet, and it was built and tested on a
development machine only (see
[installation.md](installation.md#what-has-not-been-verified)).

**How a device learns your repository.** From the `repository` an installed,
running plugin of yours announces, or the block in the binary of an installed
plugin of yours that is switched off; from the `source` of an installed language
pack of yours; or because its operator typed `owner/repo` into the sources
dialog (see [interface.md](interface.md#update-sources)). A device reads at
most sixteen such repositories next to ours, which is always read first and
cannot be removed. Only an `owner/repo` that GitHub's release list can answer
is read at all.

**What you attach to a release**, all in the same release, `SHA256SUMS`
included:

| What | Asset | Carries |
|---|---|---|
| A plugin | `ritornello-plugin-<name>-<version>-<arch>.tar.gz` | exactly one file, `usr/local/lib/ritornello/plugins/ritornello-plugin-<name>` |
| A language pack | `ritornello-lang-<lang>-<version>.tar.gz` (no architecture) | `pack.toml` and the module catalogs, the shape of ours |
| Digests | `SHA256SUMS` | a line for every archive above; **mandatory** |
| Descriptions and contracts | `catalogue.json` | **mandatory** with a plugin, the format of ours |

- **The one file is named after the plugin, exactly.** `<name>` in the asset
  name and in `ritornello-plugin-<name>` must agree; a bare `<name>` file, a
  second file, a nested path, a unit, a polkit rule or anything else beside
  the binary is refused, and the page says so. The core writes your
  `[[plugin]]` block itself, from the name your repository offered and the
  device's plugins directory.
- **A pack's `pack.toml` must name its own publisher.** Its `source` must be
  of the form `https://github.com/<owner>/<repo>` (a trailing `/` or `.git` is
  read too) and name the repository that published the archive (compared
  without case). A missing, unreadable or foreign
  `source` — ours included — is refused, and so is a `language` other than the
  one the pack was offered under. The device derives the directory from who
  answered and never from the archive: your pack lands in
  `ritornello-xlang-<language>-<12 hex digits>` (a hash of your `owner/repo`),
  so it cannot replace one of ours nor be replaced by another source's.
  Where two installed packs carry the same module, ours speaks unless the
  operator records a preference; between two third-party packs, the one
  installed first speaks, the id breaking a tie.
- **`catalogue.json` is required, and carries your contracts.** Its
  `contracts` entry, keyed by your plugin's bare name, says which wire
  version of each contract the archive of *that* release speaks (`protocol`
  is `PROTOCOL_VERSION`; list one contract per kind you declare, plus
  `admin` if you declare `admin = true`). The device judges an update
  against the core before downloading anything, from this entry alone. A
  release without a catalogue, or whose catalogue lacks your entry, cannot
  be installed or updated from the device (the page says why); only a
  manual install remains (what the device does with a break is in
  [installation.md](installation.md#a-breaking-core-is-installed-with-its-dependents)). List only the plugins whose archive is in that
  release: a plugin carried by an older release is described by that
  release's catalogue.

  ```json
  {
    "components": {"mine": {"kinds": ["source"], "description": "What it does"}},
    "contracts": {
      "mine": {"protocol": 2, "contracts": {"source": {"major": 1, "minor": 1}}}
    }
  }
  ```

  `components` is what the install dialog shows; only the entries for names
  your repository legitimately offers are ever shown (entries for a name the
  device already has, one of ours, or one a second source also offers are
  dropped), so a catalogue cannot describe anyone else's plugin.
- **Prerelease and draft flags behave as for ours** (see point 2 above).

**Names that are refused.** A plugin is offered *fresh* — to a device that has
none of that name — only when nobody owns the name and it is none of these:

- a name our release publishes, or any plugin already on the device, declared
  or not: a repository can never replace what exists by publishing its name,
  and an installed third-party plugin is updated only from the repository it
  announces;
- `core`; a plugin that ships with a companion and the companion itself
  (today `files` and `files-mount`); a privileged plugin — those are placed by
  `ritornello-install` alone;
- a name that is not a bare lowercase name (`a-z`, `0-9`, `-`, not starting
  with `-`) of **at most 46 characters** — its binary,
  `ritornello-plugin-<name>`, must stay within the 64 the privileged
  installer accepts — and any name beginning `ritornello-lang-` or
  `ritornello-xlang-`, which name language packs;
- **a name two or more sources offer**: the device believes neither, shows the
  row as contested naming every repository, and offers no Install until the
  operator removes one of them from the sources.

"Our release publishes it" means the releases this check reads — the newest
hundred, folded per component. A plugin this project stops shipping drops out
of that window and becomes, on a device that does not have it, a name a
stranger may be offered fresh.

No plugin is offered fresh, either, while a device cannot read a release of
ours (none published for it, or only betas with "Offer beta versions" off):
ownership cannot be judged against a release that was not read.

**What happens next.** The operator clicks Install, and a second confirmation
names your repository and says the plugin will run with the rights of the
others. That repository travels with the request, and the install is refused
if the check run at that moment finds the name offered by another one. The
core then checks ownership again, downloads, verifies the digest, places the
binary, writes the block and starts the plugin. Later updates come from the
repository your plugin announces; the automatic policy applies them only under
its fourth setting.

**Announce your `repository`, or none of that follows.** A plugin of yours
that announces none is, to the core, one of ours: it is never updated from
your repository — nothing tells the device where that is — and if our release
ever publishes its name, our archive replaces your binary, which the core
itself placed as `ritornello-plugin-<name>` (see [Writing a plugin of your
own](#writing-a-plugin-of-your-own)).

**A refused update is not always remembered.** An archive refused for
carrying more than its own binary marks its row, and is not fetched again
until a new version is published. An archive whose binary is not the file the
plugin's declaration runs, one that cannot be read, or one whose digest does
not match is not marked: under the fourth policy it is downloaded and refused
again every night, as a corrupted download would be, until you publish a
corrected release.

### The manifest block in your binary

A switched-off plugin is never run, so it cannot announce itself. To know its
version, origin and kinds without executing it, the core reads a small block of
data embedded in its binary, as bytes.

**Built with the SDK, there is nothing to do:** `declare_runtime!()` embeds the
block from your crate's `version` and `repository`, and from the `kinds = [...]`
line of its `[package.metadata.ritornello]` table when it has one, written on a
single line (`kinds = ["source"]`). Without that line, the switched-off row
shows its kind as unknown; nothing else changes.

**Not built with the SDK**, embed the block yourself. At any offset in the
file:

| Bytes | Content |
|---|---|
| 24 | magic, ASCII `RITORNELLO-PLUGIN-BLOCK:` (no proper prefix equals a suffix, so occurrences never overlap) |
| 1 | format, `0x01` |
| 2 | payload length `L`, little-endian `u16`, `L <= 512` |
| `L` | payload: UTF-8 lines `key=value\n` |

The payload must be valid UTF-8 and every non-empty line must contain `=`. The
key `version` is required, exactly once, non-empty, at most 64 bytes, with
characters in `[0-9A-Za-z.+-]`. The key `repository` is optional, at most once,
non-empty, at most 400 bytes, with no byte below `0x20` nor `0x7f`; give a full
URL. The key `kinds` is optional, at most once, at most 64 bytes:
comma-separated non-empty items in `[a-z_]` (`source`, or `display,input`); a
kind the core does not know is not shown. Any other key is ignored. Anything
else makes the block unreadable. Bytes after the payload are ignored.

- **Embed it exactly once.** Two blocks in one binary are read as unknown,
  never "the first one wins". The magic counts wherever it appears: if your
  own code needs it (to read your block back), never write it as a literal,
  and keep the optimiser from folding it into one. The SDK stores it masked
  and unmasks it through volatile reads for that reason, and our release
  packaging counts the markers in every binary it ships; check yours the
  same way (`LC_ALL=C grep -a -o -F 'RITORNELLO-PLUGIN-BLOCK:' <binary> | wc -l`
  must print `1`) on the optimised build you publish.
- **Keep the linker from discarding it:** in Rust a `#[used] static`, in C
  `__attribute__((used))`.

A minimal block in Rust, for version `1.2.3` and no repository. The payload
`version=1.2.3\n` is 14 bytes (`0x0e`, so the length bytes are `\x0e\x00`), and
`N` is 24 + 1 + 2 + 14 = 41:

```rust
#[used] static BLOCK: [u8; 41] = *b"RITORNELLO-PLUGIN-BLOCK:\x01\x0e\x00version=1.2.3\n";
```

Without a block, a switched-off plugin reads "version unknown" and is never
updated at night.

### Text, translations, and what a plugin owes the catalogue

Every user-facing string a plugin hands to the core — `SourceMessage::
status_text`, `AdminResult::Set::error_text` — travels as a `Text`, never a
finished sentence. `Text::Keyed { key, params }` names a catalogue entry
and its named parameters (`{done}`, never a concatenation); the core
resolves it through its own registry, at the device's chosen language, at
the moment the frame is **published** — not at the moment your plugin sent
it, which is also what lets a language change retranslate a status your
plugin has not repeated. `Text::Verbatim(String)` carries a string through
untranslated; it exists for text that is nobody's to translate (raw system
output, a path, an error a library raised in English) and has exactly one
sanctioned producer among this project's own plugins — `files`'s unknown
`NT_STATUS` path. Reach for `Keyed` first, and reserve `Verbatim` for what
genuinely has no key: the cd plugin's own status, for instance, is
`Text::Keyed { key: "no_disc", .. }` / `Text::Keyed { key: "cd_audio", .. }`,
never the literal strings "no disc" / "audio CD" that used to travel on
the wire before this chantier.

```rust
// A TOML pack, embedded like any other translation this project ships:
const MY_EN: &str = include_str!("locales/en.toml"); // no_disc = "no disc"

ritornello_plugin_sdk::declare_runtime!()?
    .texts([("en", MY_EN)])? // confides the catalogue; see below for the rule this enforces
    .source(MySource)?
    .run()
    .await?;

// Wherever your source declares what it is doing — the SDK hands you a
// `SourceOutcome` (or a `Notification`), and `status_text` is a builder
// call on it, not a field you fill in:
SourceOutcome::new(SourceAction::Noop)
    .status_text(Text::Keyed { key: "no_disc".into(), params: HashMap::new() })
```

**`Runtime::texts(...)` is what turns your embedded packs into
`Announcement.catalog` — you never fill that field yourself.** It is
chained onto `declare_runtime!()?`, before `.source(...)?` / `.admin(...)?`
/ whichever kind-specific method your plugin calls, and takes any number
of `(lang, source)` pairs, `source` being the raw TOML text
(`include_str!`, exactly as your crate already holds it). **The SDK
refuses to start if the `en` entry is missing or empty**: a plugin that
calls `texts(...)` is declaring it has real text, and the call itself
parses and validates every language passed, so a broken pack fails at
your plugin's own startup, not on somebody's screen. A plugin with
genuinely nothing to translate simply never calls `texts(...)` at all —
the SDK still announces `catalog: Some({})` for it, which the config page
reads as "confided nothing", never as a broken announcement.

**Your own keys travel inside your binary, never as a language pack.** A
third-party archive carries your plugin binary and nothing else (see point
3 above) — no translated text ships with it. What you embed at compile
time is what you pass to `Runtime::texts(...)`, one map per language —
the core folds it into the same registry as everyone else's, so **you are
not limited to English**: `Runtime::texts([("en", MY_EN), ("nl", MY_NL)])?`
confides both at once, unlike every bundled plugin today, which embeds
English alone and leaves its other languages to the language packs this
project itself builds and publishes from `deploy/locales/` — a choice
specific to how *this project's own* plugins are packaged, not a limit
the SDK imposes on yours. A language pack is a separate archive, though,
and a repository the operator reads can publish one (see [Publishing from
your own repository](#publishing-from-your-own-repository)): a device
installs one language in a single gesture from every pack on offer for it,
each in its own directory. A language you did not embed yourself reaches
your plugin's admin page only if an installed pack — ours, or a third
party's — covers your module's name; where two installed packs cover it,
ours speaks unless the operator recorded a preference (between two third
parties, the one installed first). Otherwise your page
falls back to whatever you embedded (see the paragraph below).

**The common vocabulary — "Play", "Loading", the generic error
sentences — travels with the core, not with you.** Your own keys resolve
against your own catalogue first, `common`'s next; but `common` itself
belongs to the core, seeded from its own embedded English regardless of
what any plugin announces. A device whose core carries no pack for a
language still resolves *your* keys correctly if you shipped that
language — your own announced catalogue answers before `common` is ever
consulted — while every `common` key around them falls through to the
core's fallback language, or to English. A user who picks a language
neither the core nor most plugins ship will see your admin page's own
sentences correctly translated, sitting next to buttons labelled in
another language. That is not a defect in your plugin, and it is not one
the core can paper over: it never invents a translation nobody handed it.

### Turning a plugin off

A third key, `enabled`, is optional and absent by default — absence
means active, so no `plugins.toml` in service changes meaning by
gaining this feature. It is not meant to be typed by hand: the switch
lives on the configuration page, and the core rewrites the file itself,
preserving whatever comments it carries.

Turning a plugin off **kills its process** — `SIGTERM`, then `SIGKILL`
if it lingers past a two-second grace — which is what actually frees
`/dev/sr0`, an evdev device, or a console: a plugin still running would
keep holding it regardless of what the core stopped calling. Turning it
back on relaunches the binary, which announces itself on the register
socket exactly as at startup, and is wired by the same hot-wiring path
a late announcement already takes — no restart of the core either way.

Switching off the active source hands over to the next one in the
cycle, or leaves the device with no source at all, which is a
legitimate state. And switching everything off does not fail startup:
if it did, the admin UI would disappear along with everything else, and
nothing would ever be switchable back on.

A switched-off plugin's binary is still updated — by hand, and at night
under the same scope rules as any other — but the update never starts it: it
runs the new binary when it is switched back on.

The file's order keeps arbitrating `metadata` priority even for a
plugin currently switched off: a plugin turned back on regains the
place its line occupies in the file, not the end of the queue.

`ritornello-install` treats `plugins.toml` as installed state, not user
data. On a device with no such file, it provisions
`deploy/plugins.example.toml` whole. On a device already in service, it
**completes** the file: the blocks of the reference list whose `name` is
not already declared are appended, comments included, and the script
prints the names it added.

Nothing already present is rewritten, because the merge only ever
appends: an `exec` edited by hand (the mce → generic-input migration
below), a metadata chain deliberately reordered, a plugin of your own
that the reference list knows nothing about — all survive a deployment
untouched. Matching is on `name` alone, never on the exec path, so an
entry whose binary you moved is still recognized as declared.

Two consequences worth knowing, both coming from the same place: the
script cannot tell a plugin you never had from one you removed on
purpose.

- A plugin **deleted** from `plugins.toml` comes back on the next
  deployment, and commenting its block out changes nothing — a commented
  `name` is not a declaration, so the block is simply appended again
  below. Keeping a plugin off a device is therefore decided in the
  repository, not on the device: remove it from
  `deploy/plugins.example.toml` — `deploy/deploy.sh` derives the list of
  binaries it ships from that file, so there is nothing else to keep in
  step. `enabled = false` (see [Turning a plugin
  off](#turning-a-plugin-off)) is a different, reversible thing — it
  stops a *declared* plugin from launching without touching the
  declaration itself, so the entry stays exactly where it is and a
  deployment leaves it alone, same as any other entry already present.
- An appended `metadata` entry lands **at the end** of the chain, hence
  last to break a tie should one ever arise (order matters for that kind
  only, and only between two plugins that both overwrite — see
  [Now-playing metadata](#now-playing-metadata-the-metadata-kind)). The
  bundled ones answer for disjoint stations, so the position is harmless
  today; move the block by hand if you ever add two that overlap.

Older versions of the script only ever provisioned the file, so every
plugin added after a device went into service — the `files` source,
`radiofrance-metas`, the `metadata` plugins split out of `cd` — needed an
entry written by hand on the device before it existed at all. That step
is gone.

### A source's icon

A source plugin may name the icon it shows under in the web UI, by
overriding `SourcePlugin::icon`, which returns an `Option<&'static str>`. The
names the UI draws are exactly these eight: `radio`, `disc`, `folder`,
`music`, `headphones`, `podcast`, `tv` and `usb`. Any other name, and `None`
(the default), shows the source's **initial** instead, so a plugin that
announces nothing, or something this version of the UI does not know, still
gets a key. All are strokes in the text colour. The bundled sources announce
`radio` (radio), `disc` (cd), `folder` (files) and `headphones`
(web-streaming).

The name travels in the plugin's bootstrap announcement, which carries no
version of its own, and the core reads it once, when the plugin registers.
From display contract 1.1 the core also carries it to displays, as the
`icon` of each entry of the sources catalog (`GET /api/presets`). It is a
**name, not a picture**: each display renders it in its own way (the web UI
draws a glyph; a character display is free to ignore it).

## `ritornello-plugin-radio` — internet radio

Its station management page is served by the core, under the single
origin, at `http://<host>:8080/plugins/radio/` (the plugin binds no
network port — its page is detected through the admin socket it binds).
It lets you enter a station by hand (name + stream URL) **and** add one
from the online community directory
[Radio Browser](https://api.radio-browser.info): type a name, pick a
country, "Search", then "Add" on a result. It is **the plugin** that
queries the directory — the page loads no external resource — and nothing
is written until "Save" has been clicked.

Presets are numbered **automatically by position** (1 to 99): adding
appends to the end of the list, deleting renumbers the following ones;
beyond 99, adding is refused. The highest preset number in use is declared
to the core as `preset_count` — through the admin page presets are
contiguous 1..N, so this doubles as a plain station count in the normal
case. A hand-edited, sparse `stations.toml` file breaks that
equivalence: stations at 1 and 40 declare `preset_count: 40`, and the
console display then reads "RADIO  1/40" — not a bug, the field's contract
is the highest number in use, not a count of how many exist (see
[interface.md](interface.md) for the general rule). It is what lets the web
grid show only the numbers that exist and reach past ten through its own
`<`/`>` page arrows — the remote's bare digits alone only reach 1-10. The
order is changed **by dragging a row by its ⠿ handle, with a finger (held
still on the handle for 0.4 s first) or a mouse** (or with the ▲▼ arrows,
which remain the keyboard path): moving a
station therefore changes its remote digit.

Saving a new station list from the admin page announces the fresh
`preset_count` to the core right away, as a spontaneous notification
(`SourcePlugin::poll_notification`) rather than waiting for a preset to be
played — otherwise the web grid kept showing the old set of numbers until
something was played on the radio. That notification carries only
`preset_count`: `identity`, `preset`, `preset_name` and `status_text` are
all left unset (the radio plugin never fills the last two on this
particular frame), so it disturbs neither the display nor whatever is
currently playing.

Playing a preset also declares its `preset_name`: the configured station
name, alongside the `preset` number, in the same frame. The field exists
because the name used to live only in a display line the core composed for
itself — one a `metadata` plugin was free to overwrite — and the SPA never
received it in structured form, so the web Player card had no stable name to
show. `preset_name` is absent (not cleared) on the "empty preset" branch:
nothing new is playing there, the previous station carries on, so its name —
if any — must stay exactly as it was.

It also declares its `location`: where what is playing comes from, as a string
the web UI shows as is. A source sets it through `plays_at`, which takes the
identity and the location together, so the two cannot drift apart. The radio
puts the stream URL there; `files` puts the `smb://host/share/path` address of
a file on a network share, or its path on the device. The cd declares none: a
track on a disc has no address worth showing. Like `identity`, it lives and
dies with what is playing — the core remembers it only for as long as that
identity plays, and forgets it the moment something else starts or playback
stops, so a stale address can never be shown against a new track. It is
absent, not empty, when a source declares none.

**A source that plays local files declares the file too** (`source` contract
1.4): `SourceMessage::media_path`, the absolute local path of the file the
declared identity plays, set through `plays_file_at(identity, location,
media_path)` on `SourceOutcome` and `Notification` — the playing counterpart
of `armed_file_at`, and the same lifecycle as `location`. The core reads that
file's tags, embedded lyrics and embedded cover itself, once per identity,
through a detached, bounded read whose result it keeps only while that
identity still declares that file. **Whoever knows declares**: mpv announces
the file it opened on another channel than the source's identity, and nothing
orders the two — a cover read keyed on mpv's announcement could find the
previous track's cover still held, skip, and leave the new track with none.
While a file is declared, mpv's own tags are held back for it; they describe
the track only if the declared read fails (the share did not answer, the file
could not be read), and a file armed then played is read again on Play when
its first read failed. A source that
declares no file (a stream, a disc, a source written before 1.4) keeps mpv's
tags as before, but gets **no embedded cover**: the core reads a local file
only when a source names it. A URL or a relative path is ignored.

**It is also the only source that enumerates its presets by name.** The
source protocol carries a request for it, `SourceReq::ListPresets`, served
by `SourcePlugin::list_presets`; the radio answers its station table sorted
by number, and that answer is what fills the catalogue frame the displays
receive. The default body of that method returns the **empty list**, which
does not mean "not implemented yet" but "I only have numbers" — the truth
for the cd, where a track has no name without a database, and for `files`,
whose list *is* the queue rather than a set of presets. The list may be
**sparse** (stations 1, 5 and 99): `Preset::index` is the index `Select`
expects, never a rank, so nothing may derive one from the other by
subtraction.

The list travels **outside the correlation**, exactly like `preset_count`,
and the reason is worth writing down because the shape looks like an
oversight. Nothing in the source pipe can carry a list: a `SourceReq`
resolves to exactly one `SourceAction`, and `SourceClient` requires
`(Some(id), Some(action))` to untie its `oneshot`. So the correlated answer
to `ListPresets` is a plain `Noop` — which satisfies the correlation and
teaches the core nothing — and the list rides beside it, in
`SourceMessage::presets`, through the "is this frame worth forwarding"
predicate that already relays `preset_count`. Nothing had to be widened:
neither `pending`, nor `Source::request`, nor the core's pending-request
bookkeeping. A source that does not enumerate stays inert on this path too,
since the SDK converts an empty list into an *absent* field (both forms
remain readable, so a hand-written plugin may send `[]`).

Because the answer teaches the core nothing, the core asks in a **detached
task** and joins none of them: once at startup, one per wired source, and
again on every hot-wiring of a source (a late announcement, a plugin
switched back on, a plugin restarted by hand). Waiting for those answers
would put the source protocol's 5 s timeout on the startup path, once per
unreachable source — precisely the class of delay the previous chantier
existed to remove. The same detachment covers a genuine defect: without a
fresh `ListPresets` on every wiring, a source announced late would have
entered the catalogue with a **permanently** empty list, nobody ever asking
again, and a plugin whose configuration changed while it was switched off
would have kept the core on the old list. Saving the station table also
republishes the list on the radio's own spontaneous notification, which is
what propagates a station **rename** without any client asking for it.

The search **country** is picked from a keyboard-filterable list,
populated by the directory itself (241 countries at the last count, with
each one's station count). Names are rendered by the browser from the ISO
code — no country table to translate in the language packs. The list is
only requested when the picker opens, never on page load, and the choice
is **remembered by the plugin** (in its own `state.json`, next to the
current preset): it follows the device, not the browser.

Directory unreachable ⇒ error message on the page, current playback and
already-configured stations are untouched, and manual entry remains the
fallback. The directory is queried across **several servers tried in
order** (`de1`, `de2`, `at1`, `nl1`, `fi1` of `api.radio-browser.info`)
until one answers: `all.api.radio-browser.info` is a rotating record, and
the mirror fleet drifts over time — a vanished host fails fast, the next
one is tried, and every failure is logged. The whole thing fits in a
**4 s budget** (at most 2 s per server): the admin page goes through the
core's admin protocol, which gives a `GetData` 5 s, so a search
that drags on is stopped on its own with an error message rather than
ending in a timeout.

Selecting an **empty** preset declares a **transient** `status_text` —
`Text::Keyed { key: "empty_preset", .. }`, resolved by the core into
"empty preset" or its translation — for a few seconds, then whatever was
already showing (the station's own status, or nothing at all) returns on
its own: nothing was started, so nothing stopped, and the message must not
durably describe a state that does not exist. `transient` only ever
qualifies `status_text`: it feeds a passing overlay message and leaves
whatever a source has permanently declared untouched underneath, ready to
reappear once the message's time is up.

Its data — `stations.toml` and `state.json` — lives in its own directory
(see [Where a plugin keeps its data](#where-a-plugin-keeps-its-data)).
Variable: `RITORNELLO_RADIO_DIRECTORY` (**pins** a directory server: it
becomes the only one tried, to impose your own mirror without recompiling;
when unset, the built-in list applies).

## `ritornello-plugin-cd` — the CD player

Disc detection by ioctl (`RITORNELLO_CD_DEV`, default `/dev/sr0`), TOC
read through `cd-discid`, next/previous tracks, ejection (`eject`
package). Album recognition does **not** live here: it is the business of
the MusicBrainz `metadata` plugin (see below) — a multi-second network
call has no place in the process that answers track commands.

It declares its track count as `preset_count` (`Some(0)` with no disc
loaded), the same field the radio plugin uses — this drives the same
preset grid described in [interface.md](interface.md), tracks standing
in for stations.

### What it does on arrival

The plugin serves an admin page carrying two settings. The first, described
here, says what happens when this source is arrived at; the second, what
happens when a disc is inserted (see
[What it does on insertion](#what-it-does-on-insertion)). Three values — play nothing (the default), start at
track 1, resume the track last played — stored in its own `state.json` (see
[Where a plugin keeps its data](#where-a-plugin-keeps-its-data)).

**One value governs both ways of arriving**, the source key (`Activate`) and a
boot or standby exit (`Wake`). That is the point of the setting, and it
replaces a disagreement nobody had decided: `wake` was overridden to play
nothing while `activate` started track 1, so whichever of the two the owner
had in mind, the other was going to surprise them. The default is the old
`wake` behaviour — starting a drive is a physical act, it spins up and it is
audible, and it should not happen unasked.

**The Play key is not an arrival**, and giving the cd a setting is what forced
that distinction into the open. The core used to send `Activate` for both —
"this source is now the active one" and "the user pressed Play while nothing
was loaded" — which was invisible as long as every source answered by playing.
With an arrival that may legitimately play nothing, the Play key went inert
with it: only a track number could start the disc. So `SourceReq::Play` now
exists alongside `Activate` and `Wake`, the core being the only party that can
tell the two situations apart. The SDK's `play()` defaults to `activate()`, so
radio, files, generic-input and mpd behave exactly as before; the cd is the
only source that overrides it, and it starts — obeying the setting on *where*
to start (a resume stays a resume) while ignoring its "play nothing", which
answers a question the key did not ask.

Resuming is tied to the **disc**, not to a track number floating free: the
remembered entry carries the TOC the plugin already reads to tell a disc swap
from a flicker of the tray. Insert another disc and playback starts at track 1
instead, which is also what happens when nothing has been remembered yet, when
the remembered number falls outside the disc (the file is editable by hand),
and when the TOC has not been read yet. That last case is a real limitation
worth stating: the read is asynchronous, and the answer to an activation is
due before it lands and cannot wait for it, so a boot that outruns the TOC
read resumes at the first track. Pressing the source key on a disc that has
been sitting in the drive, the everyday case, has had its TOC read long since.
(A disc *inserted* has a later recourse, the play request described under
[What it does on insertion](#what-it-does-on-insertion); a boot has none.)

**Ejecting forgets the track.** When the tray is seen open, or Ritornello's own
Eject is used, the remembered resume point is dropped, in memory and on disk,
and so is the shuffle order, which only ever lived in memory: a disc put back afterwards, even the same one, starts at
track 1 rather than resuming. A momentary loss of presence with the tray closed
is only a flicker and forgets nothing.

### What it does on insertion

A second setting on the same admin page says what happens when a disc is
**inserted** — a disc whose TOC is read after a confirmed removal (tray seen
open, or Eject), or one whose TOC differs from the last one. A read that fails
is not an insertion, and does not use up the removal either: the first
successful read after it is. A disc already in the
drive when the device boots is not being inserted, and a presence flicker
with the tray closed is not an insertion either. Four values:

- **Do nothing** (the default, for the reason arrival also defaults to
  nothing: a drive spinning up is audible and must not happen unasked).
- **Play, if the CD is already the current source.**
- **Switch to the CD and play.**
- **Leave standby if needed, switch to the CD and play.**

The plugin never starts anything by itself here: it *asks*. The notification
that announces the inserted disc — the one that also carries its identity and
track count — carries a play request (`play_request`, see [Now-playing
metadata](#now-playing-metadata-the-metadata-kind)), and the **core decides** whether to honour
it: switching the source, leaving standby, or playing only when the CD is
already the active one and idle. The setting therefore acts through the core,
and a disc already playing is never restarted.

**A newly inserted disc starts from the beginning**, whatever the arrival
setting says: a disc just put in has no listening history to resume, and the
resume point was forgotten when it was ejected. Under shuffle, the beginning
is the first entry of the pass drawn for that disc. The next `Play` the core
sends answers the request and consumes it. A request the core ignored does not
linger: arriving on the source, navigating (a track number, next, previous),
stopping, ejecting or leaving the source drops it, so a later Play obeys the
arrival setting again. And a disc the user already started before its TOC was
read carries a request the core ignores (it already plays) without the plugin
waiting for it at all.

Only one disc is remembered, the last one: swapping discs and coming back
loses the position, which is the honest reading of "the last track played".
The resume point is written on every track change — including the disc
advancing on its own, otherwise listening straight through an album would
only ever remember a track picked by hand. The two halves of the plugin write
into that same file, the page for the setting and the source for the resume
point, each through a read-modify-write that preserves the other's field.

It never fills `preset_name`: a track number is not a name, and what is
interesting about a disc (album, title, artist) already arrives through the
`metadata` path (see below), not through the preset name. For the same reason
it keeps `SourcePlugin::list_presets`' default empty answer: a track has no
name without a database, so "no named presets" is the truth about a disc, not
a gap left to fill. What a consumer wanting to list a disc's tracks falls
back on is `preset_count` — see the MPD server's section for the one place
that difference is visible.

It is also the only source that overrides `SourcePlugin::can_eject` to return
true — the capability that greys the web remote's Eject key everywhere else.
It answers true **with or without a disc**: the capability describes the tray,
not what sits in it, and an empty tray is exactly what one opens. Deriving it
from "is a disc present" would grey the key precisely when it is wanted.

That method is how a source declares an eject capability at all: the SDK
stamps its result on every frame the plugin sends (`can_eject` in
`SourceMessage`), so a plugin author overrides one method instead of
remembering a builder call on each of the ten declaration paths — a capability
forgotten on one path would give a key flickering between live and greyed. The
default is **false**: not knowing means offering nothing, which is what leaves
radio, files and generic-input compiling unchanged with a correctly greyed key.
The field deliberately does **not** make a frame "interesting" enough to be
forwarded to the core (see `SourceClient`): a frame carrying only a capability
must stay inert, because a permanent frame without `status_text` *erases* the
remembered status, so waking up frames that are dropped today would wipe "no
disc" off the display. The capability rides the frames the core already
listens to instead.

What it declares instead is a `status_text`: `Text::Keyed { key: "cd_audio",
.. }` whenever a disc sits in the tray, `Text::Keyed { key: "no_disc", .. }`
otherwise — resolved by the core into "audio CD" / "no disc" in English, and
their translations elsewhere, never sent as those literal words on the wire.
Unlike `preset` and `preset_count`, whose absence means "this frame says
nothing, keep the previous value", an absent `status_text` means **no status
at all** — and the cd plugin restates one on every frame it produces through
its own status-issuing path (`activate`, `wake`, `select`, `next`/`prev`
while playing, `player_track`, `eject`, and `stop`) precisely because of
that convention: it is the only one that lets a status be cleared. Had
absence meant "keep the previous one" instead,
"no disc" would stay on screen forever after a disc was inserted, with no
later frame able to cancel it. A display picks between this sentence and
the album once a `metadata` plugin resolves one — see the plugin console's
own choice below.

**A known limitation.** `preset` only travels while playback is under way:
a disc sitting in the tray, stopped, declares no preset at all, even though
its track index is perfectly known. This is not an oversight — `preset`
means "the key matching what is playing", the one the web remote
highlights, and a stopped disc has nothing playing to highlight. Loosening
that meaning to cover a merely-selected-but-stopped track would break the
very property the field exists for. The practical consequence: where the
console display used to show "CD 1/3" for a disc sitting idle in the tray,
it now shows "CD" alone in that state — the "audio CD" status stays visible
throughout, only the track number disappears until playback resumes.

### Tracks are chapters of one disc, not entries of a list

A disc's tracks are now treated as the **chapters of a single item mpv
loads**, `cdda://` alone, which mpv is left to chain from one chapter to
the next by itself — not as separate entries the plugin queues and
reorders the way `files` does. This replaces a form believed broken since
the plugin's first version: `cdda://n`, read on trust as naming track `n`,
but which mpv's own documentation reads instead as naming a **device**
(see the caveat below — this reading itself is not measured against real
hardware). Every path that built that URI — selecting a track by number,
resuming past the first track — was therefore inert on real hardware if
that reading holds. `next`/`prev` were separately suspect: they went
through mpv's own `playlist-next`/`playlist-prev`, which mpv's
documentation describes as doing nothing once the single entry playing is
also the last one — which a one-entry list always is.

Reaching a given track now goes through `SourceAction::PlayerChapter(n)`,
which sets mpv's `chapter` property directly instead of reloading
anything — expected to be a seek within what is already open, so that a
continuously-mixed disc keeps its own crossfade rather than the disc
reopening on every track change (also unmeasured, below). Because the
whole disc must already be open before a chapter can be set, a chapter
reached before mpv has confirmed the disc is open — an arrival resuming
the last track played, or a digit typed before anything is loaded — cannot
be applied directly: it is held in `pending_chapter` and applied the
moment `player_track` confirms mpv really has the disc open. This is meant
to be what makes selecting a track by number, "next track", and resuming
at the last track played actually work, where the old `cdda://n` form did
not — the whole point of this section's closing caveat is that "meant to"
has not yet been confirmed against a real drive.

The two play modes apply to a disc exactly as to a file list — see
[the two play modes](#the-two-play-modes-random-and-repeat), in the
`files` section below, for what `random` and `repeat` mean and how
`has_finite_list` greys the keys that drive them. `has_finite_list` answers
**true unconditionally**, the same reasoning as `can_eject` above: an empty
tray still "has" a finite list in the sense that matters, since the modes
apply to it the moment a disc is loaded — which is also why the order is
drawn not only on the mode's own transition (as `files` does) but also
wherever the disc's track count is actually established: the mode is
persisted, so the core can push it before any disc has ever been in the
tray, and only the table of contents arriving later fixes how many tracks
there really are to draw. `random` draws a permutation of track **numbers**
rather than list positions — a disc has no separate list of entries behind
its tracks, hence its own injectable-draw type distinct from the files
plugin's, even though the underlying idea is the same: walk the drawn pass
by `next`/`prev` and by the player's own automatic advance (corrected
toward the pass's real next entry, since mpv chains chapters on its own
with no notion of a drawn order), stopping the disc outright once every
entry has played once — under repeat-all, opening a fresh pass instead,
drawn again rather than replayed. Reopening a pass — whether at its own
natural end or because mpv's physical end of disc arrived before the pass
itself was actually finished — always goes through a full reload
(`cdda://`, with the wanted chapter armed in `pending_chapter`, exactly
like an arrival) rather than a bare chapter seek: that idle notification
only ever arrives once mpv has nothing loaded any more, and a seek sent to
an empty player fails silently. A mode engaged **during** playback moves
the entry already sounding to the head of the freshly drawn order, so that
neither entry is lost: not skipped (an already-playing track dropped
straight to a discarded position) nor replayed (the pass looping back over
it later). The disc does the same at the other moment a fresh order gets
drawn while something plays — a table of contents landing after Play was
already pressed on a disc just inserted. And since `chapter` is an observed
property, mpv reports the seeks the plugin itself requested exactly like
its own natural advances; the plugin tells the two apart by the track it
already stands on (a requested seek is written down as the current track
before it is sent, so its echo names that track, while a natural advance
by definition lands on another one) and ignores its own echoes — without
that, under shuffle each correction's
echo was read as another advance and corrected again, walking the whole
pass in a few round trips and, under repeat-all, drawing the next one
without end.

**Repeat-one** does not use mpv's `loop-file` on a disc, and that is why
the cd plugin does not declare its `Play` `loopable` (see
[the two play modes](#the-two-play-modes-random-and-repeat)): the disc is a
single entry whose tracks are chapters, so `loop-file` would loop the
whole disc. Instead, when mpv reports a chapter other than the one the
plugin stands on — the playing track ended and the next one began — the
plugin seeks back to the start of the track that was playing, once the
disc's track count is known (after a presence flicker the track is zeroed
until the table of contents lands, and any notification would look like an
advance from track 0; until then mpv's report is trusted). That seek wins
over the shuffle correction, so with shuffle on "one" still wins at a
natural end and shuffle only steers manual skips. If mpv goes idle at the
disc's physical end instead, `end_of_content` reloads the disc on the track
that was playing, as an arrival does. The cost of the seek is an instant of
the next track let through before it lands; its length has **not been
measured**, since no drive was available (see "What has not been verified"
in [installation.md](installation.md#what-has-not-been-verified)).

**None of this has been measured on real hardware.** No CD drive and no
reachable Raspberry Pi were available during this chantier, so the
following are working assumptions, not measurements, and are worth
checking before this section is trusted as fact:

- that a `cdda://` URI followed by a number really is read by mpv as
  naming a device and not a track, as its documentation says;
- that "next track" truly did nothing at all on a disc loaded as a single
  entry, rather than failing some other, silent way;
- how long a chapter move actually takes in practice, and whether — under
  shuffle, where mpv's own natural next chapter is corrected toward the
  drawn pass's real next entry — the listener hears an instant of the
  physically-next track before that correction lands;
- that a disc played straight through, sequentially, crosses from one
  chapter to the next with no audible cut, the way a single continuously
  mixed recording should;
- that switching away from the cd player while a disc is still physically
  spinning does not have the drive's later idleness read as the *new*
  source's own end of content — a disc, unlike a stream, keeps playing
  underneath for a moment after the switch is decided, and this is not
  something the test suite can reproduce without the drive itself.

## `ritornello-plugin-files` — audio files, local or on a share

It plays audio files sitting in a **root**: a folder of the device (a USB
stick, an internal disk) or an authenticated SMB share. A local folder and
a share are the same thing to the whole plugin — the mount is only a
detail of `kind = "smb"` — which is what makes local playback come almost
for free.

Its page, `http://<host>:8080/plugins/files/`, is where roots are
declared (host, share, subfolder, user, password, domain, whether writing
is allowed), where a folder is browsed and added recursively to the
current playlist, and where a playlist is saved and loaded again. The
playlist is reordered by dragging a row's ⠿ handle, with a finger (after a
0.4 s press) or a mouse (or with the ▲▼ arrows, which remain the keyboard path); only the visible
page of the playlist can be dragged, the ranks it sends are absolute, and
the handles are locked while the playlist is frozen.
Declaring a share writes two things: the root into the plugin's own
`media-roots.toml` (see `deploy/media-roots.example.toml`) and its password
into its own `credentials/<name>.cred` (mode `0600`) — the password is
deliberately kept out of the roots file.

**mpv holds the playlist**, the plugin only drives the index: it hands
over a generated `.m3u` (the plugin's own `playlist.m3u`, never shown to
anyone) and a starting index. Automatic advance therefore comes
back through `SourceReq::PlayerTrack`, exactly as for a disc, and the
plugin has nothing to pace itself. The `Play` it issues is marked
`finite`: a list of files ends normally, and without that word mpv going
idle at the end would look like a dropped stream and the core would
restart the list in a loop.

That starting index reaches mpv **as part of the load**, and the reason is
worth keeping. The core used to load the list and then correct the position,
in two commands. Measured on mpv 0.37, with a three-entry list and entry 2
wanted: the first form publishes the `path` of entry 0 **and then** of entry 2
— mpv really did open the first entry — while declaring `playlist-start`
beforehand only ever publishes entry 2. Everything the core hangs off `path`
therefore fired once on a track nobody had asked for: it read a cover off it,
over the network share, and relayed it to the `metadata` plugins as the
playing track, so the display flipped through it. Visible in the log as a
cover lookup for the first track of the list moments after a resume settled on
another one. That index is also **always** declared, "from the beginning"
included: `playlist-start` is a persistent option — measured, a second
`loadlist` sent without touching it starts again where the previous one was
told to — so leaving it out would make a list loaded after a resume silently
start on the resumed track. `Player::load_list` takes it as a parameter and
the player exposes no way to reposition separately, which is what keeps the
old sequence from coming back.

### The two play modes: random and repeat

A list of files is exactly the kind of finite thing the two play modes make
sense of: **random** (draw the whole list once, without a repeat, then
stop) and **repeat**, which has three values, `Repeat::Off`, `Repeat::All`
(start the same list over once it ends) and `Repeat::One` (the playing
track starts over at its natural end; a manual next or previous still
changes track, and the new one repeats in turn). It is one value rather
than two booleans because "all" and "one" exclude each other. Both modes
are settings the **core** holds and persists, not commands acting on the
current track — a source only ever learns their current value, through
`SourceReq::SetPlayMode { random, repeat }`, sent as one request rather
than two so that a delivery race can never set one half without the other.
The commands that move them are `SetRandom`/`SetRepeat` (absolute, from the
web page and MPD) and `ToggleRandom`/`CycleRepeat` (relative, from a
physical key; the cycle is off, all, one, off). With shuffle on, "one"
wins at a track's natural end, and shuffle only steers manual skips.

What each source does under `Repeat::One`:

- **`files`** declares every `Play` of its list `loopable`
  (`SourceAction::Play::loopable`): each entry is a whole track the player
  may loop on its own. The core then sets mpv's `loop-file` exactly when
  the repeat setting is `one` and the last load was declared loopable
  (`sync_loop_track`, called when a `Play` is applied and when a repeat
  command arrives, and sending to mpv on a change, and again
  unconditionally after a send that got no answer, since the state is then
  unknown), so the track
  restarts at its natural end with no gap and no round trip through the
  source. `end_of_content` is only a safety net: if an end arrives anyway
  under `one`, the entry that was playing starts over.
- **The cd player** does **not** declare `loopable`: a disc is one entry
  whose tracks are chapters, and `loop-file` would loop the whole disc. It
  seeks back to the start of the playing track instead — see its own
  section above.
- **The radio** has no finite list and never applies either mode.

`loopable` is absent (false) for a live stream, which must never loop.
`loop-file` was measured on the development bench (mpv 0.37.0 under WSL),
**not on the device**: a file in a playlist loops without being reloaded,
and an unreadable entry is tried once, after which mpv moves on to the
next entry.

Whether either mode has anything to apply to is a capability of its own,
`SourcePlugin::has_finite_list` — same shape and same default as
`can_eject` (see the cd section, above): **false** unless overridden, which
is what leaves the radio — the one other `SourcePlugin` implementor —
compiling unchanged, correctly declaring it has nothing for either mode to
apply to. The web remote reads it to grey its two mode buttons (see
[interface.md](interface.md)), and the **core** reads it twice over: it
refuses a mode command outright while the active source declares no finite
list, and it publishes both modes masked by the capability (`random`
false, `repeat` off), so no client — web remote, MPD client or display —
is ever shown a mode as on where nothing can apply it. Note where the mask
is *not*: a source is still handed the raw setting through `SetPlayMode`,
whether or not it can act on it, which is what lets the value be waiting,
untouched, on the source that can. `files` and the cd player (above) are
the two sources that override `has_finite_list` to true.

`random` here is **not a dice roll at every track**: `set_play_mode` draws
a permutation of the list's entries only on the actual transition that
turns shuffle **on**, and `next`/`prev`/the player's own automatic advance
then step through that permutation instead of the list's natural order,
stopping once every entry has played once rather than looping back to
redraw on their own. Changing `repeat` alone, or any redelivery of
values that have not actually changed (a hot-plug, `push_play_mode`'s own
broadcast), leaves an already-drawn order and the position within it
untouched — redrawing on every call, an earlier version caught in review,
silently overwrote that order and moved the index without ever telling
mpv: mpv kept playing at its own position in its own file while the
plugin's bookkeeping came to describe a different track, so every later
translation through it (`player_track`, `next`, `prev`) reasoned about a
list mpv did not actually have.

Because `set_play_mode` has no action of its own to hand back to the core
(see the trait's own doc), reaching mpv when shuffle actually engages or
disengages needs its own signal: a flag distinct from the one a page edit
raises (reusing it would draw the order a second time), read the next time
`next`/`prev`/the player's automatic advance runs, and cleared as soon as
that reload happens. Two things follow from doing this **while a file may
already be playing** the old, un-shuffled m3u: first, the entry already
sounding is moved to the *head* of the freshly drawn order rather than the
index jumping to the draw's own first entry — reaching that same entry
through the ordinary "move on from the current position" arithmetic a
page edit's reload already uses would otherwise skip it outright, since it
would move past whatever the index already pointed to; second, until that
reload actually happens, the display and the drawn order describe a track
mpv has not been told to play yet — closed by the very next natural
advance, which is exactly the moment the reload is armed for.

The end of a pass is decided in `SourcePlugin::end_of_content`, called when
mpv goes idle at the end of a **finite** `Play` (see the `finite` flag
above) — and this request is the reason this whole mechanism could not
exist before this chantier. The core used to notify a source of a
user-requested stop and of mpv reaching the natural end of its list
through the very same signal; a source had no way to tell "the list ran
out, open the next pass" from "the user asked for silence", so
repeat-all had nothing to be built on. `SourceReq::EndOfContent` is the
missing half: the core sends it only when it still believed playback was
under way at the instant mpv went idle — every commanded stop it issues
itself (the Stop key, entering standby) already finishes setting its own
"not playing" bookkeeping before that idle notification is even processed,
so an idle that still finds playback under way, in *those* two cases, can
only mean the content itself ran out. This does not generalize to a source
switch, though: `playback` and its `played_since_play` companion are a
single, source-agnostic pair, not one per source, and the *new* source's
own arrival can set `playback` back to `true` — starting to play something
of its own — before mpv's late idle from the *old* source's own content
(a disc, unlike a stream, keeps sounding for a moment after the switch is
already decided) is even processed; that idle would then be misread as the
new source's own ending. Not something the test suite can reproduce
without hardware that keeps playing after being told to stop, so this
remains a documented, unverified risk rather than a fixed case. `files`
overrides `end_of_content` to open a new pass — a fresh draw under
`random`, the identity order otherwise — under repeat-all, to start the
playing entry over under repeat-one (the safety net above), and to behave
like the ordinary `stop()` every other source already had otherwise.

The cd player answers the same two requests over its own tracks, by
chapter rather than by list entry — see its own section above.

### Package prerequisites

Two system packages, only one of which is indispensable.

| Package | Role | Without it |
|---|---|---|
| `cifs-utils` | mounting an SMB share | A share that fails to mount is refused, not declared: see below. Folders of the device are unaffected. |
| `smbclient` | browsing a share **before** mounting it | The wizard opens straight into manual entry, no toggle or connect button. A share is still declared by entering host, share and subfolder by hand. Nothing else is affected. |

```sh
sudo apt install cifs-utils smbclient
```

The plugin **probes** for `smbclient` at startup and re-exposes the answer
as `can_browse_smb`. Unlike the System tab greying out rebooting when logind
refuses it, the wizard here offers no toggle to grey out: without the
package it is manual entry from the start. The probe is redone on every
connection attempt: installing the package without restarting the service
gives a correct answer, not a stale refusal.

### When a share stops answering

A mounted share that goes quiet is not the same failure as a mount that
failed, and the page says so separately. It is also the failure that once took
the whole plugin down, so the reasoning is worth keeping.

The kernel's cifs client does not notice a dead session until `echo_interval`
elapses — 60 s by default — and only then does `soft` start counting its
retries. A NAS that drops idle connections, or spins its disks down, therefore
produces accesses that block for tens of seconds while answering a Windows
machine instantly: Windows re-establishes the session itself, and has a user to
show a dialog to. `mount.cifs` is given `echo_interval=10`, `retrans=1` and
`actimeo=30` to shorten that window, but none of them bring the worst case
under a second.

That matters because the admin protocol bounds the *wait*, not the syscall:
`set_data` is exclusive, and a blocking `stat` inside it runs to completion
whatever the budget says. One is enough to hold the plugin's data for as long
as the kernel takes, even if `ui.js` and the catalog now answer on their own.
When it happens, the core's `504` names the cause and distinguishes a
request that ran past its budget from a plugin that is not answering at
all (`502`) — the two used to look identical on the page. So every filesystem access
a request triggers goes through a circuit
breaker (`health.rs`): it runs off the async thread under a 1.5 s deadline, and a
mount point whose probe never returned is remembered, so later requests are
refused instantly instead of losing another thread — a syscall in
uninterruptible sleep cannot be killed, not even with `SIGKILL`. The abandoned
thread is also the only recovery detector: when the kernel finally releases it,
the mount point is cleared.

What you see while a share is quiet: the mount points are listed in a banner,
affected tracks are badged *unknown* rather than *missing* — they are not gone,
nobody could look. Local sources and
playback are unaffected.

### Declaring a source

No address is typed blind any more: you browse first, you declare after.

- **A folder of the device** — the dialog opens on the mounted volumes,
  read from `/proc/mounts`. Pseudo-filesystems (`/proc`, `/sys`, `/run`,
  `/dev`) are neither offered nor browsable: without that bound, an "add to
  playlist" launched on `/` would wander off into `/proc/self`'s recursive
  links. The filter is a **blacklist of those pseudo types**, not a whitelist
  of accepted ones — a whitelist was tried first and made real disks
  unreachable with no workaround (`/mnt/c` under WSL is `9p`, an NTFS stick
  mounted by ntfs-3g shows up as `fuseblk`). An incomplete blacklist merely
  lets a stray entry into a list of choices.
- **A network share** — you enter an address, connect, `smbclient`
  enumerates the shares, and you walk down the folders from there. Nothing
  is mounted until you have confirmed.

The root's technical name is **derived** from the share name or from the
last segment of the chosen path, and deduplicated. It is no longer typed:
it becomes a component of `/mnt/ritornello/<name>` *and* a credentials file
name, so the derivation produces a valid name by construction rather than
by luck.

The mount **follows the declaration**: the plugin asks for reconciliation
itself. A failure **undoes** the declaration — the table entry and the
credentials file both, and the refusal goes back to the wizard, which stays
open with what was just typed still in it. It is precisely to avoid losing
that entry to a sleeping NAS that the popin is kept open on refusal, rather
than closing on a declaration that would then need to be found again and
removed by hand. The rollback is scoped to `add_source` only: a source
already accepted stays declared until removed by hand, so one sick share
does not take an unrelated, healthy one down with it.

### `lofty` in the log

**`lofty` is kept out of the log below `error`**, and that is not tidiness. The
cover-archive homogeneity check reads album tags with it (`archive.rs`, up to
`HOMOGENEITY_SAMPLE` neighbouring files per folder), and it emits a `WARN` per
MP3 without a Xing header — "MPEG: Using bitrate to estimate duration" — which
is not an incident but the normal estimation method for that format, calls for
no action, and repeats once per file read. The owner reported it as flooding the
log, and the cost is real: the core keeps only `warn` and above for its "recent
errors" card, so that noise pushes actual errors out of the buffer. Its `error`
lines still go through — a frame the library judges broken is information. A
`filter_fn` and not an `EnvFilter`: the latter sits behind `tracing-subscriber`'s
optional `env-filter` feature, which pulls in `regex` — one more dependency to
compile and ship on a Pi, for a single rule known in advance.

### The privilege boundary

The service is unprivileged and runs with `NoNewPrivileges=true`, so it
cannot mount anything itself. It writes a configuration that a **root**
binary consumes: `/usr/local/lib/ritornello/ritornello-media-mount`, run
by `ritornello-media-mount.service`, which the plugin asks systemd to
start (`systemctl start`, the same way the System tab talks to logind —
no D-Bus dependency in Rust). A polkit rule,
`deploy/51-ritornello-media.rules`, grants the `ritornello` user
`manage-units` **on that one unit**.

The helper is not part of the plugin's crate. It is the binary of
`crates/ritornello-files-mount`, a crate with a version of its own (a
*companion*: it ships beside the plugin and is not a plugin — its name carries
no `ritornello-plugin-` prefix, and `plugins.example.toml` does not list it).
That crate also holds what the two sides must read identically: the declared
roots (`roots`), the mount options (`mount_options`) and the `/proc/mounts`
table (`mounts`). The plugin depends on it as a library.

**A preference of the plugin does not go into that library.** Its `Root`
holds only what describes a share — `name`, `kind`, `path`, `host`, `share`,
`subpath`, `user`, `domain`, `writable` — because every field of it is
compiled into the root helper: a field added there changes that binary,
hence moves `files-mount`, hence sends every device to `ritornello-install`.
The plugin's own row (`crates/ritornello-plugin-files/src/roots.rs`) embeds
that `Root` (`#[serde(flatten)]`) beside the plugin's preferences
(`archive_covers`, `archive_lyrics`, and any later one), in the **same
`[[root]]` table of the same `media-roots.toml`**: the keys on disk are the
ones every version wrote, so no migration exists and old and new versions
read each other's tables. The plugin reads, validates (the library's
validation, on the share part) and rewrites the whole file; the helper reads
it through the library and ignores the keys it does not know, which is why
the library's `Root` must never carry `deny_unknown_fields`. Two tests pin
this: `a_root_row_carries_only_the_share_fields` in the library, and the
helper's `the_plugin_preferences_and_unknown_keys_are_ignored_and_change_no_verdict`.

Said plainly: whoever reaches the web UI decides what root mounts. So the
validation that counts lives on the **privileged side** — the plugin
validates too, but only as a courtesy to whoever is typing. The mount
binary re-reads and re-validates the whole file, and accepts only:

- a `name` matching `^[a-z0-9][a-z0-9-]{0,31}$`: it becomes a path
  component *and* a file name;
- `kind = "smb"` (local roots are not mounted, they are read where they
  are);
- a `host` and a `share` with **no comma**, no space and no `..`. The
  comma is the one to watch: `mount.cifs` separates its options with
  commas, so a host `nas,uid=0` would add an option to the line root
  executes;
- a mount point that is **never read from the configuration** — it is
  always `/mnt/ritornello/<name>`, built from a constant and the
  validated name. A free-form path would be one more path to validate,
  and root would be the one using it;
- a **closed list** of mount options (`ro` unless the root is declared
  writable, `soft`, `iocharset=utf8`, the service's `uid`/`gid`,
  `credentials=<path>`). There is no pass-through to `mount -o`.

The binary **reconciles**: it mounts what is declared and absent,
unmounts what is no longer declared, remounts a declared share whose
mount is not in the mode the table asks for (`ro` while declared
writable, or the reverse), and is idempotent — hence rerunnable without
precaution, including at boot (the unit is enabled by `deploy.sh`). A
single share failing to mount does not fail the service: the others
still go up.

The remount is what makes the "writable" toggle take effect. Up to
`files-mount` 1.0.0 a share already mounted was skipped whatever its
options, so ticking the box changed the table and nothing else until the
next reboot — and the cover archive, which trusts the table, kept trying
writes the kernel refused. The share is detached **lazily**
(`umount --lazy`), unlike a removed one: the toggle is typically flipped
while a track of that very share is playing, a plain `umount` then fails
with "target is busy", and the old mount lives on only for the file mpv
holds open.

systemd offers no equivalent of logind's `CanPowerOff` for `manage-units`
— there is no "CanStartUnit" — so the plugin cannot grey a button out
ahead of time. It tries, and **reports `systemctl`'s error output
verbatim** on the page: a polkit refusal is explicit and actionable there
("install `51-ritornello-media.rules`"), where a message of our own would
have made it opaque.

The NAS password sits in clear text in a file the service can read. Same
level of trust as the rest of the appliance — whoever reaches the UI can
already do everything — but it is worth writing down.

### Two ceilings

**99 presets.** `preset` is a `u8` in the 1–99 range, so a list longer
than that declares `preset_count: 99` and numbers only its first 99
tracks. The rest still plays: mpv walks the whole list, so next/previous
reach every track, and the page lists them all — no digit designates
them, that is all. (Same field as the radio's presets and the CD's
tracks, driving the same web grid, see [interface.md](interface.md).)

**And they are named.** `list_presets` returns those 99 entries with each
track's title — the same name `preset_name` already published for the current
track, and the same one the m3u writes as `#EXTINF`. Without that override the
trait's default returned an empty list, so the home page's tiles carried a bare
number where the radio shows "1 · FIP". The names travel again with the count,
on the same channel: the watch fires on **every** list change (`watch::send`
signals even on an equal value), so a mere reordering — which does not change
the count — renames the tiles too. Keeping the old titles under the new numbers
would be worse than no title at all. Dense and capped at 99, exactly like
`preset_count`, because the two describe the same thing and must agree: a file
list has no holes, so the index really is "position plus one" — which is *not*
true of a sparse station table (see the MPD server's section, § Dense
positions, sparse indices).

**2000 tracks per list.** A recursive add that would go past it is
**refused with a message** naming the ceiling, rather than silently
truncated: a playlist that quietly shrinks is a defect that takes months
to attribute. Narrow the folder down, or add its subfolders one by one.
The recursive walk filters by extension, case insensitively, and guards
against symlink loops. The list is what the Pi's mpv was seen to play:
`mp3`, `flac`, `ogg`, `oga`, `opus`, `spx`, `m4a`, `m4b`, `aac`, `wav`,
`wave`, `w64`, `wma`, `aiff`, `aif`, `aifc`, `ape`, `wv`, `mpc`, `tta`,
`mp2`, `ac3`, `eac3`, `dts`, `caf`, `au`, and the Matroska audio files
`webm` (what yt-dlp writes for YouTube) and `mka`. Video containers
(`mp4`, `mkv`, …) are left out on purpose, so that a recursive add does
not sweep music videos into a playlist. The constant in
`crates/ritornello-plugin-files/src/scan.rs` says why each entry is there.

Track titles need no plugin here: the core reads the file's own tags,
lyrics and embedded cover itself, from the path the source declares with
the identity (`media_path`, see the `radio` section above), and the
`preset_name` the source declares — the `#EXTINF` title, else the file
name without its extension — makes sure the screen is never mute even
with no tags at all.

Its data lives in its own directory (see [Where a plugin keeps its
data](#where-a-plugin-keeps-its-data)): `media-roots.toml`, `credentials/`
(consumed by `mount.cifs` itself, given as a `credentials=<path>` mount
option by the **mount binary**, which runs on its own, outside the
service's environment — see `RITORNELLO_USER` below), `state.json`,
`playlist.m3u`, and `playlists/` (where playlists saved "internally" live,
as opposed to those written onto a root). `RITORNELLO_USER` names the
account whose `uid`/`gid` (looked up in `/etc/passwd`) the mount binary
passes as the mount's own `uid=`/`gid=` options — not an ownership check,
but what makes the mounted files show up as owned by the service account
rather than by whatever the share reports.
`RITORNELLO_LANGUAGE_PACKS` is read by the **core**, not this plugin — the
core sweeps that root itself and layers what it finds over the plugin's
confided English (see "A plugin's UI", below, and
[development.md](development.md)).

**Saving onto a share needs one extra word.** Shares are mounted `ro`, so
saving a playlist onto one is refused with a message rather than a kernel
I/O error nobody could attribute; a root has to be declared writable for
that. Playlists are written as m3u with paths **relative** to the root
they sit on, which is what makes them readable by any other player and
survivable across a change of mount point. Reading back a playlist a NAS
wrote is deliberately forgiving — a `Z:\Musique\…` or `/volume1/music/…`
entry is retried under the root — and whatever stays unresolved is
**reported on the page rather than dropped**: a playlist that silently
shrinks is a defect that takes months to attribute.

**Archiving a cover onto a root is its own permission, separate from
`writable`.** A per-root flag, `archive_covers`, false by default and
toggled by its own admin op, `set_archive_covers`. It is deliberately not
folded into `writable`: that flag drives the cifs mount options, so
flipping it calls `reconcile_roots` and remounts the share, possibly
restarting the unit and raising a polkit prompt — an owner who only wants
to let the appliance write a `cover.jpg` next to the tracks is not asking
for any of that. `archive_covers` remounts nothing at all: it is read at
every write, and the toggle takes effect on the very next track, not on the
next mount. That absence of a mount is exactly why the control is offered
on a local root too, with no writability question attached — a device
folder has no read-only mount to speak of, so a switch gated on `writable`
would sit grey there for ever, on a kind of root where writing is never in
question. Only an SMB share that is mounted read-only greys it. The plugin
still refuses to write far more often than an owner might expect, and every
one of these is a **decision**, not an accident: nothing to retry, and the
journal says so in a sentence of its own rather than a bare errno. In order —
the echo the core handed over is not this source's own file shape, or names a
path with no parent directory to write into; no declared root owns the
folder; the root was never armed to archive covers, or — for a share — is
not mounted writable; the folder already holds an image under **any** of the
names the plugin reads as a cover, in any case — not only the one about to be
written, or choosing `folder` would drop a second front face beside the
owner's own `Cover.JPG`;
the file being played names no album to compare against, or the folder's
audio files disagree about which one they belong to; or the staged original
the core handed over is not bytes this module recognises as an image.
Separately, an **accident** can still end the attempt without writing
anything — the folder cannot be listed, the staged file cannot be read back,
or the write onto the share itself fails — and that is reported the same way
a refusal is, but it is not one: the share coming back turns a failure into a
success next time, where none of the refusals above ever will. A cover
written into the wrong folder would win over the network for good, so the
module would rather say nothing at all than guess. The attempt runs under a
bound of its own, twenty seconds (`archive::BOUND`), and not the circuit
breaker's 1.5 s: it answers to no request, and reading two dozen neighbours'
tags then copying megabytes onto a NAS is long by nature — held to 1.5 s, a
2.3 MB cover marked a healthy share unresponsive on the device. And whatever
its outcome, the attempt forgets that its folder was remembered as imageless,
so the next track finds the new `cover.jpg` instead of announcing no cover for
the rest of the album.

**What the archived file is called is one setting for every root**, not a
per-root flag: where a cover may be written is a question about each library,
what it is called is a question about the players that read them all. The
admin op `set_cover_name` takes one of the names the plugin itself looks for
when it reads a folder — `cover` (the default), `folder`, `front`, `albumart`,
`album` — and refuses any other, because a name the reader did not know would
be written once and then fetched from the network again on every track. The
page is served that list by the plugin (`cover_names` in `get_data`) rather
than holding a copy of it. Only the stem is chosen: the extension still
follows the image's bytes. The setting lives in the plugin's state file, not
in the roots table, which the root mount helper reads and which must not
change for a setting that helper has no use for; and an unknown value there —
what a plugin rolled back past a release that added a name would read —
reverts the setting alone, never the playlist that shares the file. Like
`archive_covers`, it is read at every write and needs no restart.

**A `.lrc` beside a track is its lyrics** (see [the lyrics
chain](#the-lyrics-chain)): `<track stem>.lrc`, the **whole** name compared
case-insensitively — on a share mounted case-insensitively `01 - song.lrc`
and `01 - Song.lrc` are one file, and the writer below uses the very same
predicate for its early refusal that a lyrics file "is already there", so
what is read and what is never written over stay one set. Several
candidates on a case-sensitive disk are settled by name, the exact case
first. It is read leniently: UTF-8 with or without a byte-order mark,
anything else as Windows-1252 (the encoding of every Windows tool of the
2000s; not Latin-1, which would turn the typographic apostrophe `’`, `œ` or
`…` into control characters; the five positions CP1252 leaves undefined keep
their Latin-1 value, so the fallback never fails), through a bounded read so
a huge file misnamed `.lrc` costs a few kilobytes. Timestamps make it
synced, their absence plain text. The lookup runs under the same circuit
breaker as the cover's, and its answer is told apart three ways: no `.lrc`
(the one case worth offering to keep lyrics found elsewhere), a readable
one, and one that holds nothing worth showing — logged and left alone, not
offered over, since the owner's file is not ours to judge. A folder that
cannot be listed is not "no `.lrc`": it is unknown, and earns no offer.

**Keeping found lyrics is a per-root flag of its own, `archive_lyrics`**,
false by default, toggled by the admin op `set_archive_lyrics` (`{"op":
"set_archive_lyrics", "name": …, "archive": true|false}`), and shown on the
page beside the covers' switch, greyed by the same rule (only an SMB share
mounted read-only). It is separate from `archive_covers` because a cover
speaks for a folder and a `.lrc` for one track, and an owner may welcome one
and not the other. Like `archive_covers` it lives in `media-roots.toml`, is
**not** a mount option, remounts nothing, and is read at every write. The
plugin offers to keep lyrics (`lyrics_archivable`) only when the lookup
answered that no `.lrc` is there, the root is armed, and a share is mounted
writable; and it refuses again on arrival, in the cover's order and for the
cover's reasons — the echo is not one of its files, no declared root owns
the folder, the root is not armed or the share not writable, the lyrics are
empty or over the ceiling, or **any** `<stem>.lrc` is already there,
whatever its case: the owner's own lyrics, timed by hand, are worth more
than anything the network found. Synced lyrics win over plain when both
came, since timing is what a `.lrc` is for; the file is written in UTF-8,
through a temporary in the same folder **hard-linked** to its name, never
renamed: a rename replaces what it lands on, so a `.lrc` saved between the
check and the write, or one only the share's own case folding sees (`CAFÉ.lrc`
beside `Café.flac`), would be lost — the link fails with "already there"
instead, judged by the filesystem itself. A share that refuses hard links
gets the file created exclusively (`O_EXCL`) and written in place: still
never an overwrite, only no longer atomic. The write works
detached, under the archive's own twenty-second bound, and every outcome is
a journal line ("lyrics archived at …", "lyrics not archived: …"). The
homogeneity rule of covers has no object here: a `.lrc` names its track.
`archive_lyrics` is a key of the roots table, beside the share it applies
to. It first shipped as a field of the library the mount helper reads too,
which is why `files-mount` moved to 1.0.2 with it; it has since moved into
the plugin's own row (see [The privilege boundary](#the-privilege-boundary)),
so a new preference of this kind no longer changes the helper.

**Updating an existing installation.** As for every other plugin,
`ritornello-install` installs the binary and, on a device already in service,
appends the `files` entry to `/etc/ritornello/plugins.toml` if it is
missing (it never rewrites what is already there — see [Declaring the
plugins](#declaring-the-plugins)). The unit, the polkit rule,
`/mnt/ritornello` and the credentials directory are installed by the same
run, so the source is usable straight after a deployment.

**Installing or uninstalling `files` from the web configuration page is
refused, in both directions**, and shown as a sentence naming
`ritornello-install` where an Install or an Uninstall button sits for
every other plugin (see [interface.md](interface.md#plugins-table)). The
page can place or erase only a binary in the plugins directory; this
plugin ships with a companion, `files-mount`
(`ritornello-files-mount-<version>-<arch>.tar.gz`, `[companions.files-mount]`
in `deploy/packaging.toml`), which carries `ritornello-media-mount` outside
that directory, its unit and its polkit rule, none of which the page
has any way to touch — doing only the unprivileged half used to leave
the root helper, the unit (enabled at boot) and the polkit rule behind
after an uninstall. `ritornello-install`, a separate program shipped in
the same release, does the whole job instead. The core refuses the same
two gestures itself, independently of the page, against a short list of
this repository's privileged plugins
(`crates/ritornello-core/src/plugins/mod.rs::PRIVILEGED_PLUGINS`) — a
list, not something a plugin announces about itself, since a plugin
that never announces at all (disabled, crashed, not yet started) could
not have said so either way.

**Updating `files` from the page is allowed, while `files-mount` does
not move.** The companion has its own independent version number, like
`PROTOCOL_VERSION`: it answers "did the root helper change?", is never tied
to the product's number or prerelease suffix, and moves only when the
companion itself changes — so an unchanged helper keeps its number across
every release, and updating `files` from the page works across them.
The plugin's archive carries its binary alone, so an update is an ordinary
plugin placement. The core only checks that the release's
`files-mount` version is **equal** to the one `ritornello-install` recorded
in `/var/lib/ritornello-install/installed.toml`; a different version, an
unknown one (no registry, or none recorded for the companion), or a
release that carries no companion refuses the update and sends the
operator to `ritornello-install`, which places both. The pairing is a
second list in the core, `plugins::COMPANIONS`. **`ritornello-install`
alone installs, updates and removes the companion**, always together with
`files`. Because the plugin and the helper share the library crate
`ritornello-files-mount`, `scripts/changed-components.sh` refuses a release
that changes that crate without moving the versions it must move, so a
changed helper can never reach a device under an old number. A release that
does not change it moves neither.
The helper depends on no shared workspace crate (`version_coherence.rs`
refuses one): the text of a root refusal is mapped to its catalog keys in the
files plugin (`root_error.rs`), not in the helper.

**Adding a privileged plugin to this repository means giving it a
companion in `deploy/packaging.toml`** — a `[companions.<name>]` table with
`with = "<plugin>"`, holding its privileged files (an `extra_binaries`
entry, or a `tree` destination under `etc/systemd/system/` or
`etc/polkit-1/rules.d/`), never in the plugin's own table. The guards in
`packaging_manifest.rs` then check both lists against that declaration in
both directions, and name exactly which entry to add or remove if they
ever disagree.

## `ritornello-plugin-console` — the display

A display plugin receives the appliance's full state — `PlayerState`, the
same structured payload that feeds the SPA's Player card (see
[interface.md](interface.md)) — through a one-way call,
`DisplayPlugin::show(state)`, no answer expected. It is not the only call:
the protocol carries **four** kinds of frame today, and a plugin may ignore
three of them. **The core imposes no
layout**: it hands over data, never composed lines, so a future display (an
SSD1306 OLED over SPI/I2C, a wall panel with a scrolling ticker) is free to
lay its own screen out, at whatever size, with no fallback rule to
reimplement and no core change to request one.

Each line on that socket is a **frame**, tagged by a `frame` key with the
payload beside it in `data`. The tagging is adjacent rather than internal
because `PlayerState` flattens `Morceau`, and flatten crossed with an
internally-tagged enum is a known serde blind spot; the state frame's `data`
is therefore byte-for-byte the payload that used to travel bare, which is
what made that migration verifiable.

- `{"frame":"state","data":{…}}` — the `PlayerState`, up to once a second
  while something plays. From `display` contract 1.3 it may carry two more
  fields, both **absent** rather than `null` when there is nothing to say, so
  an older frame reads unchanged (see [Sleep timer and
  alarms](interface.md#sleep-timer-and-alarms) for the behaviour behind
  them):
  - `sleep_timer` — `{"ends_at_unix_s":…,"mode":"immediate"|"fade"|"end_of_track","phase":"armed"|"waiting_end_of_track"|"fading"}`,
    a running sleep timer. `ends_at_unix_s` is a wall-clock instant whose
    meaning follows the phase: the deadline while `armed`, the 5-minute cap
    while `waiting_end_of_track`, the end of the fade while `fading`. The
    **consumer computes the time left** itself: the core republishes when
    the timer changes (armed, extended, a new phase, cancelled), never a
    frame per second for the timer alone — a display that shows a countdown
    needs a clock of its own, as the console's heartbeat is;
  - `next_alarm` — `{"weekday":"monday","hour":7,"minute":0}`, the next
    enabled alarm, in the device's local time; it moves at each minute check
    and with each change of the alarm list.

  From `display` contract 1.4 it also carries `input_locked` — `true` while
  the core's remote lock is on (see the `input` contract 1.2 lock below),
  **absent** when it is off; the core forgets the lock on restart, except the restart an update
  provokes.
- `{"frame":"catalog","data":{…}}` — the declared sources, in
  `SourceCycle` order, and for each one that can enumerate them its named
  presets (see [`ListPresets`](#ritornello-plugin-radio--internet-radio) in
  the radio section). A source that does not enumerate is still listed, with
  an empty list: it exists, and the consumer falls back on `preset_count`,
  which stays the truth about the number.
- `{"frame":"cover","data":{…}}` — the bytes of the cover of what is
  playing, base64 on the wire, pushed **only** to the displays that asked
  for them.
- `{"frame":"lyrics","data":{"href":…,"synced":[{"t_ms":…,"text":…}…],"plain":…}}`
  — the lyrics of what is playing, already parsed (`display` contract 1.2),
  pushed **only** to the displays that asked for them.

**Why the catalogue has a channel of its own** rather than a field in
`PlayerState`, since that is the decision a future reader is most likely to
want to undo. A field present only when it changed would be an *event*, not
a snapshot, and `PlayerState` is a snapshot: the core rebuilds it on every
publication and deduplicates it by equality. A field always present would
therefore send the 51 station names on every per-second frame of playback,
and deduplication would catch nothing, since both values change together by
construction. So there are two `watch` channels, `publie_etat` never calls
`publie_catalogue` and `publie_catalogue` never calls `publie_etat`. The
catalogue is republished only where it can actually change: at core
construction (the sources wired at startup), when a source's presets
arrive, on `add_source` and on `remove_source` — a plugin switched off must
leave the list, otherwise an MPD client would keep a stored playlist to act
on. It is deduplicated the same way the state is, for the same reason: the
radio republishes the same list on every save of its admin page, and that
must not wake the displays.

Both new frames have a **default body that ignores them** —
`DisplayPlugin::catalogue` returns `Ok(())`, `DisplayPlugin::cover` too, and
so does `DisplayPlugin::lyrics`, added later —
which is what makes each new kind of frame a non-breaking addition, and is
also why **no behaviour of this console plugin changed** when the two were
added: a twenty-column screen has no use for either. A frame of a kind the
SDK does not know is treated like an unreadable line (warn, then continue)
and the connection survives.

Covers are **opt-in, and the opt-in cannot lie**: a display that wants the
bytes overrides `DisplayPlugin::wants_covers`, and the SDK *derives* the
`covers` flag of the register announcement from that method rather than
asking the plugin author to declare it (same shape as the `kinds` and
`admin` flags — see [Declaring the
plugins](#declaring-the-plugins)). The core pushes bytes only to the
displays whose announcement carried the flag, and only when the cover
actually changes — change being detected on the state frame's `cover_href`,
which is the identity of the image (the cache key), not a timestamp, so a
cover that stays on screen is never re-sent. The materialization of the
bytes, the only moment the whole image exists in the core's memory, sits
**behind** that filter: a display that does not want covers does not make
anyone pay the file read either. The flag is read once, at registration, and
never re-read; a display that changed its mind has nothing to expect from
it, and needs nothing — `cover` can simply ignore.

A cover frame is **self-contained**: one line carries one whole image, never
a slice. That is what makes it compatible with the SDK's unreadable-line
policy — skipping a self-contained line loses one image, whereas skipping a
slice would produce a truncated image that no check would catch. It carries
the same `cover_href` the state frame publishes for that image, because
frames do arrive in order on a single socket but nothing *inside* an image
says which one it is, and a plugin that must answer "the cover of that
track" (the MPD server does) has no other correlation available. Its ceiling
is `COVER_MAX_BYTES`, **20 MiB** — see the MPD server's section below for
what that number costs and what it excludes.

Lyrics follow the covers' rules exactly. A display that wants them overrides
`DisplayPlugin::wants_lyrics`, from which the SDK derives the announcement's
`lyrics` flag (left off the wire when false, so a display that does not want
them announces the line it announced before), and receives them in
`DisplayPlugin::lyrics`, whose default body ignores them. The core pushes a
frame only when the state's `lyrics_href` changes, after the state that
names it, from its in-memory store. The lines arrive **already parsed**,
times in milliseconds — never LRC, so the one parser of `ritornello-proto`
stays the only one — and the object is the very one `GET /api/lyrics/{key}`
serves, plus the `href` that tells which track the words belong to:
`synced` (the timed lines when the LRC parses, else `null`) and `plain` (the
text otherwise — an unparseable LRC included, still words worth showing —
else `null`), both keys always present. **No bundled display asks for them
yet** — neither the console nor `mpd` overrides `wants_lyrics` — so this
frame has only ever travelled in tests.

Every piece of information the core knows travels both raw and already
resolved into words: `volume` is a number a display can turn into a gauge,
`status` is a sentence a display can just print — no display ever needs a
catalogue of its own to write what a source or the core already put into
words. `overlay` works the same way for a transient overlay (`Volume {
level, muted, text }`, `Tens { offset, text }`, `Message { text }`): the raw
value for whoever wants to draw something, `text` for whoever wants to
print it. Its `remaining_ms` is informative only — the core alone owns the
deadline and pushes a fresh frame the instant an overlay expires — so a
display may animate a countdown but must never decide for itself when the
overlay ends.

There is no `SetLocale` for displays: everything a display has to write
already arrives translated, by the source's own catalogue or the core's, so
a display plugin never has to resolve a word by itself. This is
deliberately not built ahead of need: the day a display wants its own words
(a scrolling ticker with an idiom no one else uses, say), adding
`SetLocale` to the display protocol is a new message a plugin can ignore
until it cares about it — non-breaking, unlike the rest of this protocol
change, which was only safe to make because it happened before the project
was published. That prediction has since been tested twice, by the catalogue
frame and by the cover frame: both were added, both have default bodies, and
**not one line of this plugin's behaviour changed** for either — its only
edit was a test pinning that it does *not* ask for covers, written on the
side that must stay silent, since that is where the regression would happen
if someone added an override by mimicry.

This bundled plugin (`RITORNELLO_CONSOLE_TTY` variable, default
`/dev/tty1`) targets a text screen of about twenty columns. Its layout is
**its own choice**, not a contract every display must follow:

- first line: `SOURCE  n/total` (just `SOURCE  n` when the source hasn't
  declared a count, or declared it as zero — nothing to number, an empty CD
  tray — since "1/0" would be absurd; bare `SOURCE` when nothing is
  selected) — its own idiom, standing in for what each source used to
  compose for itself ("RADIO  P4", "CD 1/3");
- second line: the source's preset name when it has one, else the album
  once a `metadata` plugin has resolved one, else the source's `status` —
  most specific first;
- third line: `artist — title`, with the same four fallbacks (both, either
  one alone, neither) it always had.

Two additions ride on existing lines, each left out whole when it would pass
twenty columns: a running sleep timer's minutes at the end of the first line
(`▶ RADIO  3/12  Z 10m`, computed from `sleep_timer.ends_at_unix_s` and
rounded up), and in standby the next alarm after the clock on the second
(`07:12  A Mon 07:00`). Plain letters and English day names, for the reasons
given in [On the console display](interface.md#on-the-console-display). The
ten-second heartbeat that advances the standby clock also runs while a timer
is set, since the core sends no frame for the countdown.

The position that now rides in every `PlayerState` frame finds no line of
its own here: all three are already spoken for — source and count, name or
album or status, artist and title — and the core publishes one such frame
per second throughout playback, so a fourth line built around a clock would
cost a full screen erase every second it played. A test locks the choice
down: a frame that only changes `position_s` composes the exact same three
lines as the one before, so nothing is rewritten and nothing flickers. Any
other display plugin is free to draw the field instead — the console is
simply too narrow a screen to be the one that does.

An overlay, when present, takes the whole first line and blanks the rest —
the display owner's own call. The volume/mute overlay used to span two
lines ("VOLUME" then "65 %") before this protocol moved its text into a
single `text` field; folding it onto one line is the one visual change
accepted during that move — every other view stayed pixel-identical.
Control characters coming from any field — a station name, a status word,
an ICY title — are filtered before writing to the tty: now that the plugin
composes from raw network-sourced strings itself, every one of its three
lines is data that needs sanitizing, not just the title line as it used to
be.

The core's config page (`http://<host>:8080/config`, `/status` redirects
there) also offers an **audio output** picker, based on the ALSA devices
the system knows about (`aplay -L`) — a Bluetooth speaker already paired
through `bluetoothctl` will show up there automatically once exposed by
`bluez-alsa`.

## `ritornello-plugin-generic-input` — inputs

It opens **all** readable evdev devices (non-exclusively: the keyboard
keeps working normally) and translates keys into commands according to
its own `input-bindings.toml` (see [Where a plugin keeps its
data](#where-a-plugin-keeps-its-data)). Its page
`http://<host>:8080/plugins/generic-input/` lists the detected devices,
lets you learn the key — or the keys — of each action, load a bundled preset
(`mce`, `keyboard`) and save; it also lets you import a preset from an
uploaded `.toml` file and export the selected device's current bindings to
such a file. Variable: `RITORNELLO_INPUT_PRESETS` (the bundled presets
themselves — data the repository ships and `deploy.sh` installs, read by
this plugin but never written by it, hence installed system-wide rather
than kept in its own data directory; see [Where a plugin keeps its
data](#where-a-plugin-keeps-its-data) above).

On a phone its text buttons (Refresh, Learn, Clear, Load, Import, Export, Save)
become icons, each still named by `aria-label` and `title`.

While the remote is locked, the page shows a "Remote locked" banner at its
top saying how to unlock it (the long press, or the padlock on the Listen
page), following the core's `input_locked` live: someone testing keys there would otherwise
take the ignored keys for a broken remote or broken bindings.

Devices are found at startup and then **every five seconds** by the plugin
itself: each tick lists `/dev/input` and opens any `eventN` node not already
open, exactly what the page's "Refresh" button does (the button still
works, and racing it is harmless — a node is reserved before it is opened,
so it is never opened twice). This is what brings a remote back after its
USB receiver is unplugged and plugged in again: the reader of the old node
ends with it, and the next tick opens the new one. Before this rescan
nothing did, and the remote stayed dead until a restart or a click on
"Refresh". A tick that finds nothing new costs one directory listing, runs
off the async runtime, and logs nothing above `debug`.

A node that cannot be used — unreadable, or whose event stream cannot be
started — is reported as a `warn` **once**, not at every tick; while it
stays that way the repeats go to `debug`. The failure is reported again
only once the node has actually been listened to, or after it has left
`/dev/input` (a node that comes back is a device plugged in again). An
unreadable `/dev/input` itself is likewise reported once per outage.

Learning listens for thirty seconds, in a dialog naming the action and the
device; the four ways out of that dialog — its "Cancel", the cross, Escape,
a click on the veil — all cancel the listening session on the device, not
just the box on screen. A checkbox there **adds** the captured code to the
codes already on the row rather than replacing them, so a single action can
answer to several keys. And a code claimed by two actions is flagged under
both fields while it is being typed, each message naming the other action,
with saving refused until one of them releases it — the very
`duplicate_code` this plugin would answer with, said one round trip
earlier.

Each line an input plugin writes on its socket is an `InputMessage`: a
`Command` plus an optional `"held": true` flag set when a key **repeats
while held down** rather than being freshly pressed — for this plugin,
kernel autorepeat (evdev `value == 2`) on an already-known key. Absent (or
`false`) means a fresh press. `held` is **additive and backward
compatible**: a plugin that writes a bare `Command` line (no `held` field)
keeps working unchanged, parses as `held: false`, and `false` is never
serialized, so pre-existing messages stay byte-identical on the wire.

This plugin only marks **volume** repeats as `held` — a held Stop or Next
would otherwise machine-gun the command, since the kernel repeats much
faster than a sane step rate — and drops repeats of every other command
rather than forwarding them. The core, for its part, **paces** held volume
commands itself (an initial delay, then one step per interval; see the
volume-hold card in [interface.md](interface.md)) and ignores `held` on
any command other than volume, so a plugin that did send it elsewhere
would have no effect.

Plugins built with the Rust SDK return an `InputMessage` from
`next_command`; `From<Command>` covers the non-held case, so a plugin that
never sends held repeats can keep returning a bare `Command` — the wire
format stays backward compatible either way.

`input` contract 1.1 adds the sleep timer's three commands:
`SetSleepTimer` (`{"minutes":…,"mode":"immediate"|"fade"|"end_of_track"}`,
replacing any running timer), `ExtendSleepTimer` (minutes added to the
running timer; past its deadline, counted from now) and `CancelSleepTimer`.
The core drops all three in standby. This plugin binds none of them — a
physical key for the timer is out of scope — but any input plugin may send
them; the web page's menu does (see [Sleep timer and
alarms](interface.md#sleep-timer-and-alarms)).

`input` contract 1.2 adds the **remote lock**: three commands, `ToggleInputLock`,
`SetInputLock(bool)` and `InputLockRefused`, and a plugin-side opt-in.
`InputLockRefused` is what a plugin that honours the lock sends when it refuses
a key: the core shows the LOCKED message on the displays (standby included) and
does nothing else — no lock change, no lock sound — and only while the lock is
on, so a refusal crossing an unlock says nothing. Throttling it is the sender's
business. A core older than 1.2 logs it as an unknown command and skips it.
A plugin that honours the lock overrides `InputPlugin::input_lock`, returning the sender of a `watch`
channel it reads; the SDK announces that as `input_lock` (omitted from the
announcement when false). Only such a plugin ever receives anything from the
core on its input socket, and the only frame the core writes back is
`{"frame":"lock","locked":true|false}` — the current value at connection, then
once on each change of it. A plugin that did not opt in is never written to,
and an unknown frame, or an unreadable line, is logged and skipped by the SDK's
reader rather than ending it. A plugin that opts in without the SDK should
know that the core's lock writer never gives up on a slow reader: a write
blocked past its 2-second deadline is logged once and then waited for, and when
it completes the writer sends the lock's current value if it moved meanwhile,
so a plugin that stops reading for a while catches up on resuming. Only a write
error (the peer is gone) ends the writer, and the commands the plugin sends keep
flowing throughout. The core does **not** filter commands itself:
what a locked state means for its own keys is the plugin's decision (the MPD
plugin does not opt in: phone apps are an adult's remote).

This plugin opts in. Its "Lock (long press)" action binds a key to
`ToggleInputLock`, and the hold is timed **by the plugin**, not counted in
autorepeats: a press arms a 2-second deadline, a release disarms it, and the
toggle is sent when the deadline passes — whether the remote's receiver repeats
the held key (an autorepeat only lets the plugin notice the deadline) or sends
one press and one release. One hold toggles once; the key must be released and
pressed again to toggle back. The lock key never sends anything on a plain
press, and it keeps working while locked, since it is the way out. While
locked, **every other key is ignored — Power included**, and so are their
autorepeats; the core applies whatever it receives, so this is the only place
that stays silent. Silent toward the music, not toward the owner: the press of
an ignored key sends `InputLockRefused`, so the displays say LOCKED, at most
once every 3 seconds counted from the last one sent and shared by every device
(a remote drummed on does not re-arm the message or bother the core on every
key: LOCKED stays up while keys keep coming, and goes `overlay_ms` after the
last refusal sent); autorepeats, releases and the lock key itself never send
it. Learning is unaffected: a key being learned is captured, not
interpreted, locked or not. The state belongs to the core: the plugin only
mirrors the `lock` frames the SDK feeds its `watch`, so a restarted plugin
comes back locked if the core still is (it is told at connection), and a core
restart unlocks, except the one an update provokes (the core keeps the lock
through it, as it keeps the sleep timer).

**Updating an existing installation** (old hard-coded-keyboard
`ritornello-plugin-mce`): the old `deploy.sh` removed the
`ritornello-plugin-mce` binary, but `ritornello-install` knows nothing of it,
so delete `/usr/local/lib/ritornello/plugins/ritornello-plugin-mce` by hand or
it keeps running after an update. The installer appends the `generic-input`
entry to `/etc/ritornello/plugins.toml` if it is absent. What it does **not** do
is delete the old entry — it never removes anything (see [Declaring the
plugins](#declaring-the-plugins)) — and that entry now names a binary
that no longer exists, which the core reports at every startup. Delete
the `name = "mce"` block by hand, once.

## `ritornello-plugin-mpd` — the appliance seen as an MPD server

It speaks the MPD protocol over TCP so that a phone's MPD client — M.A.L.P.
is the one this was built against — can act as a remote control, with a
screen, without an app to write. One binary serving **two kinds**: the
`display` half receives the core's frames and drops them in a shared state,
the `input` half pushes protocol `Command`s the client's actions translate
into. There is no third path: everything it can show is something a display
already receives, and everything it can do goes down the very channel the
infrared remote feeds — including the two commands added for it,
`Command::SetVolume` (`setvol`) and `Command::SelectSource` (`load`), which
are absolute where the remote's keys are relative and are therefore now
available to any input plugin (see [interface.md](interface.md)). Nothing
here reaches into the core sideways.

**What a client sees.** Each audio **source** declared in `plugins.toml` is
a **stored playlist** (`listplaylists`), named exactly as the manifest names
it, and listed **in the order the catalogue frame carries** — the plugin does
not sort, deliberately: that order is the core's source-cycle order (today,
the names sorted alphabetically, re-sorted when a source is wired late so
that the cycle does not depend on boot chronology), which is the order the
remote's source key walks. Re-sorting on this side would just be a second
opinion about it. Its entries are that source's named presets
(`listplaylistinfo`), and the **active** source's presets are the **queue**
(`playlistinfo`, `plchanges`, `currentsong`, `status`). That correspondence
is what makes the appliance readable from a client at all: "load the radio
playlist" means "listen to the radio". So `load` does not concatenate as it
does in MPD — the queue *is* the active source's list, hence loading one is
choosing one, and it emits `Command::SelectSource`. Playing an entry emits
`Command::Select`. `listplaylistinfo` answers for a source that is not
playing too, since what a source contains is a fact about the source, not
about what plays.

Two details of that listing are decisions rather than accidents. Each entry
carries a `Last-Modified` of `1970-01-01T00:00:00Z`, a **constant**: no date
exists on this side — a source is not a file — and deriving one from the
clock would make a client believe a list had just changed every time it
re-read it. The field is nonetheless emitted rather than omitted, optional
though the protocol makes it, because clients read it without keeping it
(libmpdclient sorts its lists on it) and its absence trips them; a value that
will never move can never lie. And a client that asks **before the first
catalogue frame** gets nothing at all, which is the truth of that instant —
the plugin then knows of no source — and it will re-read after its
`stored_playlist` wake-up.

**Browsing, and what browsing means here.** There is no tag database — nothing
indexes artists or albums on this appliance — but there *is* content to walk:
the sources, and each one's presets. `lsinfo` therefore answers the stored
playlists at the root (exactly what real MPD does there, and exactly what
`listplaylists` returns), and a source name lists that source's entries, the
same lines `listplaylistinfo` gives. A client's file browser thus shows the
library the appliance actually has. The tag queries — `list`, `find`, `search`,
`count`, `listall`, `listallinfo`, `listfiles` — answer **well-formed and
empty** (`count` answers `songs: 0`, `playtime: 0`, which clients read without
testing). That is a correction, not a softening: they used to be refused, on
the theory stated below that a client greys out whatever `commands` omits.
M.A.L.P. does not — its Albums tab showed an error where an empty list shows
nothing — and the whole point of that paragraph is the difference between
"empty tabs" and "tabs that crash". A search with no filter is still refused,
because a truncated request must be learned rather than mistaken for a search
that found nothing.

**Playing an entry of a stored playlist.** Touching a track in a playlist has to
play it, and it used to answer `ACK 5`. A client that "plays" an entry adds it to
the queue first (`add` / `addid`), often after emptying it (`clear`), so those
three are handled — by translating "play this entry" into the only vocabulary
the appliance has: pick the source, then the preset. The URI makes that possible
because **we** published it (`currentsong`, `listplaylistinfo`, `lsinfo`) and it
names both. Two commands go out when the entry belongs to another source, one
when it is the active one; `addid`'s position is ignored, there being no queue to
insert into, and an index falling in a hole of a sparse list is refused just as
`playid` refuses it. `clear` answers OK and does nothing: there is no queue to
empty, and an `ACK` there would abort the `clear`/`add`/`play` list a client
sends to play a track — the refusal would cost exactly the feature. The `play`
that ends such a sequence carries a rank the client **deduced** (the last one
after an `add`, 0 after a `load`), which means nothing in a queue that did not
grow: right after an `add` it starts nothing more, the entry being chosen, and
right after a `load` it is read in the source just loaded, whose frame may not
have come back yet. Only `status` and `currentsong` may stand in between, since
that is where a client reads the length it deduces the rank from. The client
re-reads `status` and finds the queue unchanged: a benign surprise, against a
gesture that works.

**What a client does not get**, and this is a list, not an apology: no queue
*rearranging* (`delete`, `move`, `swap` — the queue is not ours to reorder, it is
what the active source offers), no writing playlists (`save`, `rm`,
`playlistadd` — a source's presets are edited on that source's own admin page),
and no `update` (there is no database to index). `consume` is reported as
`0` and cannot be set: reported rather than omitted, because clients read it
unconditionally and misbehave without it, but writing it is refused — there
is no writing arm for it. `repeat`, `single` and `random` are the three that
**can**: `random 0|1`, `repeat 0|1` and
`single 0|1` reach `Command::SetRandom`/`SetRepeat`, the same absolute
commands the web remote's two mode buttons send (see
[interface.md](interface.md)), and `status` reports the real, persisted
value rather than a constant zero — see
[the play modes](#the-two-play-modes-random-and-repeat) for what the
value means and which sources honour it.

MPD splits the repeat setting into two flags where Ritornello holds one
value, so `status` and the two commands translate against the known
setting. `status` reports off as `repeat: 0` and `single: 0`, all as
`repeat: 1` and `single: 0`, one as `repeat: 1` and `single: 1`. `repeat 0`
sets off; `repeat 1` sets all from off and leaves all and one unchanged;
`single 1` sets one; `single 0` sets all from one and leaves off and all
unchanged. `single 1` from off is the one translation that is not a
literal reading: in MPD it means "stop after this song", a mode Ritornello
does not have, so it turns repeat-one on and the next `status` shows
`repeat: 1` — an honest report of what the device does, rather than an
acknowledgement the following frame would undo. `single oneshot` and
`consume` are refused. Neither command guards against
standby specially: like every command here, it is accepted and has no
effect while the device is off, the core swallowing it before this plugin
ever sees the difference. (Only `Power` and a source choice act in standby:
`load`, and `add` of another source's entry, wake the device on that source;
an `add` of an entry of the active source emits only `Select(n)`, still
ignored in standby.) There is one audio output, always
enabled, and `enableoutput`/`disableoutput` are refused — a client that sees
no output at all displays "muted" and stops trying.

**`commands` is what makes this honest rather than merely incomplete.** A
well-behaved client reads that list and greys out the rest itself; the
difference between "empty tabs" and "tabs that crash" is exactly that
answer, so the list must never promise more than the dispatch really
handles, and a test walks it to check that each name it carries is. Its
counterpart `notcommands` answers empty, which is the honest answer and not
a stub: `notcommands` lists what the current password *forbids*, and there
is no password here, so nothing is forbidden by permission — what does not
exist is simply absent from `commands`. The banner, on the other hand,
announces version `0.23.5`, which the plugin does not implement in full.
That overstatement is deliberate: clients derive their capabilities from the
version number and not from `commands` alone (libmpdclient and M.A.L.P.
compare it before emitting `plchanges`, `seekcur` or `tagtypes`), so
announcing a low version would make them give up commands that do work. The
opposite risk is bounded by `commands`, which tells the truth, and by the
`ACK 5` everything else gets. `binarylimit` is part of that bargain: at the
version announced a client treats it as a given and sends it **while
connecting** (M.A.L.P. does), so refusing it meant an `ACK 5` at the worst
possible moment. It is honoured, clamped to `[64, 65536]` rather than refused —
the upper bound is our decision and not a rule of the protocol, and a slice
smaller than asked for is always legal, since the value is a maximum. The gain
is real: a 500 KiB cover took sixty-two round trips in the 8 KiB default.

### Idle, and what counts as an event

**The clock is not an event.** The core pushes a state frame **once per
second** while playing, and the only field that moves is `position_s`. Treating
that like any other change woke every client asleep on `idle player` once a
second; M.A.L.P. then re-asked `status`, `currentsong` **and the cover art** at
that rate, which chopped up the very chunked transfer it had just started. Real
MPD never emits `player` for elapsed time — `elapsed` is read from `status`,
whenever the client wants it. So a position change only counts when it is a
*move*: an appearance or disappearance, any step backwards, or a jump forward
of more than five seconds. Five and not one because frames travel through a
`watch`, which coalesces: a relay momentarily behind sees the clock skip two or
three seconds with nobody having moved anything. The price is that a seek under
five seconds does not wake sleepers; they read it at their next `status`, where
`elapsed` is always right.

**On a stream whose position nobody knows, `elapsed` is how long it has been
listened to**, as MPD does: from the start of that preset, across its titles,
frozen by a pause. Without it M.A.L.P. counts by itself and starts again from 0
every thirty seconds. `status` then gives no `duration`, even when a plugin
announced the song's: the two do not count the same thing.

**A cover that is announced is waited for, not refused.** The core sends the
state first and the bytes second, so at every track change there is a window —
the time to read a `folder.jpg` off a share — where the frame already names the
next `cover_href` while the plugin still holds the previous image. That window
is exactly when the client asks, since that same frame is what woke it.
`albumart` used to answer "No file exists" there. The reasoning (the client will
re-ask at the next wake-up) holds for an ideal client; M.A.L.P. **remembers the
absence** per track so as not to hammer the server, and never re-asked — the
cover stayed blank until the next track, where it happened again. The session
now waits up to three seconds for the announced image, and refuses only when
nothing announced one, when the URI names another track, or when the wait runs
out. Waiting costs nothing to anyone else: a session is a task of its own.

**Every refusal is logged with the whole command**, arguments included, at
`info`. A client that hits an unhandled command shows a generic message —
"unsupported" — and the operator then has no way of knowing *which*: that is
precisely what was missing to diagnose M.A.L.P. failing to play a track from a
stored playlist. `info` and not `warn`, because a refusal is an ordinary
protocol answer (a client tries, learns, moves on) and the core only keeps
`warn` and above for its "recent errors" card — pouring every unknown command
from a chatty client in there would fill it with noise.

### Dense positions, sparse indices

**This is the one thing worth reading before touching this plugin.** Preset
indices are **1-based and may be sparse**: `Stations::preset_count` returns
the *maximum* number in use and not a count, so stations numbered 1, 5 and
99 are perfectly legal (see the radio section, and
[interface.md](interface.md) for the general rule). MPD positions, on the
other hand, are **dense**. The mapping is therefore:

| MPD | this appliance |
|---|---|
| `Id`, `songid` | the preset index as-is — sparse, ≥ 1 |
| `Pos`, `song` | the **rank** in the list returned — dense, 0-based |
| `play <POS>` | the index found at that rank, never `POS + 1` |
| `play -1`, `playid -1` | the current song: the Play key, or nothing when already playing — what M.A.L.P.'s play button sends after a Stop |
| `playid <ID>` | `Select(ID)`, but only after checking the id is really *in* the list |
| `playlistlength` | the **length** of the list, never the maximum index |

Three stations numbered 1, 5 and 99 therefore answer `playlistlength: 3`,
never 99 — publishing the maximum would make a client ask for ninety-six
entries that do not exist. And `playid` checks membership rather than
comparing against a bound, because an id below the maximum yet absent from a
sparse list must be refused, where a bound check would let it through. The
distinction is invisible on a dense list, which is exactly why it has to be
written down: the bug it prevents only appears on a hand-edited, sparse
station file.

The queue itself is built on two branches. When the catalogue holds a
**non-empty** list for the active source, that list is the queue, sparse
indices included. Otherwise the plugin **synthesizes** `1..=preset_count`,
which is dense by construction (`Pos = Id - 1`); that fallback is what shows
the twelve tracks of a disc, since the cd names nothing and its catalogue
entry carries an empty list — meaning "I only have numbers", not "I have
nothing". An absent `preset_count` becomes **zero** entries, not the ten of
the web UI's default grid: that grid is a keypad, and announcing ten
entries would make a client ask for ten things of which none exists. Note
what the synthesis cannot do: `preset_count` describes the *active* source
only, so `listplaylistinfo` on an idle source that does not enumerate
answers a well-formed **empty** list rather than a guessed number.

### Network posture

`0.0.0.0:6600` by default — the same surface the appliance's web server
already exposes — and **no password**. The consequence, stated plainly:
**anyone on the local network can change the station, switch source, move
the volume and cut the sound**, exactly like anyone holding the remote in
the room. That is the deliberate trade (`password` is even accepted without
being checked, so that a client configured with one is not rejected for it;
it grants nothing, because nothing is restricted), and it is worth knowing
before exposing port 6600 on a network you do not trust. One capability is
withheld rather than granted by that logic: `kill` is **refused**, not
ignored, because shutting the appliance down from the network without
authentication is something no remote in the room can do.

Settings live in its own `mpd.toml` (see [Where a plugin keeps its
data](#where-a-plugin-keeps-its-data)), two keys, `listen` and `port`. No
file has to be provisioned: the
defaults are exactly what `deploy/mpd.example.toml` contains, and a file
that is missing, unreadable or refused by validation falls back to those
defaults **with a log line** rather than refusing to start — a plugin that
refuses to start disappears from the status page instead of explaining
itself on it, which is the same policy the radio's station table follows.
The admin page is at `http://<host>:8080/plugins/mpd/`; it writes the file
through a temporary and a rename, so no power cut leaves a truncated toml.

**A change takes effect at once**: a successful save pushes the new settings to
the network half, which binds the new address/port itself — no restart, which
is what the page used to ask for. Three properties of that rebinding are worth
knowing. The old listener is dropped **only once the new one is bound**, so a
port already taken, or an address no interface carries, leaves the appliance
serving where it was serving (the failure goes to the log; the page still says
"saved", because the file *was* saved and validation cannot foresee an occupied
port). Sessions already open are **not cut** — they hold their own socket,
which closing a listener does not touch, so a phone that is listening keeps its
connection on the previous port until it closes it itself, where a real MPD
restart would have torn it away. And the session cap survives rebinding: the
semaphore lives outside the loop, so `MAX_SESSIONS` cannot be worked around by
saving repeatedly.

**The port is bound before the plugin announces itself.** That is the same
doctrine the SDK holds for its Unix sockets (bind first, announce second —
see [Declaring the plugins](#declaring-the-plugins)), and here it buys
something concrete: a port 6600 already taken makes `main` fail *before* a
`Runtime` even exists, so the plugin dies **unannounced**, the core reports
it as dead-before-announcing, and the **status page shows it**. Without that
ordering, an occupied port would be something an operator had to guess from
the logs.

### Four limits, and why each exists

This is a port open to the whole local network on a device with a single
gigabyte of RAM shared between mpv, the core, the web UI and the nine
plugins the reference manifest declares.
None of these four needs malice to be reached — a port scanner or a buggy
client gets there by accident, and taking down the plugin here takes down
the music with it.

- **Per line: 8 KiB** (`MAX_LIGNE`). Without it, a client that connects and
  sends bytes while never sending a newline makes the plugin allocate until
  the allocator gives up. The line reader is written by hand
  (`fill_buf`/`consume`) for exactly this reason: `BufReader::lines()`
  accumulates to the `\n` without any bound. 8 KiB is twice MPD's own input
  buffer and an order of magnitude above the longest legitimate line (a
  quoted playlist name, a few hundred bytes). Over the limit the connection
  is **closed**, not `ACK`ed: the command name is unknowable by then, so
  there would be nothing to name in the ACK, and keeping a connection that
  has already left the protocol buys nothing.
- **Command-list bytes: 256 KiB** (`MAX_OCTETS_LISTE`), alongside a count of
  **2048 commands** (`MAX_COMMANDES_LISTE`). Between `command_list_begin`
  and its `end` nothing executes and every line is *kept*, so a client that
  never sends the `end` grows a `Vec` without bound. The count alone was not
  enough: 2048 legitimate lines of 8 KiB is 16 MiB, the very order of
  magnitude the line limit exists to forbid — which is also why MPD
  expresses its own limit in bytes. One caveat, because the unit invites a
  wrong reading: these count **bytes of text, not bytes of heap**. Tokenizing
  allocates a `String` per token, so a legal line of `"a a a a …"` becomes
  thousands of one-character strings, and 256 KiB counted can weigh several
  real mebibytes.
- **Composed response: 1 MiB** (`MAX_REPONSE`) — the most instructive of the
  four, because it is the one a command-list limit does *not* cover: that
  one bounds commands, not what they **produce**. A list of 2048
  `playlistinfo` — **26 KiB of input**, a loop, no malice whatsoever —
  returns four lines per queue entry, up to 1020 lines per command at the
  maximum `preset_count` of 255: two million `String`s, and above all **a
  single contiguous allocation of tens of mebibytes** at the moment of
  flattening it all for the `write_all`. On a Pi 2 B a contiguous request
  that size fails against fragmented memory long before the total is
  reached. 1 MiB still admits some sixty complete `playlistinfo` in one
  list, the longest legitimate response being about fifteen kibibytes.
- **Simultaneous sessions: 16** (`MAX_SESSIONS`). The multiplier of the
  other three: each of them bounds one connection, and nothing bounded the
  number of connections, so a hundred sessions reached the device's gigabyte
  by the one path the other ceilings left open. 16 is three times any
  legitimate population (two phones, `mpc` on the device, a tablet, a
  desktop client — and MPD clients open one connection each, sometimes a
  second to hold an `idle` apart). Over it a connection is **refused at
  once** rather than queued — making it wait would hold a descriptor open
  and let the client believe it is being served, whereas an unreachable MPD
  server is a state every client knows how to display — and the log names
  the ceiling so the cause reads without guessing.

### `idle`, and the wake-up that must not be missed

The delicate part of this plugin is not in the protocol. A client that sends
`idle` just after something changed must return **immediately**, not wait
for the next change; a bare `Notify` loses that, because the notification
fires while the session is still reading its versions and composing its
request, before it has subscribed. So the shared state keeps a **monotonic
counter per subsystem**, the session remembers them before going to sleep,
and the wait begins with a **comparison**. It is that comparison that
forbids the missed wake-up; the `Notify` only spares a polling loop. Four
subsystems are named: `player` (playback, pause, stop, preset change,
position), `mixer` (volume or mute), `playlist` (the queue changed — since
the queue *is* the active source's presets, that means a source change) and
`stored_playlist` (the catalogue of sources or of their presets changed). An
`idle` naming only subsystems this server never emits waits **for ever**,
which is the correct MPD behaviour and not an oversight; a *misspelled*
subsystem is refused, because a client left silent for ever diagnoses far
worse than one that got an `ACK`.

### Album art

**The title stands in for a missing `Album`** in `currentsong`, once the picture
is held. M.A.L.P. asks for a picture only for a song that has an album, and
again only when the album changes, so a radio's songs never showed one. The
`Album` appearing together with the picture is what makes it ask. Every MPD
client sees that album; the web UI does not.

`albumart` and `readpicture` answer **exactly the same bytes**, and that is
not a shortcut. For MPD they are two different origins — a file *beside* the
track, versus a picture *embedded* in its tags — whereas this appliance has
exactly **one** cover per track whatever its origin, the core having already
arbitrated between the neighbouring file, the embedded tag and the network
(see [the cover chain](#the-cover-chain)). Distinguishing them here would
need information the display protocol does not carry, and M.A.L.P. tries one
then the other: answering only one of the two would make the cover depend on
which the client happens to try first. The single difference is MPD's own —
`readpicture` publishes a `type:` line.

The image is served **in chunks of 8 KiB**, which is MPD's own `binarylimit`
default and therefore the ceiling a client that never sends `binarylimit`
(all of them here, since the command is not handled) expects never to be
exceeded; serving 64 KiB to a client sized for 8 would be a buffer overrun
in its process caused by ours. `size:` is the size of the **whole** image
and not of the chunk, since that is what tells the client how many
round-trips remain. The bytes never travel through the session's text
accumulator — the amplification factor described under `MAX_REPONSE` has no
purchase on them — and the image itself is not counted per connection: it
lives **once** in the process, behind an `Arc`, however many sessions read
it.

Those bytes come from the cover frame the core pushes (see the console
section above). The plugin cannot fetch them itself: the `cover_href` a
state frame carries is a URL of the *core's* HTTP server, which the plugin
has neither the right nor the means to read. It is the only plugin in the
repository that overrides `wants_covers`, and that single line is what turns
cover pushing on for the whole appliance.

**The ceiling is 20 MiB, and its consequence is user-visible.** A cover above
that is not pushed, so it appears **in the SPA and not in MPD**: the web
route streams the file and never has to materialize it, while pushing on a
socket **forces** materialization — the bytes, their base64, the rendered
line. The value was raised from an initial 2 MiB because the owner keeps
album scans on his NAS that exceed 2 MiB, and the cost was measured before
accepting it: pushing a 20 MiB cover took the producing process's resident
high-water to about **97 MiB**, some 4.8 times the image, once per track
change, under a tenth of the device's 1024 MiB. (That measurement was taken
on a dev build under WSL, not on the Pi.) The encoded line is built **once
per publication** and shared between relays by `Arc`, so a second asker for
the same cover — a second subscribed display, or the same one returning to a
cover it has already seen — costs nothing measurable: the peak drops by about
22 % from the second ask onward, and stays flat however many follow. Beyond
the ceiling it is not a cover but an accident: the 150 MB PNG on a share that
the core's HTTP route names as a real case would cost half the machine.

The limit is checked on the **file's size, before a single byte of content
is read** (on `metadata`), and the reason is worth keeping: a file size
requires **no knowledge of the format** — no header to interpret, no
decoder — so it is indifferent to JPEG, PNG, WebP or whatever comes next. A
`take` before the read stays in place as a net, in case the file grows
between the stat and the read. Exceeding the limit is a **refusal, not an
allocation error**: no frame is emitted, the display simply has no image,
the same silent-failure policy as cover fetching itself. Re-encoding or
generating thumbnails was considered and **rejected**: only JPEG has a cheap
reduced decode, the input is not necessarily JPEG, and the feature would
become a multi-decoder project. It stays possible later, and its place would
be the core's `cover.rs`, where the SPA would benefit too. A dedicated
range-request socket was considered and rejected the same way: the ceiling
covers the real cases, and the pattern keeps its own value for the day a
*second* display wants covers.

One rigour that is easy to mistake for a bug: **the requested URI is checked
strictly against what is playing at that instant**. `currentsong` publishes
`file: ritornello://<source>/<index>`, so `albumart ritornello://radio/17`
means "the cover of whatever preset 17 is playing *now*" — a URI whose
content changes underneath it, which never happens in an ordinary MPD where
a URI is a file. Serving anyway would hand the client the **wrong** image as
soon as its request is one track late, and the damage would be durable,
since clients cache the cover **under the URI they asked for** (M.A.L.P.
does): the poisoned entry would never be invalidated. So a mismatch is
refused, and so is a mismatch of the `href` between the current state frame
and the cover held — the core sends state first and cover second, so that
window really exists. The refusal is transient and repairs itself: a cover
change wakes `player`, and the client asks again.

### `pause 0` / `pause 1`, and why there is no `SetPause`

The protocol's pause is `Command::PlayPause`, a **toggle**, while MPD's
`pause 1` is absolute. The plugin bridges the two with an **optimistic local
state**: right after pushing a command it records the only two effects it can
predict — `PlayPause` flips playing↔paused, `SetVolume` sets the volume —
and `status` reports *that*, so a client that sends `pause` then `status` in
the same breath does not read the state from before its own command and see
its button fail to move. The next frame from the core is the authority and
overwrites it. `pause 1` therefore emits **only if the state differs from
the target**, which closes the remaining race: a client that repeats `pause
1` having missed the confirmation must not resume playback. Stopped, `pause`
emits nothing at all whatever its argument, since `PlayPause` would start a
playback neither the plugin nor the source knows the what or the where of —
though a malformed `pause 2` is still an `ACK` even when stopped, argument
validation coming before that guard.

Nothing else is guessed. Predicting what a `Select` does to the position,
the track or the preset would be wrong more often than right — the active
source decides that, and it alone. A slightly late `status` is benign; a
`status` that invents a track is not.

**No `Command::SetPause` was added**, and that is a decision rather than an
omission. It would weigh down a protocol shared by every input plugin with a
variant only a network client would ever emit, and it would ask the core and
every source for a guarantee they do not have — pausing a live stream is not
something a source necessarily honours. The optimistic layer buys the same
client-visible behaviour exactly where it was needed, in the client's own
`status`, without asking anyone to promise anything.

### Not yet verified on hardware

Like the rest of this chantier, **none of this has ever run on the
device**: the test suite covers it, hardware does not. Two behaviours in
particular are open rather than settled, and are the first things to try on
the Pi:

- **disabling a source while an MPD client is connected.** Turning a plugin
  off removes it from the catalogue, which is republished, so the client's
  `listplaylists` should **shrink** and its `stored_playlist` wake up should
  fire. The path is there and tested in Rust; nobody has watched a phone do
  it.
- **a cover arriving while a permanent status is on screen.** Nothing read in
  the code says the two interfere — a cover landing republishes the state,
  and that frame carries the remembered status unchanged — but the
  combination has never been watched on the device, and it is on the list
  precisely because a status that vanished the moment a cover arrived is the
  kind of defect only a screen shows.

## `ritornello-plugin-web-streaming` — web streaming

It plays the audio of web links — YouTube first, then every site that
[yt-dlp](https://github.com/yt-dlp/yt-dlp) knows how to read (SoundCloud and
Bandcamp are among the ones captured for its tests) — and downloads it to a
folder of a writable network share. A video is never shown: yt-dlp is asked
for the audio stream only, and the advertisements of a site are inserted by
its own player, which is never involved. The name was chosen on purpose
over "YouTube": in French, "streaming musical" does not mean radio, and the
plugin is not tied to one site.

It is a source plugin with an admin page, `http://<host>:8080/plugins/web-streaming/`,
and it announces the `headphones` icon (see [A source's icon](#a-sources-icon)).
It is **not installed by default**: it ships in every release and is offered
in the installables dialog, but the installer preselects nothing on a new
device. It needs **`python3`** on the device (see
[yt-dlp, managed by the plugin](#yt-dlp-managed-by-the-plugin)).

### Presets

Presets are kept **by position** like the radio's, but what the core
numbers is not the row (see [Numbers and playlists](#numbers-and-playlists)):
rows are reordered by dragging a row by its ⠿ handle, with a finger (after a 0.4 s
press) or a mouse (or with the ▲▼ arrows, the keyboard path), announced to the core as
`preset_count`, listed by name for `list_presets`. They are kept in
`entries.toml`. A change that moves or renames the preset
that plays (or is armed) corrects its number and name on the card and in
`state.json`, found again by its link; one deleted while it plays keeps
playing with no number.

**There is no Save button: every add, removal, move or rename is written at
once.** The page names a preset by its number *and* its link when it asks for
a change, so a page that has gone stale (another browser changed the list)
is refused with a "the list changed meanwhile" message and shown the current
list instead of acting on the wrong row. A rename to an empty title is
refused; a 256th row, or a link already in the list, is refused with its
own message (`table_full`, `already_present`).

Links are pasted in the **Add** dialog, opened from the Presets card's
header, **one link per line**. The dialog closes at once; each link then
appears at the end of the list as a line of its own, with its state: waiting,
being read, failed (with the reason), or, for a `watch?v=…&list=…` link, a
choice between keeping the video and keeping the playlist. A line can be
dismissed. The plugin asks yt-dlp about the links in the background, one
queue for all of them (title, channel, the videos of a playlist), and the
page follows the progress. A link the plugin recognises for what it is is
**added by the plugin itself** and becomes a numbered preset; only the
choice of a video or a playlist waits for the operator. These lines live
only in the plugin's memory: a restart of the plugin forgets them (a link
still waiting or a choice not made is lost; the presets already added are
on disk). A link is either a **video** or a **playlist**:

- a YouTube link is recognised for what it is (`watch?v=`, `playlist?list=`,
  `shorts/`, `embed/`, `youtu.be/`; any other shape or host of the YouTube
  family is refused, and a link that the YouTube rules refuse never falls
  back to the generic ones). A `watch?v=…&list=…` link makes the operator
  choose: the video alone, or the playlist;
- any other `http` or `https` link is kept as it is (scheme and host
  lowercased, fragment dropped) and yt-dlp decides what it is. A link with
  credentials, a control character or whitespace, or a host that is a
  literal local address is refused at once; a *name* is judged when it
  resolves (see [Never the local network](#never-the-local-network));
- a **live stream** is refused (it never ends): `/live/` links, and anything
  yt-dlp reports as live or upcoming, whether pasted or met in a playlist.

Hosts apart from YouTube are known by `extractor:id` (yt-dlp's own fields);
a YouTube entry keeps its 11-character id and its rebuilt `watch` address. A
playlist's videos are cached in `lists/` and refreshed in the background
when it is played; playback starts from the cache without waiting, and a
failed refresh keeps the old list. Adding a playlist writes its freshly
probed videos to that cache when it is added. Shuffle and repeat are not
supported by this source yet (the order of `files` is private to its
binary).

### Numbers and playlists

A row's `preset` is only its **rank**; the numbers the core sees are derived
from the rows' order (`numbering.rs`, with a TypeScript twin, `numberRanges`
in the page's `ui/src/data.ts`, which must change with it). A video takes
one number. A **playlist takes one number per playable video** (`count`),
so a ten-video playlist is ten numbers on the remote and in the web grid,
and the rows after it shift by ten. The numbers run 1 to 255, the core's
ceiling (a `u8`), and a table holds at most 255 rows, so that every row can
keep at least one number. A playlist that would overrun 255 is **cut
short** so that every later row keeps a number of its own: the earlier rows
win, the cut falls on the playlist. The videos past the cut still play in
sequence and by next and previous; they simply have no number of their own.
A playlist never read yet, or read empty, takes one number so that its row
stays reachable.

**The ranges are live.** Each play of a playlist triggers a background
refresh of its list, and every read of it (that one, or the probe that added
it) updates its `count` through the store: if the playlist grew or lost
videos, the numbers of every later row move with it. A number written down
yesterday may therefore select another video today; the configuration page
shows each row's range ("2–13", or "+N without a number" for the videos
past the cut) so the operator can see what the remote reaches.

### Playback

Playing a preset sends the core a `Play` that carries the path of the
plugin's own yt-dlp (`ytdl_path`, `source` contract 1.3), and **mpv's own
ytdl hook** resolves the address when it reaches it. This is how a playlist
chains, and why the expiry of stream URLs does not matter.

- The **core means to let the hook run a yt-dlp only for a playback that
  asks for it**: mpv is started with every `http(s)` address excluded from
  the hook's fallback, and every other `Play` (radio, CD, files) points the
  hook at a program that does nothing (`/bin/false`), so a radio stream that
  fails should never wake yt-dlp, even after a web-streaming playback. That
  last effect is reasoned from mpv's source, **not measured**: in the
  measurements every non-web load ran `/bin/false`, which the counters could
  not see. What was measured (mpv 0.37 only): `ytdl://` loads reach the
  wrapper 100 times out of 100 with this scheme, against 25 out of 100 with
  the former `ytdl` toggle, and `ytdl://` is not subject to the exclusion.
  Likewise, the http entries of a flat playlist the hook expands during a web
  playback are excluded too, so they do not reach the wrapper and simply
  fail; that has not been tested. The hook
  script itself stays loaded: switching mpv's `ytdl` off and on reloads it
  behind the next load, and on mpv 0.37 that lost three web plays out of
  four that followed another source's play. The path is accepted **only
  when it lies under the announcing plugin's own data directory** (and holds
  no `:`, mpv's list separator for it); anywhere else is refused, not
  followed.
- Every address handed to mpv is written as `ytdl://<address>`, a single
  video and every entry of the `.m3u` alike, so that mpv *always* goes
  through the hook and therefore through the guarded wrapper, instead of
  opening a direct-looking address itself first.
- **About 6.5 s pass before the sound of each video** on the Raspberry Pi 2
  (yt-dlp resolving the address), **between two entries of a playlist too**:
  mpv resolves each entry when it gets there. This is a measured limit, not
  a defect to be fixed here.
- When the hook fails, mpv runs the wrapper a second time (measured on mpv
  0.37), so a failing link costs two runs.
- **A failed playback says why.** mpv resolves through the wrapper, out of
  the plugin's sight, and goes idle when that fails; the core then stops the
  source. So the wrapper records each failed `-J` run it serves for mpv (the
  plugin's own runs are marked and left out) in
  `last-playback-failure.json`: when, the host, a code (`guard_refused`,
  `live_refused`, `no_formats`, `ytdlp_failed`) and yt-dlp's last line. The
  page's yt-dlp card shows the last one ("Last playback failure, …"), with
  yt-dlp's own words under it, and the Stop that follows a failed playback
  carries the same sentence as the source's status, once. In a playlist, an
  entry mpv skipped past is not blamed on the playback.
- While a playlist plays, next and previous are mpv's (`PlayerNext` /
  `PlayerPrev`) and the position comes back through `player_track`; on a
  single video, or when stopped, they move to the adjacent preset as the
  radio does. Next on a playlist's last video moves to the next row rather
  than stopping.
- **The cover is the site's thumbnail**, the very one a download takes
  (`largest_jpg` of the probe), for each video that starts: a preset, or
  each move of mpv in its list. A playlist's videos carry theirs in the
  cached list; a single video's preset keeps none, so its page is probed
  once, in the background, the first time it plays (a list's videos are
  never probed for a picture: a run of the tool at each track, beside mpv's
  own, would load a Pi). **The plugin fetches it**, with the download's own
  function and guard (https, size cap, timeouts, never the local network,
  every redirect judged again), keeps it as `covers/<hash>.jpg` in its data
  directory (500 at most, the oldest go first; played again, nothing is
  fetched) and declares it to the core by **path** (`CoverRef::Path`), in a
  notification sent only if that video still plays. Never as an address:
  the core would then fetch it itself, with a client that judges an
  address's shape but not where its name resolves, and the same thumbnail
  would cross two different guards whether it is downloaded or played.

### yt-dlp, managed by the plugin

This is the one place where the product downloads and runs code that none
of its releases shipped, so it is deliberately strict.

**What is installed.** The `yt-dlp` zipapp of the latest release (the same
file on every architecture) is **extracted** into `yt-dlp/` under the data
directory, then started once so that Python writes its bytecode cache. On
the reference device, measured on yt-dlp 2026.10.26 (Python 3.13.5, armv7l):

| | `--version` | one video's stream address |
|---|---|---|
| the zipapp run as it comes | 9.0 s | 17.7 s |
| the PyInstaller `armv7l` archive | 5.4 s | 10.7 s |
| **the zipapp extracted, bytecode cached** | **1.9 s** | **6.5 to 8.6 s** |

(The first launch compiles: 5.2 s.) The same times were measured inside a
transient unit under the service's own hardening (`User=ritornello`,
`ProtectSystem=strict`, `ProtectHome`, `NoNewPrivileges`,
`RestrictSUIDSGID`). yt-dlp no longer publishes a bare `armv7l` binary, only
that archive, which is why the zipapp is used. A flat playlist of 182 videos
took 21 s.

**The wrapper.** What mpv and the plugin both run is `bin/yt-dlp`, a small
Python script the plugin writes, with `python3 -IS`. It calls `yt_dlp.main`
in its own process (one process, no grandchild, so a kill reaches
everything) with the plugin's `yt-dlp.conf`, and carries the network guard
below.

**The JavaScript runtime is a fallback, never the first attempt.** The
wrapper first runs yt-dlp *without* a runtime and, only if that fails,
runs the same arguments again in the same process with the best runtime the
device offers. Measured on the device, a runtime only costs time today: no
runtime 6.4 to 8.8 s per video; node 22, 26 to 29 s (about 4 times slower);
QuickJS, about 125 s (about 20 times slower); and Debian 13's node 20.19.2 is
below yt-dlp's minimum (node 22) so it is ignored. Without a runtime most of
YouTube still works (yt-dlp warns that extraction without one is
deprecated), **but not every video any more**: measured on the device on
2026-11-04, one video answered "This video is not available" until a JS
challenge was solved, and resolved on the second attempt in 2 min 10 s with
QuickJS, 28.8 s with node 22. Every probe — adding a link, refreshing a
playlist, a download's own — is therefore bounded by `ytdlp::PROBE_DEADLINE`
(300 s), sized for both attempts: the earlier 120 s killed the QuickJS
attempt just before it answered. Playing waits for yt-dlp without a deadline
of its own. The order is the plugin's
own `deno` (**only on x86_64 and aarch64**: deno publishes nothing for 32-bit
ARM), then the plugin's own `node` 22 (**only on armv7**, `arch == "arm"`),
then a system `node` of at least 22, then a system QuickJS (flagged slow),
then none. The page says which, as the fallback's.
deno is not signed by its authors: its zip is checked against the
`.sha256sum` published next to it, which catches a damaged download but not
a compromised release. That is the whole of its trust, and why it is only a
fallback.

**The plugin's own node, on armv7.** Node 22 is the last line nodejs.org
builds for `linux-armv7l` (none since node 24), Debian 13's node 20 is below
yt-dlp's minimum, and QuickJS takes about two minutes where node 22 takes
about 29 s, so on armv7 the plugin installs node 22 itself, at `bin/node`.
It comes before a system node because it is the one the plugin keeps up to
date. The trust chain is node's own release signature:
`https://nodejs.org/dist/latest-v22.x/SHASUMS256.txt.sig` must be a detached
OpenPGP signature of `SHASUMS256.txt` by one of the **29 Node.js release
keys** the plugin embeds (`src/tool/node-release-keys.asc`, the keys of
`nodejs/release-keys`' `keys.list` on 2026-11-04), by its primary key or by a
signing subkey bound to it; the same refusals as yt-dlp's apply (not a
document signature, a broken hash), while yt-dlp's own list is still checked
against yt-dlp's primary key only. That list must name exactly one
`node-v22.X.Y-linux-armv7l.tar.gz`, whose name gives the version; the
tarball (~25 MB) must hash to the listed sum; then **only**
`node-v22.X.Y-linux-armv7l/bin/node` is read out of it, streamed to
`bin/node.new` (at most 256 MiB; a link, another path or any other entry is
never written), and it must answer `v22.X.Y` to `--version` before it is
renamed over `bin/node`. The binary alone is about 108 MB (107 563 500 bytes
for v22.23.4; the whole installation would be 187 MB). Unlike deno, which is
installed once, node is **updated**: at yt-dlp's pace, the signed list's
version is compared, by number, with the one `bin/node` answers, and the
tarball is fetched only when the listed one is **newer**. Never an older
one: a validly signed but old `SHASUMS256.txt` replayed by a mirror or on
the path would otherwise bring back a node with known holes. The floor is
the highest node ever installed, which `settings.toml` records
(`node_highest`, after each install, and learnt from a node found current on
a device installed before the record existed), so deleting `bin/node` brings
no older one back either; the recorded version itself is installed again (a
repair). An older list is refused before the tarball is fetched, reported on
the page (`runtime_rollback`) like any other node failure, and nothing
overrides it: unlike yt-dlp's guard there is no "install anyway", since
`latest-v22.x` only ever moves forward and there is no channel to switch. A
failure (nodejs.org unreachable, a release signed by a releaser whose key a
later plugin version will have to embed, an older list) is reported on the page, is no failure of yt-dlp's update, is not retried
within a day, and leaves the node in place serving. Node 22's maintenance
ends on **2027-04-30**
([release schedule](https://github.com/nodejs/release#release-schedule)):
after that day the page adds that node 22 is no longer maintained and that
the plugin keeps its last release as it is. Nothing is deleted.

**Trust in yt-dlp's release.** The plugin embeds yt-dlp's release
**public key** and nothing is put in place unless the chain holds:
`SHA2-256SUMS.sig` is a detached OpenPGP signature over `SHA2-256SUMS`; that
list names the SHA-256 of the asset; the asset must hash to the sum listed
under its exact name. The signature is checked in Rust (the `pgp` crate): the
device has no `gpgv`. A refusal, or any failed step, leaves the copy in
place untouched; the new one is extracted aside, warmed up, then swapped in
by renames (a crash in the middle is undone at the next start). The key is
`Simon Sawicki (yt-dlp signing key) <contact@grub4k.xyz>`, RSA 4096,
fingerprint **`AC0C BBE6 848D 6A87 3464 AF4E 57CF 6593 3B5A 7581`**. It was
taken from `public.key` at the root of yt-dlp's repository, cross-checked
against keys.openpgp.org (which publishes an address only once its owner
confirmed it), and the fingerprint was **confirmed by the project's owner on
2026-11-03**; a test holds the embedded key to it. A change of key by
yt-dlp therefore needs a release of this plugin.

**Channels.** Stable by default; the page switches to **nightly** and back,
for the days when a site breaks and only the nightly repairs it (both are
signed by the same key). The channel is kept in `settings.toml`. The plugin
checks at start and then at most once a day, in the background, and the page
has two actions: "Check for an update" (it ignores the once-a-day limit and
keeps the rollback protection on) and "Install anyway". **Rollback
protection**: on the channel already installed, a signed release *older*
than the installed one, another build of the same version, or a release
whose version cannot be read, is refused (a signed list can otherwise be
replayed to freeze a device on an old, vulnerable copy), unless the operator
accepts it with "Install anyway". **A channel switch is not refused as a
rollback**, in either direction: the comparison is skipped when the
installed record's channel differs from the channel being installed
(`judge_rollback`; `an_older_release_is_taken_when_the_operator_changed_channel`
installs an older nightly unforced), and so is it when nothing is installed
or the install is not intact. Choosing a channel on the page saves it and
requests an unforced update, which is therefore enough. The swap waits for the
download in progress; a playback or probe that starts during its two renames
can fail once.

**The capabilities panel** shows what the device offers: `python3` and its
version (with the exact `apt` command if it is missing), the JavaScript
runtime found and whether it is slow, and a "Check again" button. Nothing
is suggested for the JavaScript runtime on 32-bit ARM, where none helps.

**Prerequisites.** `python3` is a system prerequisite of this plugin only.
Because the wrapper runs Python with `-I` and `-S` (no `site`, so no
site-packages), TLS is verified against the **system CA store**
(`ca-certificates`), not a bundled one.

### Never the local network

Links of any site are opened, and the addresses reached from them come from
remote data, so one limit is absolute: **the plugin must never reach the
operator's own network** (the router's page, the NAS, the core's own HTTP
port). Three guards, all needed:

1. **Every connection of yt-dlp.** Before `yt_dlp` is imported, the wrapper
   replaces the sockets' `connect`, `connect_ex`, `sendto` and `sendmsg`
   with versions that judge the **effective** address: a name is resolved
   first and the numeric address that resolution gave is the one judged and
   connected to, so redirects, a DNS answer that changes, or a host spelled
   `127.1` all end in a judged connect. A local one is refused with "local
   network refused". Probes, playback resolution and downloads are all one
   Python process, guarded whole; only the JavaScript runtime of the
   fallback (deno, node or QuickJS, when one is used) runs apart, outside
   the guard, and it is handed YouTube's player code, not addresses. The
   interpreter runs `-IS` and
   closes `curl_cffi` by name: libcurl would connect without Python's
   `socket`.
2. **What mpv fetches itself.** When mpv's hook asks for `-J`, the wrapper
   keeps the answer and drops every format (and chosen format, requested
   format, subtitle) whose host resolves to a local address, or does not
   resolve in time (5 s, all hosts at once); a video left with nothing to
   play fails. An entry of a `playlist` or `multi_video` answer, flat or
   full, is dropped when its `url` or its `webpage_url` is: mpv's hook (read
   in its source, 0.37 and 0.40) loads an entry from `webpage_url` when it
   has one, from `url` otherwise, and opens it itself when it holds `://`.
   A bare id is left (mpv turns it into `ytdl://<id>`, back through the
   wrapper, or `https://youtu.be/<id>`). A playlist left with no entry fails
   like a video.
3. **The plugin's own fetch** (the cover thumbnails): https only, no
   credentials, the default port, a resolver that drops local addresses
   (a literal address is judged before connecting, since a literal skips any
   resolver), every redirect judged again and bounded.

**What counts as local** (the same table, `tests/fixtures/local-network.txt`,
holds the Rust and the Python predicate to each other, one line per edge):
`0.0.0.0/8`, `10/8`, `100.64/10` (CGNAT, which Python's `is_private` does
not cover), `127/8`, `169.254/16`, `172.16/12`, `192.168/16`, multicast
`224/4` and reserved `240/4`; for IPv6 `::/96` (unspecified, loopback and
the deprecated IPv4-compatible form), `fc00::/7`, `fe80::/10`, `fec0::/10`,
`ff00::/8`. Three forms that carry an IPv4 are judged on it: an
IPv4-mapped address (`::ffff:`), NAT64 (`64:ff9b::/96`) and 6to4
(`2002::/16`, the IPv4 in bits 16 to 47). The local-use NAT64 block
`64:ff9b:1::/48` is refused whole, because where its IPv4 sits depends on
the operator's prefix length. An address that cannot be parsed is refused.

**Accepted residual risk.** Everything mpv fetches itself is out of the
wrapper's reach. mpv (ffmpeg) resolves the stream's host again, follows HTTP
redirects, and reads m3u/pls playlists and HLS/DASH manifests whose entries,
segments and keys it then fetches: a hostile site, or a DNS answer that
changes between the two resolutions, can make mpv send **any number of GETs,
with any path and query, to hosts of the local network** — enough to
trigger a GET endpoint of a router or a NAS, the way a cross-site request
would. The answers are only ever played as audio: nothing of them is sent
anywhere. The link the plugin hands mpv is not part of it: every address is
written `ytdl://`, so mpv opens none of them itself and goes through the
hook (measured on mpv 0.37). The http entries of a playlist the hook's
answer expands are opened by mpv itself (the core keeps every `http(s)`
address out of the hook's fallback, so they never come back through the
wrapper): their hosts are judged once, by the filter above, and mpv
resolves them again, the same second resolution as a stream's. This was accepted by the project's owner for this release. **A
follow-up is planned**: a guarding proxy, owned by the plugin, through which
mpv would be routed for each load.

### Downloads

Presets are ticked in the list, and the one "Download…" button under it
(greyed out while no share is offered or nothing is ticked) writes the
audio of one stream (whatever audio stream the site offers, opus in webm or
m4a on YouTube) into
a folder of a share, in the format chosen in the dialog:

- **Format.** *As the site gives it* (`-f bestaudio`, no re-encoding);
  **m4a** (`-f bestaudio[ext=m4a]/bestaudio`: the site's own m4a when it has
  one, else the best stream converted to AAC); **mp3** (`-f bestaudio`, then
  converted with LAME at `-q:a 2`). A conversion is **the plugin's own**,
  once the download is complete, on the local file only: the system's ffmpeg
  run as `ffmpeg -nostdin -protocol_whitelist file -i file:<in> -vn -map 0:a:0
  <codec> -n file:<hidden temporary>`, in its own process group, under a
  deadline of an hour, cancelled like a download; the temporary is renamed onto
  `<name>.<ext>` only if that name is still free, and the original is then
  removed. ffmpeg is **optional** (`sudo apt install ffmpeg`, shown in the
  capabilities panel): without it, mp3 is not offered (and refused by the
  plugin if asked), and an m4a asked of a site without one keeps the site's
  format, which the job's row says. The choice is remembered with the folder.
- **Part to keep.** A single video (never a playlist) may be cut: a start
  and an end typed as `h:mm:ss`, `m:ss` or seconds, the seconds with up to
  three decimals (`.` or `,`: `1:30.25`), either left empty for the start or
  the end. The page sends milliseconds (`start_ms`, `end_ms`); ffmpeg
  receives seconds with that fraction (`-ss 90.25`), and the length check
  compares milliseconds. The whole video is downloaded (yt-dlp cuts only
  with the ffmpeg it is denied), then the plugin's ffmpeg keeps the part:
  in the site's format by **copying the stream**
  (`-ss <start> -to <end> -c copy`, as output options, into a hidden
  temporary renamed over the file), so nothing is re-encoded and the cut
  lands on an audio packet, within ~20 ms of the time asked; with a
  conversion, the same options go into it, one pass. Only the containers the
  copy was measured in are cut (webm, m4a, mp3, opus, ogg); another keeps
  its whole file and says so. A cut needs ffmpeg: without it the fields are
  disabled, the plugin refuses a cut it is sent, and a job whose machine
  lost ffmpeg since fails the preset **before** downloading. A start at or
  past the video's known duration fails the same way (ffmpeg would write an
  empty file without a word). A cut that fails keeps the whole file. The
  cut is not remembered: each download starts whole.
- **What a row says.** Besides its state (`processing` while ffmpeg runs, to
  convert or to cut), a
  video says when it went otherwise than asked: a file of that name was
  already there (left as it was, nothing converted), ffmpeg is missing, the
  converted name is taken, the conversion failed (ffmpeg's last line; the
  original is kept), the cut failed (the whole file is kept), the cover went
  beside the file, or a picture of that name was already there.

- **Where.** Only an SMB root of the `files` plugin that is declared
  *writable* **and** is mounted `rw` right now (read from `/proc/mounts`) is
  offered; a local root never is, since the service writes only under
  `/etc/ritornello` and `/mnt/ritornello`. The plugin reads the roots through
  `ritornello-files-mount` **as a library** (the same grammar and the same
  reading of `/proc/mounts`) from `media-roots.toml` of the `files` plugin's
  data directory; it never runs the helper. With no such share, the button is
  disabled and the page says to declare one in Files. The page then browses
  the share's sub-folders and can create one; the last choice is
  remembered.
- **Confinement.** The folder is resolved under the folder `files` itself
  shows (the root's base directory, not the whole share), components
  without `..`, `/`, `\` or NUL, and the canonical path (symbolic links
  followed) must stay under it. Between resolving and writing minutes later,
  a folder swapped for a symlink would be followed: accepted, since whoever
  can do that is the operator's own NAS writer.
- **`$` is refused in every folder name** (and not offered when browsing).
  yt-dlp runs `expandvars` on the whole output template: `$HOME` and `${PATH}`
  were measured expanded and `$$` is no escape, so a folder holding a `$`
  would be written somewhere other than the folder that was checked.
- **Names are the plugin's.** yt-dlp is handed a finished path, not a
  template to fill from remote data: a title is turned into a name that
  cannot leave its folder (at most 120 bytes, no `/`, `\`, `$`, nor what a
  Windows share refuses) and `%` is doubled. A
  playlist goes into a sub-folder of its name, tracks numbered
  (`01 - Title.ext`; three digits above 99). The dialog shows, for each
  preset, the name it will get (a video's file, without its extension; a
  playlist's folder), computed by the plugin from the preset (its
  title, else its id; no network), and the operator may change it: what is
  typed goes through the same cleaning, and one that cleans to nothing
  leaves the default. The extension is the format's, never typed. **Nothing
  is overwritten**: yt-dlp leaves a file already there alone (and the row
  says so), a conversion and a cover never write over an existing name.
- **Only yt-dlp's native downloader runs** (`--downloader native`,
  `--hls-prefer-native`), so every byte goes through the guard of the
  wrapper, which sees the sockets of its own process and of nothing it would
  start; and `--ffmpeg-location` points below `/dev/null`, so even the native
  HLS downloader, which would hand an AES-128 stream to ffmpeg when it finds
  one, cannot. **yt-dlp never finds ffmpeg**, whatever the format chosen and
  even when the system has one (the owner's decision): no conversion, no
  embedded metadata, no thumbnail asked of yt-dlp. A stream that cannot be
  had that way fails rather than downloading outside the guard. ffmpeg only
  ever runs as the plugin's own conversion of a finished local file (above).
- **The cover.** The plugin picks a `jpg` from the thumbnails the probe
  listed and fetches it itself through the guard (timeouts, a size cap, no
  redirect to anywhere local). A square one of at least 300 pixels beats
  any larger frame: the probe asks yt-dlp for YouTube's `web_music` player
  client besides its default ones (`--extractor-args
  youtube:player_client=default,web_music`), which adds, for a track made
  from an album, the album art itself (`yt3.googleusercontent.com`, up to
  544 pixels, a jpeg as its `-rj` asks) where the default clients only
  centre it in a 16:9 frame on a flat colour. That client costs one more
  request for a single video and nothing for a flat list (no player is
  asked), and a yt-dlp that has dropped it only warns; a list's entries
  therefore keep their 16:9 frames. A playlist's own picture is written as `cover.jpg` in its
  folder (an album's is square). The dialog offers a playlist a third
  choice, **the folder's picture alone**: its tracks then get none of their
  own and all show that `cover.jpg` (a single video downloaded in the same
  job, which has no folder of its own, gets its picture beside it).
  Otherwise each track's — a single video's, and each video's of a playlist,
  from its own entry's thumbnails — is **the track's own**, never the
  folder's (a `cover.jpg` beside one video became the cover of every other
  track of the folder; and a playlist's tracks once had no picture of their
  own at all, whatever was chosen): as chosen in the dialog, either **inside the file**, written with
  `lofty` (m4a `covr`, mp3 ID3v2 APIC, opus and ogg METADATA_BLOCK_PICTURE;
  a webm, YouTube's usual original, takes none, and the picture then goes
  beside it, which the row says), or **beside it** as `<name>.jpg`, which
  `files` reads as that track's cover (see [the cover
  chain](#the-cover-chain)), never over an existing picture. No jpg
  offered, or a failed fetch, is never a failure of the download. The
  format is read from the bytes, never from the address: YouTube answers a
  webp or a png to addresses ending in `.jpg`. Such a picture is kept as it
  is, never re-encoded, and `cover.jpg` or `<name>.jpg` above then ends in
  `.png` or `.webp`. One exception: a webp to put **inside an m4a**, which has
  no code for that format, goes in as a jpeg. When the largest one is missing (an album's 1200-pixel
  one answers 404), the next sizes are tried, then the first video's.
- **What the page shows of a job.** How many tracks it holds, before it starts
  too: the presets whose turn has not come are listed by title, a playlist
  with the count last read. While it runs, how many tracks are over and the
  whole job's percentage, with a bar. Past eight tracks it starts folded, the
  track in progress alone staying in sight.
- **Jobs.** One at a time, one video at a time so one failure never stops a
  playlist; progress read from `--newline --progress-template`; cancellable;
  the last twenty are kept in `jobs.json`, and the page's "Clear finished"
  (`clear_jobs`) forgets every job that is over, never one queued or
  running. The share is resolved when the job
  *starts*, and judged again (declared, mounted `rw`, the folder confined)
  after each video that fails: if it no longer holds, that video says why in
  the share's words, the rest of its playlist is skipped with that reason,
  the presets after it are not tried, and the job is **failed** with the
  share's message, rather than resolving every remaining video only to fail
  its write. **A full share stops the job the same way**: under 10 MiB free,
  judged before each video and after each failure, the quota of the account the
  share is mounted with included (a NAS reports it as the free space).
  A video YouTube refuses for now ("Requested format is not available", "Sign
  in to confirm you're not a bot": measured, the same video goes through a
  minute later) is tried twice more, after 5 then 20 s. What a failed video
  left (`.part`, `info.json`) is removed. A list started again does not
  download a track already there in the converted format asked.
  A share never blocks the plugin (every filesystem call on a
  share has a deadline).
  A job names each preset by its number **and its link**, and keeps its own
  copy of those entries: moving, renaming or removing a preset while the job
  runs changes neither what it downloads nor the names it chose. A pair that
  no longer matches the list when the job is asked for is refused as stale.
  Nothing is left to do afterwards: `files` sees the new files by browsing.

Downloading may be against a site's terms of service (YouTube's, notably);
this is the owner's decision, for private use.

### The page

Served by the core like the other plugins' pages. It holds: the preset list
(an Add button that opens the dialog, the lines of links being read, reorder,
rename and remove, all saved at once); right under it the list
of jobs, where a download started from the presets is followed; the
**capabilities** panel and the yt-dlp panel (version, channel, "Check for an
update", "Install anyway", the last failure); and the download dialog, in
two steps: **where** (share, then one framed browser of its folders, with
the folder to create at its foot, which the dialog enters once the plugin
has made it), then **how**, the destination still shown with a way back
(format; where each track's cover goes; the names). **No admin operation waits for yt-dlp, the
network, a share or a job**: the admin protocol gives `GetData` 5 seconds and
`SetData` 30, so every slow thing is started, a progress record is kept, and
the page polls it.

### Its data directory

`/var/lib/ritornello/plugins/web-streaming/`; the plugin writes nothing else
(`no_plugin_spells_a_data_path_of_its_own` holds it).

| File | Content |
|---|---|
| `entries.toml` | the presets |
| `state.json` | the armed preset |
| `settings.toml` | the yt-dlp channel, the last check, what is installed; the highest own node ever installed (armv7); the last download folder |
| `lists/<key>.json` | the cached videos of each playlist |
| `playlist.m3u` | the list handed to mpv, never shown |
| `jobs.json` | the last twenty downloads |
| `yt-dlp/` | the extracted zipapp and its bytecode cache |
| `yt-dlp.new/`, `yt-dlp.old/` | transient: the copy being installed, and the one being replaced, during an update (a crash in between is undone at the next start) |
| `bin/yt-dlp` | the wrapper |
| `bin/deno` | the plugin's own deno, on x86_64 and aarch64 only |
| `bin/node` | the plugin's own node 22, on armv7 only (`bin/node.new` while a new one is checked) |
| `yt-dlp.conf` | what the wrapper hands yt-dlp |
| `cache/` | yt-dlp's cache |

## Now-playing metadata (the `metadata` kind)

A `metadata` plugin enriches what the active Source is playing **without
the Source knowing**. The core tells it what is playing, it answers with
what it knows about it.

**The current track is a partial state, completed by layers rather than
overwritten by them.** `NowPlaying` carries `known` — what is already
known of the track (artist, title, album, duration, release year, plus two
booleans saying whether a cover and lyrics are already held, and the
duration the player measured on a file, see [the lyrics
chain](#the-lyrics-chain)) — so a contributor can see what is
missing and either fill it in or abstain, instead of blindly declaring
everything it knows and letting the freshest answer win. Three layers
feed it, from least informed to most:

1. **What the stream announces itself.** The core watches mpv's
   `metadata` property and reads the ICY header (`icy-title`), displayed
   **raw**, without splitting on `" - "`: the convention exists but is not
   guaranteed — OUI FM's webradios actually emit `Title - ARTIST`, in the
   reverse of the usual order. This layer works without any plugin, and
   without the Source having to declare anything.
2. **What the file itself carries.** From that very same `metadata`
   property, the core also reads a played file's tags — `title`, `artist`,
   `album`, `date`. FFmpeg normalises the keys, so ID3 (mp3), Vorbis
   comments (flac, ogg, opus), iTunes atoms (m4a) and RIFF INFO (wav) all
   surface under those four names; `date` yields the release year — read
   from the string's **leading digits**, four of them being a year and
   eight a compact `YYYYMMDD` whose first four are kept, any other length
   being discarded (which is what keeps a five-digit number from becoming
   a plausible-looking year). Shown with origin `tags`. Like ICY, this layer
   works **without any plugin** and serves *any* Source that plays a
   tagged file — nothing has to be declared for it.

   Two rules are worth knowing. The core picks **four named keys** rather
   than absorbing the object: an m4a also carries container keys
   (`major_brand`, `handler_name`) that have no place on a screen. And the
   layer stays silent as soon as **any `icy-*` key is present**: some
   stations fill in a `title` holding their own name next to an
   `icy-title` carrying the actual track, so preferring the former would
   replace the song by the station name. Stream and file tags therefore
   never coexist.
3. **What a `metadata` plugin has learned**, if it matches what is
   playing — and, since `known` travels alongside the identity, if
   there is anything left worth answering at all.

**Each contributor declares its own intention: overwrite, or merely
complete.** `Enrichment` carries `fill_only`, whose default is `false` —
"overwrites". That default is exactly what preserves the rule this
project has always had: **a plugin still outranks ICY and file tags in
all circumstances**, as long as the station does not change, because
overwriting is the default and a plugin is the last layer to speak. What
used to be stated as a rule in its own right is now a *consequence* of
that default — and a deliberately chosen one, since it is what let the
four metadata plugins bundled at the time keep exactly the precedence they
had without a single line of theirs changing (`musicbrainz` declares
`fill_only` only on the path where it does not already know what is
playing — see [the cover chain](#the-cover-chain) below — and `lrclib-lyrics`,
added since, declares it on every answer: it only ever completes, see [the
lyrics chain](#the-lyrics-chain)). The reason a
plugin outranks tags too is the same one that puts it on top at all — a
plugin fetches what the file cannot say (an online database, a separate
feed), so letting the file overrule it would discard the more informed
answer. These streams' ICY is of lesser quality — reversed order (`Title
- ARTIST`), sometimes just the station name as filler — and letting it
take over on every track made the display change shape twice per track.

**The first contributor that overwrites supplies its whole block, holes
included; a `fill_only` contributor only fills whatever field stayed
empty.** There is deliberately no field-by-field composition between two
contributors that both overwrite: mixing one's artist with another's
album would put two different readings of the same stream on screen at
once and display a track that does not exist. A `fill_only` contributor
never runs that risk in the first place — it only ever writes into a
field nobody has touched yet.

Accepted trade-off: on a track change, the previous title stays displayed
until the plugin sends its frame — short in practice, both coming from
the station's same automation, but lasting if the plugin stops
responding. Changing station, on the other hand, wipes the slate clean:
the identity changes, and ICY takes over until the plugin's first answer.

With no `metadata` plugin declared, there is therefore no enrichment —
this is by design, not a regression. **Playback is never affected** by a
`metadata` plugin, and its failure is silent on screen. A plugin whose
process dies is marked unavailable on the config page; however, a plugin
that starts but never serves its socket stays shown there as connected
(same behavior as the `input` kind, whose connection is not awaited at
startup).

**Declaration order still matters, but only to break a tie**, and this
remains the only kind for which it matters at all: between two plugins
that both *overwrite* the same track, the first one declared in
`plugins.toml` wins, and a plugin declared lower down never overwrites
it. The chosen criterion is predictability for whoever is debugging:
"first to arrive" would depend on network latency, so the same
installation would display different things from one boot to the next.
A `fill_only` plugin is never party to that tie: it only ever writes into
a field an overwriting plugin left empty, whatever its own position in
the file.

**A Source can declare metadata too, on its own channel, without becoming
a `metadata` plugin.** The channel already exists: `SourceMessage`
accepts `id: None` as a spontaneous notification, and `SourcePlugin`
already has `poll_notification` for it — the same mechanism the radio
plugin uses above to announce a fresh `preset_count` outside the
request/response cycle of `Play`. A Source's own declaration reaches
`known` the same way, which matters whenever finding it takes time: see
[the cover chain](#the-cover-chain) below for how `files` uses exactly
this to announce a `folder.jpg` without making playback wait on an SMB
`readdir`.

**A Source can also ask to be played.** A spontaneous notification may carry
`play_request`, an optional field with three values: `if_active` (play, but
only if this source is already the active one), `switch` (make it the active
source and play; nothing is done to a device in standby) and
`wake_and_switch` (the same, leaving standby first). It is **honoured in
spontaneous notifications only** and ignored in a correlated reply, and it is
a request: the core decides, and a source that is unknown, switched off or
being torn down is ignored. The core answers by sending the source an
ordinary `Play`, never `Activate`. The cd plugin uses it for its insertion
setting.

**A Source can arm what Play would start.** Stopping used to empty the
screen, whatever the source. A source that knows what a Play would start while
nothing plays (`source` contract 1.2) says so beside `identity: Nothing`, in
`SourceMessage::armed`: an `Armed { identity, media_path }`, where `identity`
is the very value the source will declare as playing when Play starts it (the
core compares them, so an armed track that then plays is not a change), and
`media_path` is, for a source of files, the absolute local path the core reads
the tags, lyrics and embedded cover from while nothing plays — the same read as
for a playing file's `SourceMessage::media_path`, kept when Play starts the
same identity from the same file (the SDK builders are
`SourceOutcome::armed`, `SourceOutcome::armed_file_at` and `Notification::armed`
beside them). The core keeps that track's title, artist and cover on screen
until the source clears it (`Nothing` without `armed`) or Play starts it. **A
source that never arms keeps the old behaviour with no change at all**: the
SDK's default `stop()` still answers `plays_nothing()`, so a third-party source
written before 1.2 whose `stop()` declares `Nothing` (that default, or an
override that says the same) empties the screen on Stop exactly as it did, and
a core older than 1.2 reads an armed frame as a plain `Nothing`. Between the
Stop and the source's answer the stopped track stays up, armed; a source that
does not answer at all (the request times out, the plugin is dead) cannot
confirm it, and the core then clears the screen itself. Stopping a live stream
keeps only its identity: the song that was on air, and everything the plugins
said about it, goes at once. The bundled sources
that arm are `files`, `radio` and `cd`; what each does is described in
[interface.md](interface.md#what-stop-leaves-on-screen).

**Updating an existing installation.** `ritornello-install` installs the
new binaries and appends the missing `metadata` plugin entries to an
existing `/etc/ritornello/plugins.toml` (see [Declaring the
plugins](#declaring-the-plugins)), so a device already in service keeps
its CD track titles — which the cd plugin used to provide itself before
this version — and gains the Radio France ones. They are appended at the
end, hence last to break a tie should one ever arise; since the three
answer for disjoint content, that costs nothing. Reorder the blocks by
hand if you add a plugin that overlaps one of them.

`nrj-metas` is exactly such a plugin: it must be declared **before**
`musicbrainz` (see its own README), but an appended block always lands at
the end of the file, after `musicbrainz`. On a device already in service,
move it above `musicbrainz` by hand once the deployment has completed it.

A `plugins.toml` completed by an older version of the script, which only
ever provisioned the file, is brought up to date by the next deployment
without anything being lost: the entries already there are not touched.

### The five bundled plugins

- `ritornello-plugin-musicbrainz` recognizes a disc through MusicBrainz.
  This is the code that used to live in `ritornello-plugin-cd`, where a
  multi-second network call shared the process that had to answer track
  commands. The release year it reports is the **album's first release**
  (`release-group.first-release-date`), the recognized pressing's own
  `date` serving only as a fallback: measured, a 1987 pressing of a 1959
  record carries `date: "1987"`, and it is the record's year a listener is
  after. The lookup already asks for `release-groups` — the same block that
  resolves an album-level cover — so this costs no extra request. It also splits a radio's single metadata string into artist and
  title, learning each station's format — see [Splitting the ICY
  string](#splitting-the-icy-string) below, which is where its own
  `state.json` (see [Where a plugin keeps its
  data](#where-a-plugin-keeps-its-data)) and its admin page are described.
- `ritornello-plugin-ouifm-metas` reads the metadata feed of OUI FM's
  webradios. **Nothing to configure**: the table of 21 streams is
  embedded in the binary (`src/webradios.toml`), taken from the site's
  source of truth — the `apidata` JavaScript variable of its player page,
  where each stream carries its stream identifier and its metadata
  identifier. `scripts/fetch-webradios.mjs` regenerates it from that same
  source (with `--verifier`, it reports a drift without writing
  anything).

  Recognition is based on a **fragment of the URL**, not the whole URL:
  the one OUI FM serves carries a signed token and a format parameter
  that vary, while the stream identifier is stable. **Both URL forms** of
  a given webradio are recognized: the `streams.lesindesradios.fr` one
  and the historical Icecast mount (`ouifm3.ice.infomaniak.ch/ouifm3.mp3`)
  — the latter is the form met in practice, long published, hence
  referenced by directories and copied around by users.

  The position in the track is the time since the plugin saw it start on
  the feed, so the first track heard after reaching a station has a
  duration but no bar: its start was not witnessed. That includes **Play
  after Stop on the same station**: stopped, the plugin is shown nothing
  playing (it does not opt in to armed tracks) and closes the feed, so
  whatever started meanwhile is unknown. Measured on 2026-10-11 against
  the live feed: title and duration back 0.3 s after Play, the bar with
  the next track; FIP, whose plugin reads each track's start from Radio
  France, had its bar back in 1.3 s.

  The optional `ouifm-metas.toml` file, in the plugin's own data directory
  (example in `deploy/`), is there for the day OUI FM changes something:
  its entries are consulted **before** the embedded table, which allows
  fixing a mapping gone stale or adding one, without recompiling.
- `ritornello-plugin-radiofrance-metas` reads the *live* endpoint of Radio
  France's stations. **Nothing to configure**: the table of the 74 stations
  is embedded in the binary (`src/stations.toml`) — the six national brands,
  FIP's 12 webradios, France Musique's 11, and the 45 `ici` (ex-France Bleu)
  local stations.

  This is the plugin with the strongest case of the station plugins: Radio France's
  streams carry **no ICY metadata at all** — no `icy-metaint` header, not even
  filler text — so without it a Radio France station on the device shows
  nothing. The endpoint states itself when to be called again
  (`delayToRefresh`), so the polling rate is the server's own, not ours.

  The last segment of the live URL is not the station but a **rendering
  profile**, and the wrong one makes the plugin silent: measured on Mouv' at
  one instant, `webrf_fip_player` answered `Le direct / Mouv'` — the station's
  baseline — while `webrf_mouv_player` answered `La Playlist / SOOLKING - Bye
  Bye (feat. TAYC)`, which was what actually aired. Each station therefore
  carries its profile in the table. Two are in use: one returns the **song**
  (title and artist already separated, and the time window is the song's, hence
  a duration), the other the **programme** (its name, plus what is playing
  inside it as a single `ARTIST - Title` string, and no duration — the window
  is the programme's, an hour on Mouv'). `position_s` follows the exact same
  filter as `duration_s`, computed from that same `startTime` when it is a
  song and left out when it is a programme (see the general `metadata`
  contract above) — the programme's own hour-long window would make for a
  position as meaningless as its duration. Outside music the second one carries
  the programme and its detail, and they are displayed too: there is no ICY to
  fall back on, so the alternative is a blank line.

  The **album** comes from a third place, the station's schedule, where the
  current song is matched by its identifier. It is fetched **once per track**,
  never per refresh, and it is best-effort: that schedule is frequently one
  track behind, so the album comes and goes on the same station — observed
  present on FIP, most of its webradios, France Musique's, Mouv' and France
  Inter, absent on the local ones. When it is missing the enrichment goes out
  without it, and after five consecutive tracks without an album the plugin
  stops asking that station's schedule rather than doubling its requests to a
  third party for nothing. It fills `morceau.album`, which a display is free to
  show — the bundled console gives it its own line when the source names no
  preset.

  Recognition is based on the **mount** of the stream, matched as a *token* of
  the URL (bordered by non-alphanumeric characters), not as a raw substring:
  `fip` is a prefix of `fipgroove` and `francemusique` of
  `francemusiquebaroque`, so a plain substring search would have made the first
  entry capture the others and display the wrong station's titles, with no sign
  of error. The token rule allows a single entry per station covering every
  form the same station is served under: `icecast.radiofrance.fr`, the
  historical `direct.fipradio.fr/live/` name — the one directories reference —
  and the `stream.radiofrance.fr` HLS playlist, whatever the quality suffix.

  The table's provenance is Radio France's own: the Open API documentation
  publishes, in a single object per station, both the `liveStream` (hence the
  mount) and the `playerUrl` carrying `id_station=<n>`. That covers 61 of the
  74; the remaining 13 (France Musique's webradios, FIP Sacré français, FIP
  Cultes) come from the site's own webradio cards, where the brand slug and the
  identifier sit on the same card, and each of their mounts is verified against
  the Icecast server at every run. `scripts/fetch-stations.mjs` regenerates the
  file from those sources (with `--verifier`, it reports a drift without
  writing anything).

  The optional `radiofrance-metas.toml` file, in the plugin's own data
  directory (example in `deploy/`), works exactly like OUI FM's: consulted
  **before** the embedded table, to fix an entry gone stale or add one
  without recompiling.

  The plugin's own
  [README](../crates/ritornello-plugin-radiofrance-metas/README.md) lists every
  station covered — mount, identifier and profile — along with what is
  deliberately left out and why. Its table is regenerated by the same script,
  so it cannot drift from the embedded one.
- `ritornello-plugin-nrj-metas` reads the on-air endpoint of the NRJ
  group's four brand sites. **Nothing to configure**: the table of the
  group's 365 stations is embedded in the binary (`src/stations.toml`) —
  191 on nrj.fr, 92 on nostalgie.fr, 57 on cheriefm.fr, 25 on
  rireetchansons.fr. No station is listed under two brands, and a host
  only serves its own stations, so the table keeps the brand next to each
  station's identifier.

  The group's own ICY is worse than useless: it carries an internal cart
  code duplicated on both sides of the separator (`DD25-19 - DD25-19` on
  Rire & Chansons, `5612 - 5612` on NRJ). There is nothing to split, and
  it *looks* like an ordinary artist/title pair, so left alone it would be
  displayed as one. Each brand site's own on-air endpoint, queried per
  station, answers with artist and title already separated — but
  `cheriefm.fr` refuses the request outright without a full browser
  `User-Agent`, measured, which is why the plugin (and the script that
  regenerates its table) send one.

  The endpoint's own deadline runs 40 to 70 seconds late, measured, so the
  plugin does not poll on it: the rhythm is driven by the ICY cart code
  the core already hands it, measured to change up to 33 seconds ahead of
  the endpoint catching up, with the announced deadline kept only as a
  safety net. A 30-second advert plays on connection, invisible to every
  `metadata` plugin (the core discards a blank `StreamTitle` as noise rather
  than reporting it), which is why the first query fires on recognizing the
  station rather than waiting for a change of code that a blank ICY can
  never produce.

  The optional `nrj-metas.toml` file, in the plugin's own data directory
  (example in `deploy/`), works exactly like the other two: consulted
  **before** the embedded table, to fix an entry gone stale or add one
  without recompiling.

  The plugin's own
  [README](../crates/ritornello-plugin-nrj-metas/README.md) details the
  measured timings, the filler and wallpaper-cover rules, and why
  `musicbrainz`'s own ICY probe needs no special case for these stations.
- `ritornello-plugin-lrclib-lyrics` finds the lyrics of what is playing on
  [LRCLIB](https://lrclib.net), a free and open lyrics database, synced
  (timestamped) when it has them. **It only completes**: every answer is
  `fill_only`, and it does not even ask when the core says lyrics are already
  held (`Known::lyrics`) — a `.lrc` beside the file, or words in its tags,
  always win (see [the lyrics chain](#the-lyrics-chain)). Its place in
  `plugins.toml` is therefore readability, not priority: after the plugins
  that name the song, since it needs an artist **and** a title to search — a
  lone title matches anything. It does not opt in to armed tracks.

  What sets a search off is a **new song** — the playing identity with its
  artist and title, folded the way matching folds them — and not a new
  `NowPlaying`: the core sends one whenever `known` grows, and a measured
  duration or a cover arriving for the same song is no reason to ask LRCLIB
  again. One request at a time, as LRCLIB asks of its clients.

  **The duration is the only thing that tells two versions apart.** Measured
  on 2026-11-02, a search for "Get Lucky" returns twenty records with the
  same artist and title, from 193 s to 370 s, and lyrics of the wrong version
  drift off the music within a verse. A record is kept only within 3 s of the
  track's length (LRCLIB itself tolerates about ±2 s on `/api/get`: 369 s
  asked, 367 s answered), nearest first, then synced over plain, then the
  same album. For a file the length is the one mpv measured
  (`Known::measured_duration_s`), which the core fills on its next tick after
  a track change — so a `files` or `cd` track that declares no duration of
  its own waits **up to three seconds** for it before being searched without
  one, rather than let LRCLIB pick any version and cache that guess. The wait
  is decided on the source's **name** (`MEASURED_SOURCES`: `files` and `cd`):
  a third-party source of files should declare `duration_s` itself, or its
  tracks are searched at once, without a duration. With a duration it asks
  `/api/get` first, then `/api/search`; without one, `/api/search` alone. A
  record `/api/get` hands back for another artist (it matches loosely) is
  checked like any other, and the search is asked before concluding there is
  nothing. Names are sent as the track carries them; when that ends in an
  absence and they hold what matching folds away ("Daft Punk feat. Pharrell
  Williams", "Get Lucky (Radio Edit)"), one more search goes out under the
  names without it, before concluding.

  **A song LRCLIB does not have answers 503.** Measured on 2026-11-02: an
  unknown track gets `ServerOverloaded`, every time, on `/api/get` and
  `/api/search` alike, and `/api/get-cached` answers 404 even for a known
  one, so it is of no use. An absence therefore cannot be told from an
  outage, and the plugin treats every 503 — every unanswered request, in
  fact: rate limit, timeout, unreachable, unreadable, or a body past 2 MiB —
  as an outage: **nothing is emitted and nothing is cached**, the same song
  is not asked about again for at least ten minutes (a song's length, so one
  listening asks once) — longer when the server's `Retry-After` asks for
  longer, capped at an hour — and no request at all goes out until the server's
  `Retry-After` has passed — 60 s when it gives none, capped at an hour. That
  spacing is in memory only: a restart is a legitimate reason to ask again.
  A song LRCLIB answered about with nothing that fits, or as instrumental, is
  `searched` (it shows as "searched and found nothing" in the provenance
  dialog, see [interface.md](interface.md#where-the-metadata-comes-from)).

  **What it found is kept on disk**, in `cache/` under its data directory
  (see [Where a plugin keeps its data](#where-a-plugin-keeps-its-data)):
  one JSON file per song, named by a hash of its key — artist and title
  folded, and the duration, since two versions of a song are two entries;
  the album is not part of it. Lyrics found never expire (published lyrics do
  not change); an absence holds 30 days (LRCLIB grows); an outage is never
  kept, since remembered as an absence it would hide lyrics for a month. The
  directory is capped at 20 MiB, least recently used first out — a few
  thousand songs, small next to an SD card. Its admin page shows the
  cache's size, how many songs it holds with and without lyrics, a button to
  empty it, and credits LRCLIB.

### Splitting the ICY string

A radio announces what is playing in a single text field: Shoutcast/Icecast's
`StreamTitle`. In practice `Artist - Title`, sometimes `Title - ARTIST` (OUI FM
does this), and often nothing usable at all — a station name during ads, a show
name on talk radio, an empty string. The core deliberately does **not** split
it: splitting is guessing, and a guess you display is a lie.

This plugin can do better because it can **check**. It forms a hypothesis, tests
it against MusicBrainz, and stays silent when it does not hold. That is not a
reversal of the core's decision but a respect for its reason.

**The format is a property of the station, not of the track.** A station that
emits `Title - ARTIST` will do it for every track it plays, so the plugin probes
once per station, keeps the winning pattern, and afterwards splits **locally** —
no network call is needed to separate artist from title once the pattern is
known. Only the cover still costs a request, and that request doubles as the
ongoing check.

The key is the stream's absolute URL, which the protocol already carries: a
radio declares its identity as `{"kind":"stream","url":"…"}`, and the plugin
receives it in every frame. Not the preset number — those are per-source,
remappable, and the same station can sit at two of them.

To see the raw string at all, the plugin needs `Known::stream_title`, which
carries what the stream itself announced, unsplit and unarbitrated. It is not a
duplicate of `title`: `title` is the outcome of arbitration between
contributors, and once this plugin has overwritten it, `title` is the plugin's
own output. A radio's identity does not change between tracks, so the core's
staleness guard expires nothing and a new `StreamTitle` does not clear
enrichments — without the raw field, the plugin would split exactly once per
session and then go blind.

**What is remembered**, one entry per probed station, in its own
`state.json` (see [Where a plugin keeps its
data](#where-a-plugin-keeps-its-data), written atomically): the pattern — a
separator and an order, or "do not split" —
its origin (standard confirmed, learned deviation, or manual), the last time it
was used, and how many titles it has split. That count is not decoration: a
pattern with two hundred hits and one with a single hit do not deserve the same
trust when you decide which to delete.

Stations that follow the standard format get an entry too, rather than being
represented by its absence. Absence would conflate "never probed" with "checked,
and it conforms", and an explicit entry is needed for "do not split" anyway —
otherwise a talk station would be re-probed on every title, forever. The
"exceptions only" view is a filter on the admin page, not a hole in the file.

**How a candidate is accepted.** The raw string is cleaned first (anything after
a `|`, a trailing bracketed group, repeated spaces) — before splitting, because a
station that appends its own name would otherwise fail every candidate and be
filed as "do not split", which is permanent. Candidates are then derived from
the separators actually present, both orders, capped at four. Each is checked by
a recording search, and accepted only if the score clears a threshold **and** the
returned title equals the candidate's after normalization. That second condition
carries the weight: the search almost always returns something plausible, so a
score alone would accept anything. Among accepted candidates the **best** score
wins, not the first — the reversed order of a real pair often also clears the
threshold, with a lower score, and comparing them is exactly what tells the two
apart.

**When a pattern is revisited.** Three *consecutive* validation failures, not
one. A track MusicBrainz does not know is a perfectly legitimate failure on a
correct pattern; re-probing on the first would probe on every obscure title and
could replace a good pattern with a lucky one. A station filed as "do not split"
is never re-probed automatically — deleting its entry from the admin page is the
intended remedy, and that is what the delete button is for. A manual pattern is
never overwritten by re-learning.

Launching a re-probe **consumes** the counter, so a re-probe buys three more
tracks rather than arming itself permanently. Without that, a station that never
validates — a stream in mojibake, say — would re-probe on *every* title for the
life of the process, and the limit described just above would become a
guaranteed request storm.

**And a failed validation still says something.** The plugin does not go silent:
going silent would leave the *previous* track's answer winning the arbitration,
since a radio's identity does not change from one track to the next, and the
screen would announce the artist, title and cover of the track before for the
whole duration of the next one. So on a failure it emits what it still knows:
the locally split pair when the pattern applies — MusicBrainz not knowing a
track says nothing against a split already confirmed on that station — without a
cover, for want of a release to cite; or, when the pattern no longer applies, the
cleaned announced string as the title and no artist at all, which claims no split
and shows only what the stream says, stripped of its own advertising.

**Where it must be declared.** After the station-specific `metadata` plugins.
`metadata` plugins are arbitrated by declaration order and the winner's block is
taken whole, so a `musicbrainz` declared before `ouifm-metas` would win on the
very stations that plugin knows better. This matters more on the ICY path than
elsewhere, because that path **overwrites** (it has validated its guess) where
the cover path merely fills in. `deploy/plugins.example.toml` says so on the
spot.

**Its admin page** lists the stored patterns, filtered to the exceptions by
default, and lets you delete one, clear them all, or set a pattern by hand. The
edit field is a closed set — a separator, an order, or "do not split" — and
deliberately not a regular expression: a free-form pattern would make you debug
regexes, and a bad one would break every title on that station. A hand-set
pattern is persisted and marked manual, so re-learning leaves it alone.

One known limit. Mojibake — a station emitting latin-1 where UTF-8 is assumed,
or the reverse — never validates, and looks like a bad split when the split was
right; the log names it separately so the search is not led astray, but nothing
repairs it.

A limit that **used to** apply here no longer does: a `metadata` plugin never
receives a language notification (no plugin ever does, since the language-packs
chantier's task 11 — see `docs/interface.md`'s "Language" section), but this
page's resolution moved entirely to the core: it resolves this plugin's
announced catalog against the registry on every request the page makes, so a
language change is reflected immediately, without a restart.

### The cover chain

Six contributors can resolve a cover, and the order among them is not a
list of priorities written anywhere — it falls out of the layers and
intentions described above.

1. **`files`** — the track's own picture (`<track>.jpg`, `.jpeg`,
   `.png` or `.webp` beside it: what the web-streaming plugin writes beside a single
   video), else a `folder.jpg` (or one of its aliases) sitting in the
   file's own directory, announced as a `CoverRef::Path` **on the
   Source's own channel** (see above): `files` stays a plain Source, and
   sends this as a notification once its directory listing has resolved,
   rather than as part of its answer to `Play` — resolving a folder can
   mean a `readdir` on an SMB share, and playback must not wait on it.
2. **The core** — a cover embedded in the file itself, read with
   `lofty` from the file the Source declares with the identity
   (`media_path`; the core never reads the identity for this: it has
   made a principle of never interpreting it). The core **completes**
   here rather than overwrites, which is what gives the folder image its
   precedence without inverting any convention: the embedded picture is
   only taken while the slot is still empty.
3. **`radiofrance-metas`** — the station's own image for the track,
   overwriting, from the same live feed it already reads for the text.
4. **`ouifm-metas`** — the stream's own cover, overwriting, from the
   same SSE feed — a ready-made URL when the feed carries one, else one
   composed from an identifier the same way the station's own player
   composes it.
5. **`nrj-metas`** — the station's own image for the track, overwriting,
   from the same on-air endpoint it already reads for the text —
   suppressed when that image is the station's own wallpaper rather than
   the track's own artwork (see the plugin's own README).
6. **`musicbrainz`** — the generic resolver. On a disc it already
   recognizes by its table of contents it overwrites, using the release
   identifier its lookup already carries. Everywhere else it
   **completes**: given both an artist and an album, and only while no
   cover is held yet, it searches the release and asks the Cover Art
   Archive.

**A contributor may announce a ready-made thumbnail alongside its cover,
`cover_thumb` on `Enrichment` and on `SourceMessage`.** It is optional, and
deliberately symmetrical to `cover` in its serde attributes: a plugin that
ignores the field emits exactly the frame it emitted before, and absence
stays absence on the wire — nothing to upgrade, nothing to break, for a
contributor written before this field existed. `musicbrainz` is the one
shipped contributor that fills it in, and it announces a genuine pair: the
bare `front` (measured at 2,670,705 bytes) as `cover`, and the `front-500`
reduction (measured at 75,249 bytes) as `cover_thumb` — the same image
Cover Art Archive already serves at two sizes. A supplied thumbnail is
**always used; the rule decides only whether it is touched**. Within the
rule — no wider than `cover_max_edge_px`, no heavier than
`cover_passthrough_max_ko`, the very same rule that decides whether *any*
cover is left unrendered rather than re-encoded (`Rendition::leaves_alone`,
one method and not two spellings of one predicate) — it is served byte for
byte. Outside it, it is re-encoded **from itself**, never by going back for
the full size. Missing the rule therefore costs a re-encoding, not the
field. Only the thumbnail is ever fetched at the announcement,
under `cover_download_max_mio`; the full size is kept as a bare reference
and is fetched **on demand**, the first time somebody enlarges the cover in
the web page, under `cover_source_max_mio` instead — see the config page
documentation for why that finally gives the two download ceilings distinct
work to do. The ordinary cost of a track has therefore not moved: a
contributor that never sets `cover_thumb` sees no change at all, and one
that does still costs the appliance exactly one small download per track,
same as before the pair existed.

**Archiving a cover onto a `files` root, when the owner has armed it, goes
through this very same door.** The core hands the retained key to
`CoverCache::full_size` exactly as an enlargement in the web page does —
the same `cover_source_max_mio` ceiling, the same rendezvous collapsing
concurrent callers into one download, and the same memo holding the result
for whoever asks next. So the two operations are free for one another, in
both directions: a listener who enlarges a cover just ahead of the plugin
finds the original already in the memo and pays nothing again for it, and
a folder the plugin has just archived costs a later enlargement nothing
either — there was never a second full-size download to begin with, only
the one this door already had a place for.

Two things about steps 3 and 5 are worth spelling out, because neither is
guessable from the general model:

- **`radiofrance-metas` stays silent when `songUuid` is null.** The
  station serves a **generic antenna image** for "Le direct" and its
  talk programmes — the same picture whatever is airing. Announcing it
  would fill the cover slot and silence the generic resolver behind it,
  since no higher layer can tell a filled field from a filled-but-wrong
  one: once a contributor has declared a cover, that slot is considered
  settled.
- **`files` discards a lone image named like a back cover.** Only the
  rule that *guesses* — the one that picks the sole image in a directory
  when none matches a known name — consults that exclusion list; a
  directory naming both `front.jpg` and `back.jpg` is already settled by
  the preference list before a guess is ever needed. Without the
  exclusion, a lone `back.jpg` or `Scan_verso.png` would be shown as the
  album's face; with it, `files` says nothing and the generic resolver
  gets its turn instead. The same rule sets aside a lone image named after
  a track of the directory (`Song.jpg` beside `Song.m4a`): it is that
  track's own picture, and guessing it to be the folder's would show it on
  every other track there.

What this produces in practice, for a file on the NAS:

| What there is | What's displayed | Who |
|---|---|---|
| the track's own `<track>.jpg` | that picture | `files` |
| a `folder.jpg` | the `folder.jpg` | `files` |
| no `folder.jpg`, an embedded cover | the embedded one | the core, which completes |
| neither, but usable tags | Cover Art Archive | `musicbrainz`, which completes |
| neither, and no tags | nothing | — |

And for a radio: the station's metadata plugin overwrites the ICY and
supplies the station's own image whenever it names a genuine track;
lacking one, `musicbrainz` completes from the very artist and album that
plugin just supplied.

**An outage is retried later, not merely "not remembered".** `cherche_release`
already retries three times in-process (2 s then 4 s), and a failure past that
is deliberately not memoised — a 503 must not turn into "this album has no
cover". But not memoising is only half an answer: the note said "the next frame
will retry", and there is no next frame. The core republishes `NowPlaying` only
when the identity or the `known` block changes (see `publie_etat`), and on a
local file both settle the moment the tags are read. The owner's report has
exactly that shape: nothing for ten seconds, then the cover appears **on the
next track** — the only event that relaunched anything. The plugin therefore
schedules its own deferred retries, twice, at 20 s and 60 s. Two and no more:
past that the absence is no longer a transient outage, and hammering a free
third-party service for one image would be abuse — a track change remains the
last resort, as before. Only the pair still being targeted is retried, and the
in-flight marker stays armed across the wait so a frame arriving meanwhile
cannot start a second search for the same album. The decision (is a retry due,
and after how long) is a separate, pure function from its execution, which is
what makes it testable without a clock or a network.

**Why there is no cover is now readable in the log**, and that was the whole
problem: every way a cover could fail to appear was silent, so the same screen —
a ♫ — meant four different things and none of them could be told apart after the
fact. Each step now says what it did:

- the `files` plugin, on the folder beside the track: "cover file found in …",
  "no cover file in …" (including when the answer is the remembered one, since a
  directory memoised as coverless stays silent forever otherwise), or a **`warn`**
  when the share did not answer at all — the circuit breaker giving up is an
  incident, not an absence;
- the core, on the declared file: "no embedded cover in …", "declared file: …
  could not be read" and "… not read (share unavailable or too slow)", beside the
  circuit breaker's own **`warn`** for a share that timed out. Those used to be
  flattened into one `None`, which is precisely why they could not be told apart;
  a read that arrives for a track no longer current is dropped at `debug`;
- `musicbrainz`, on its own search: when it starts, and on the answer, "cover
  found" / "no cover" / "unavailable" **with the elapsed time**. Between the
  throttler, three in-process attempts and their ten-second timeouts, tens of
  seconds can pass — that number is now in the log instead of being guessed from
  the screen;
- the core, when the bytes finally land: the fetch duration, then "cover …
  published". Those two close the timeline, which is what "it turned up much
  later" needed to become a measurement.

Two refusals are `warn` rather than `info` because they are broken promises: a
key requested by the browser that the cache no longer holds (evicted under the
byte budget described below, oldest first), and a cover evicted between its
retrieval and its publication. Both mean the appliance had the image and lost
it.

**`GET /api/cover/{key}`** serves the bytes. It is **the appliance** that
fetches an image, never the browser — the same principle already stated
for admin pages ("the page loads no external resource") — which also
covers the one case a browser could never handle unaided: a cover
embedded inside an audio file. A cover is only published once its bytes
are actually in hand, so the page never receives the URL of a broken
image: a 404 from the Cover Art Archive, common since many releases have
none, becomes silence rather than an empty frame.

The cache is a small table, **in memory**, and it does **not** survive a
restart. It is bounded by memory, not by a count: `cover_cache_budget_mio`
(8 to 256 MiB, 50 by default) is charged against the bytes of covers
downloaded from the internet and the thumbnails kept ready to serve, at their
**real** produced weight, while a local cover — a file beside the track, or
one embedded in it — keeps only a path and so costs nothing against this
budget. A count-bounded cache used to force the user to multiply three
settings to learn what it cost, and the product could reach values in the
hundreds of megabytes without anything objecting; a memory-bounded one
cannot. Past the budget, eviction proceeds by bytes, and a cover already
published in `cover_href` can answer 404 — the page falls back to its ♫ for
an image the appliance had and lost. The config page shows the number of
covers this implies: at least `cover_cache_budget_mio` / (`cover_download_max_mio`
+ the cost of one entry) in the worst case, where every cover comes from the
internet and pays both its bytes and its entry, and about
`cover_cache_budget_mio` / entry cost for a library of local covers, which
pay only their entry — with the defaults, at least twenty-three. One belt
sits behind the budget and is not a memory bound: the table holds at most 256
entries, whatever they cost, because a library of local covers charges
nothing at all and a byte budget can never trigger on it. **At the product's
own defaults that belt, not the budget, is what actually answers the typical
half of the sentence**: 50 MiB divided by a 150 KiB entry is 341, and the
page reads 256 instead. The memory budget has quietly stopped being the
limiting factor at ordinary settings — it only becomes one again with a
larger budget, or a smaller entry cost. Past the belt, the oldest entry goes
and its key answers the same 404 as above. This is a deliberate rejection of
a disk cache, not an oversight: a radio changes track every few minutes, a
disc's cover is already remembered per-disc inside `musicbrainz` itself,
and a local file's cover is reread from disk in a fraction of a
millisecond — a disk cache would buy almost nothing here, while adding a
directory to provision, a size to police, and one more piece of state to
reason about when something looks wrong.

### The lyrics chain

Lyrics are arbitrated **like the cover, for the cover's reasons**, in three
tiers (`Metadata::selected_lyrics`):

1. **The Source** — `files` reads a `.lrc` lying beside the track (same
   folder, same stem, extension in any case) and announces it on its own
   channel, `SourceMessage::lyrics` (`source` contract 1.3), as it announces
   a `folder.jpg`: in a notification once the listing has resolved, so
   playback never waits on a share. Credited to the Source's name.
2. **The file's own tags.** For a file its source declares (`media_path`),
   the core reads them itself with `lofty`, in the declared read that also
   brings the text and the embedded cover (`player::mpv::read_media_file`):
   an ID3v2 `TXXX:LYRICS` frame, else a `USLT` frame (or ffmpeg's own
   `TXXX:USLT`), as the words and `TXXX:UNSYNCEDLYRICS` as the plain text;
   a Vorbis comment `LYRICS` as the words and `UNSYNCEDLYRICS` as the plain
   text; an m4a's `©lyr` atom as the words — looked up in the primary tag
   first, then in any other tag the file carries. That mapping reproduces
   what FFmpeg exposes, and a test holds the two readers to the same answer
   on real files. For anything with no declared file — a stream, a source
   predating `source` 1.4, a declared file whose read failed — the core keeps
   reading them from mpv's `metadata` property (`player::mpv::file_lyrics`),
   whose keys were measured on 2026-11-03 with ffmpeg 6.1.1 and mpv 0.37:
   the words are `lyrics`, else the first key starting with `lyrics-` (a
   `USLT` frame's `lyrics-<language>`), and `unsyncedlyrics` is the plain
   text. Credited to `tags` either way.
3. **The `metadata` plugins** — the overriding ones first, then the
   `fill_only` ones, each group in declaration order. `lrclib-lyrics` is the one
   shipped contributor, and it only completes.

A plugin, even an overriding one, **never replaces words the owner put next
to the file or inside it**: the first two tiers are judged before any plugin
is looked at, which is why `lrclib-lyrics` need not ask when `Known::lyrics` is
already true.

**A plugin's lyrics count only while they name the song announced now.** The
identity echo that guards every enrichment is not enough here: a radio's
identity is its stream's URL, the same from one song to the next, so words
found for song A would stay up under song B — whether the station moved on
before the plugin answered again, or the answer about A arrived after B was
announced. An `Enrichment` that carries `lyrics` must therefore carry
`lyrics_subject`, the artist and title it was found **for**; the core drops
lyrics that come without one, or with a blank name in it, at the door
(`Enrichment::cleaned`), and keeps a plugin's lyrics only while that subject
matches the artist and title on screen. The match folds both sides the same
way (`normalize_for_match`, shared with `lrclib-lyrics`' own matching): lowercase,
common accents folded, a trailing parenthesised or bracketed suffix
("(Live)", "[Radio Edit]") and a featuring dropped, punctuation reduced to
spaces — and a side with nothing left never matches. The Source's and the
tags' lyrics carry no subject and need none: they belong to the file, and a
new file is a new identity.

**What travels where.** Plugins learn only whether lyrics are held
(`Known::lyrics`, a boolean, as for the cover), and, for a file, the
duration mpv measured on it (`Known::measured_duration_s`, `metadata`
contract 1.2). The second is a separate field from `duration_s` on purpose:
a lyrics service holds several versions of one song, and only the length of
what is actually playing tells them apart — a duration copied from a
database would pick the database's version, not ours. The core resets it at
every track change, since the previous file's length would pick the wrong
version of the next one, and tells it only while something plays.

The words themselves never ride the state frame, which goes out several
times per second: `Morceau` carries `lyrics_href`, always of the form
`/api/lyrics/{key}`, `lyrics_synced` (the lyrics behind it are timestamped,
so a display can offer a following view without fetching them first) and
`lyrics_origin`, who supplied them; the provenance dialog gains a "Lyrics"
row. The key is a hash of the content, so other words get another URL. The
route answers from a small table **in memory** (`LyricsStore`, eight sets of
lyrics — only the retained one is published; the others cover a page still
fetching the previous track's), filled **before** the state that names
them goes out, so a page never receives an href the route does not hold;
it reads no disk at all, as no HTTP route may block. See
[interface.md](interface.md) for the route and the page.

**One LRC parser for the whole project**, in `ritornello-proto`
(`parse_lrc`): `files` reads LRC, LRCLIB sends it, the core turns it into
lines, and two parsers would disagree on a real-world file sooner or later.
It is deliberately lenient — a lyrics file is written by hand and abused by
every editor that ever touched it: a byte-order mark and CRLF, several
timestamps ahead of one text, enhanced-LRC word tags (dropped), the headers
`[ar:]`, `[ti:]`, `[al:]`, `[by:]`, `[length:]` (ignored) and `[offset:±N]`,
applied to every line — by the LRC convention a positive offset shows the
words **earlier**. Text with no timestamp is plain lyrics, not synced ones.
Every set of lyrics, whoever brought it, goes through one gate
(`Lyrics::validated`): empty text is no lyrics, and past 64 KiB
(`LYRICS_MAX_BYTES`, `plain` and `synced` together) it is not lyrics but a
book, or a binary read as text, and is dropped.

**Lyrics found elsewhere can be kept beside the file**, under the same
rules as an archived cover. A Source offers it (`SourceMessage::lyrics_archivable`);
the core then hands the retained words over **inline** —
`SourceReq::ArchiveLyrics { identity, lyrics }`, text bounded by the gate
above, so no staged file — only when they come from a **plugin** (the
`.lrc` is already there, the tags already carry theirs), only while
something plays (an armed track's folder is one nobody listened to), and
once per set of words and per track. `files` writes them as
`<track stem>.lrc` on a root armed for it (see its section above). In the
SDK a Source declares both in a notification (`Notification::lyrics`,
`Notification::lyrics_archivable`) and receives the hand-over in
`SourcePlugin::archive_lyrics`, which must **return at once** and write in a
detached task, as `archive_cover` does; its default ignores the words.

**Displays can ask for the lyrics**, already parsed, as they ask for covers
— see the `lyrics` frame in [the display section](#ritornello-plugin-console--the-display).

### Where it shows up

On the displays, arbitration's result lands in the same structured state as
everything else: the resolved `artist`/`title`/`album` travel in
`PlayerState`'s flattened `morceau`, right next to whatever `status` the
active Source (or standby) declared. Which one a display shows, and how,
is now the display's own call — see the plugin console's layout choice
above for one example (preset name, then album, then status, most specific
first). The core never destroys information only the Source has: `status`
and `morceau.album` travel side by side, so a display that wants both can
show both.

In the web UI, the home page carries a **Player** card, above the remote:
active source, volume, and two badges for mute and standby. The preset
number a Source declares is shown alongside the readable name it gives it,
when it declares one (`preset_name`) — "Preset: 4 — FIP" for the radio,
just "Preset: 4" for a Source that names nothing at that slot. The track
**joins it** when known — with a badge indicating its **origin** (`icy`,
or the name of the winning plugin), the first question one asks in front
of a wrong title. The active Source's `status` sentence shows too, when
there is one — see [interface.md](interface.md) for the full shape of
that pushed payload. None of this is polled: the card updates over a
pushed stream, so the volume follows the infrared remote and the other
tabs.

**Automatic track advance.** When a CD moves to the next track on its
own, mpv informs the core, which relays it to the Source
(`SourceReq::PlayerTrack`): the Source is what realigns itself and sends
back its own identity and status, since the core cannot modify an identity
it has made a principle of never interpreting. Display and metadata therefore
follow the advance without any key being pressed. The **end of the disc**
follows the same principle in reverse: the core signals the stop to the
Source, which realigns its state — without which the last track would
stay displayed indefinitely.

### Writing a `metadata` plugin

Implement the SDK's `MetadataPlugin` (`now_playing` / `next_enrichment`),
chain it onto a `Runtime` and `run()` it:

```rust
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_target(false).init();
    ritornello_plugin_sdk::declare_runtime!()?
        .metadata(MonGreffon::new())?
        .run()
        .await
}
```

`declare_runtime!()` builds a `Runtime` from the three arguments the core
launches every plugin with (`--register`, `--name`, `--socket-prefix` — see [Declaring
the plugins](#declaring-the-plugins)). Each kind-specific method
(`.metadata()`, `.source()`, `.display()`, `.input()`, `.admin()`) binds
that kind's socket the moment it is called and returns a `Result<Self>`,
hence the trailing `?` on every one of them: a bind failure surfaces
immediately, not once `run()` starts serving. A single binary can chain
**several** of these methods — nothing stops a plugin from announcing
`metadata` alongside `input` or `display` — and the announcement `run()`
eventually writes describes exactly, and only, the kinds that were
actually chained in. Two points of contract for `MetadataPlugin` itself:

- the **identity** of what is playing is an **opaque** JSON produced by
  the Source, which the core only compares and relays. The radio plugin
  puts `{"kind":"stream","url":…}` there, the cd plugin
  `{"kind":"disc","toc":…,"track":…}`. A plugin that does not recognize
  the shape it receives simply stays silent;
- every enrichment must **echo back the identity** it concerns. This is
  the staleness guard: the core discards one that no longer matches what
  is playing, which prevents a slow answer from overwriting the next
  track. An enrichment whose text fields are all empty counts as a
  non-answer, and therefore lets a lower-priority plugin win — among
  those that overwrite; a `fill_only` plugin never competes on priority
  in the first place (see [Now-playing
  metadata](#now-playing-metadata-the-metadata-kind)).

Two optional fields carry what a listener would look up next: `year`, the
release year (a plain number; the core re-checks its range on arrival),
and `links`, a list of listening-platform links. `links` is **not a free
URL field**: each entry is `{"platform": "youtube" | "deezer" |
"apple_music", "url": …}` and the core accepts an entry only if its URL is
`https`, carries neither port nor user info, and names exactly one of the
hosts registered for that platform in `ritornello-proto` (equality, never
a prefix or suffix — `evil-youtube.com` and `youtube.com.evil.example` are
both refused). A link that fails the check is **dropped silently, entry by
entry**, the rest of the enrichment surviving; a plugin that wants its
links shown therefore emits the platform's canonical hosts, and adding a
platform is a change to the protocol crate, on purpose — the host list is
the security boundary that keeps a third party from making the appliance
render a clickable link to a domain of its choosing. Winner-takes-all
applies to them as to the text: whoever comes first in the manifest order
and carries one wins, and a later contributor only fills a year or a link
list that is still empty. Unlike the text, though, these two fields are
filled from **every** retained enrichment and not only from the `fill_only`
ones — they describe the track, not one reading of it, and a plugin that
overwrites but carries nothing but a year or a link would otherwise have
its answer dropped in silence: it is exempt from the "entirely empty"
refusal at the door, yet it cannot become the retained text block (it would
wipe the title the tags or the ICY were showing).

**Armed tracks are opt-in.** `NowPlaying` carries `armed: true` when the
identity is what Play would start, not what sounds (`metadata` contract 1.1).
A plugin receives it only if it overrides `MetadataPlugin::enriches_armed` to
return `true`; the SDK reads that once, at registration, and announces it as
`Announcement::enriches_armed`, so the announcement cannot disagree with the
plugin. The default is `false`, and then the relay shows the plugin, for the
whole armed state, a frame with the source kept, `identity: None` and nothing
known — what it would see if nothing were playing — sent once, not again each
time more becomes known; then the identity when Play really starts it. A
plugin written before armed tracks behaves exactly as it did.
Opt in only when what you answer is true of a silent track too. `musicbrainz`
does (a disc's title and an album's cover are static facts, and the disc path
still queries once per disc); the three station plugins (`radiofrance-metas`,
`nrj-metas`, `ouifm-metas`) do not, since they describe what is on air, and
there is nothing on air while stopped; nor does `lrclib-lyrics`, which looks lyrics
up for a song being heard. A plugin that opts in handles an armed
identity like a playing one; it can read `armed` to tell them apart.

One more field of `Enrichment` needs attention from a plugin only if it can
answer it: `position_s`, an elapsed number of seconds **in the track, at the
instant the plugin sends it** — not a timestamp, so there is nothing to
synchronise between the plugin's clock and the core's. The core anchors it
the moment it arrives and advances it on its own between two answers, at the
one-second pace described in [interface.md](interface.md); a plugin that
only calls its source every few dozen seconds does not need to answer any
faster than that to keep the figure moving on screen. It is discarded by the
same identity check as the rest of the enrichment, position included, so a
plugin need not track staleness for it separately — and only the plugin
currently winning the arbitration gets to anchor it: one held in reserve
answering with an unrelated correction (a fixed title, a late cover) must not
be read as fresh progress, or the bar would jump backward the instant it
spoke. Two of the five bundled plugins fill it. `radiofrance-metas` computes
it from the same `startTime` it already reads for `duration_s`.
`ouifm-metas` has no date to read — its feed carries none — so it answers only
from a start it witnessed: a frame pushed while its connection was already
open announces a track starting now (`0`), and the frame a connection opens
with is the track already on air, of unknown elapsed time (`None`), unless it
is the very track the plugin saw start before a reconnection. Its bar
therefore appears from the second track heard on a station, and runs a few
seconds ahead of the speaker, the audio stream lagging the feed by its
buffering. The other three leave it at `None`.

**Lyrics need one more field than the words.** A plugin that finds lyrics
sets `lyrics` (`plain` and/or `synced`, the latter LRC) **and**
`lyrics_subject`, the artist and title it searched for; without the subject,
or with a blank name in it, the core drops the lyrics at the door, since it
could not tell them from a late answer about the previous song (see [the
lyrics chain](#the-lyrics-chain)). Send the names as you queried them: the
core folds them itself before comparing. `Known::lyrics` says whether lyrics
are already held — there is no point asking then, as nothing a plugin
brings displaces the Source's or the tags' — and `Known::measured_duration_s`
carries the length mpv measured on a file, which arrives a tick after the
track does and is reset at every track change. A plugin that keys its work
on a new `NowPlaying` rather than on a new song will search twice per track.

`next_enrichment` must be **cancellable without loss**: its future is
dropped as soon as a `NowPlaying` arrives, so any durable state (open
HTTP connection, cache, queue) must live in the plugin, not in the
future's local variables. (The same requirement holds for the Sources'
`poll_notification`, and for the same reason — see the SDK docs.)

## A plugin's UI

A plugin gets its own admin page by chaining `.admin(page)?` onto its
`Runtime` before `.run()`, alongside whatever kind(s) it already serves
(the two are independent: `.admin()` only adds a flag and a socket to
the same announcement) — for instance a plugin serving both `input` and
`display`, plus an admin page:

```rust
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_target(false).init();
    ritornello_plugin_sdk::declare_runtime!()?
        .input(MesEntrees::new())?
        .display(MonAffichage::new())?
        .admin(MaPage::new()?)?
        .run()
        .await
}
```

`.admin()` binds `{prefix}-admin.sock` at the call site, exactly like
every other kind-specific method, which is what lets the resulting
announcement (`{"name":"...","kinds":[...],"admin":true}`) truthfully
say whether a page exists — no single line of the core changes to
support it. The admin half then answers the requests of the admin
protocol:

- `GetAsset("ui.js")` → an **ESM module** exporting `contract` (the
  contract version, see `web/kit/src/contract.ts`) and, as default, a Vue
  component;
- `GetAsset("ui.css")` → the module's stylesheet (its own Tailwind pass,
  important: the core's CSS only contains the classes the core sees). The
  shell injects it into a **cascade layer of its own, `plugin`, declared below
  `utilities`** by `web/app/src/app.css`, through a
  `<style>@import url(…) layer(plugin)</style>` — the only way to put an
  *external* sheet in a named layer, which also makes it work for a third-party
  plugin whose CSS nobody here builds. That is a fix, not tidiness: both passes
  used to write into the same `utilities` layer, and the plugin's sheet —
  injected later and deliberately left in place — won on equal specificity.
  `InputAdmin.vue` carries `class="hidden"` on its file input, so
  `generic-input/ui.css` contains `.hidden{display:none}`, which overrode the
  `md:flex` of the shell's own top navigation: visiting that page made the menu
  disappear for the rest of the session. Any class both passes emit carries the
  same declarations (same theme), so losing changes nothing visible; what
  changes is that a plugin can no longer undo the shell's layout. A Playwright
  journey locks it, because the defect lives in the cascade of two really
  served sheets, which jsdom does not compute;
- `GetData` / `SetData` → the page's data, opaque JSON both ways;
- `Ping` → `Pong`, without touching the plugin's state or taking any lock.

A plugin never answers for its own i18n catalog: there is no admin
request for it, and `AdminPlugin` carries no `catalog` method. A plugin
that has UI text confides it once, at startup, through `Runtime::texts(...)`
(chained onto `declare_runtime!()?` before `.admin(...)?`) — the SDK
parses and validates every language passed this way there, before a
single socket is bound, so a broken pack is refused at the plugin's own
startup rather than discovered on a screen; the sole requirement is a
non-empty `en` entry (see [Text, translations, and what a plugin owes the
catalogue](#text-translations-and-what-a-plugin-owes-the-catalogue) for
the full contract and a third-party author's obligations).

**Every bundled plugin today confides only English this way** —
`Runtime::texts([("en", MY_EN)])?`, next to the crate's own
`include_str!("locales/en.toml")` constant — and leaves every other
shipped language to an installed language pack (see
[installation.md](installation.md)): the core sweeps that root itself
(`RITORNELLO_LANGUAGE_PACKS`, see [development.md](development.md) and
[interface.md](interface.md)) and layers what it finds over the confided
English. **That is this project's own arrangement, not a limit
`Runtime::texts` imposes**: the method takes any number of `(lang,
source)` pairs, so a plugin — including a third-party one, whose language
packs travel as separate archives and never inside its own — may confide several
languages at once, e.g. `Runtime::texts([("en", MY_EN), ("nl", MY_NL)])?`.
The view then reads the resolved catalog from
`GET /plugins/<name>/api/i18n[?lang=<l>]`, an ordinary core-served HTTP
route backed by that layering — never a round trip to the plugin,
whichever tier a given language came from.

**The protocol is concurrent.** `serve_admin` spawns one task per request
and a single writer for the socket: responses leave in the order they
*complete*, correlated by `id`, not by arrival order. Historically it was
serial (read, await, write, read again), so a `set_data` mounting a
sleeping network share held back `ui.js` — a plain `include_str!` — until
the core gave up, and the admin page simply vanished. The plugin now sits
behind an `RwLock`: `asset` and `get_data` read in parallel,
`set_data` is exclusive (legitimately: it is a write). Assets are cached
by the SDK the first time they are seen, and `ui.js`/`ui.css` are read
before the socket accepts, so they never wait behind a write.

**Each request carries a budget** (`deadline_ms`), decided by the core
from the request's nature — an in-memory asset does not get the budget of
a network mount: `Ping` 500 ms, `GetAsset` 1 s, `GetData`
5 s, `SetData` 30 s. The SDK enforces it server-side, **lock wait
included**, and answers `Expired` at the deadline instead of going silent;
the core maps `Expired` and silence alike to `AdminIpcError::Timeout`,
rendered as a `504` with a catalog message, while a closed socket is a
`502`. `/api/status` pings every admin page and reports `busy: true` for a
plugin whose ping expires — alive and wired, but held up.

**What the budget does not absorb.** `tokio::time::timeout` drops the
future at its next `await`, so an interrupted `set_data` releases the
lock — but a blocking syscall inside `spawn_blocking` runs to completion.
A plugin that touches a network path therefore still has to run it off
the async thread and behind a circuit breaker
(`crates/ritornello-plugin-files/src/health.rs`); the protocol bounds the
*wait*, not the syscall.

The shell mounts the module's default component passing it **two props**,
which are the entirety of the data-side contract:

- `catalog`: the flat i18n catalog the shell itself fetched from
  `GET /plugins/<name>/api/i18n` (see above — never a request the plugin
  answers), to be consumed through `createT(catalog)`.
  **Guaranteed settled at mount**: the shell does not build the module's
  component until this fetch has come back, so a first render never
  sees an empty one. "Settled" means answered *or* refused — a plugin
  whose catalog fetch fails still gets its component mounted, with an
  empty catalog, because a page withheld forever would be worse than
  one showing keys;
- `base`: the **absolute** prefix under which the core serves this
  plugin's routes, trailing slash included (`/plugins/<name>/`). Every
  URL in the module is built from it — `api.get(`${base}api/data`)` — and
  **never** relatively. A `./api/data` is resolved against the browser's
  URL, not against the plugin's prefix: on `/plugins/<name>` (no trailing
  slash) it designates `/plugins/api/data`, which the core interprets as
  a plugin named "api", hence a 404. The shell's router now canonicalizes
  the URL, but a module must not depend on that form: `base` is the
  guarantee, the displayed URL is not one. The bundled modules all declare
  `base` **required**, with no default value: the name a plugin is served
  under comes from `plugins.toml`, hence from the deployment, and a
  module that rebuilt `/plugins/<its-name>/` would be wrong — silently —
  as soon as an operator declares it under another name.

The module imports `vue` and `@ritornello/ui` **without bundling them**:
the shell provides them through an import map, so a single Vue instance
and a single set of components serve everyone. An incompatible contract
is reported in the interface rather than breaking the page.

Native ESM requires no build step: a simple plugin can ship a
**hand-written** `ui.js`. The seven bundled plugin pages (radio, cd, files,
generic-input, mpd, musicbrainz, lrclib-lyrics) use a Vite build (see
`crates/ritornello-plugin-radio/ui/`) to benefit from `.vue` files and
TypeScript — a comfort choice, not a requirement.

**Reordering a list: `ReorderList` and `ReorderHandle`.** For a list the user
can rearrange, `@ritornello/ui` exports `ReorderList` and `ReorderHandle`, so a
third-party page gets the same gesture as the bundled ones, finger and mouse
alike. `ReorderList` owns the `v-for`: it takes `items`, an `item-key`
function and the container `tag` (`tbody` for a table), and its default slot
receives `item`, `index` and `itemAttrs`, which the slot must spread on the
row's root element. The page puts a `ReorderHandle` in each row: **the handle
is the only grab**, so a finger anywhere else still scrolls the page. A finger
must also **hold the handle still for 0.4 s** before the row is grabbed (moving
more than 5 px meanwhile cancels it; a mouse grabs at once): the handle refuses
to scroll, so without the hold a thumb landing on it to scroll the page moved a
row. The grabbed row is highlighted, with a short vibration where the device
has one. The list
reports a drop through an `onMove(from, to, item)` prop that returns a
promise: `from` and `to` are positions among the reorderable items of the list
as it was when the drag began, and `item` is the row the finger held, taken
from that same list. Name the moved row by `item`, not by `items[from]`: a
poll that changed `items` during the drag shifts the latter. A `reorderable`
predicate limits the grab to some rows (only those are marked and get a
place to drop, and the positions count those rows only), and `disabled`
locks every handle, for instance while the page is busy with a row. **The
list never mutates `items`:** it shows the dropped order until that promise
settles, then the parent's own list, so a refused move shows the old order
again with nothing to restore; while a drop awaits its answer no second drag
starts. Near the top or bottom edge of the window a drag scrolls the page by
itself. The handle is hidden from assistive technology: the ▲▼ buttons stay
the keyboard path, and a page should keep them.

These two components were added to the kit **without bumping `UI_CONTRACT`**,
by the project owner's one-time decision. The cost is accepted: a `ui.js`
built against this kit (`files`, `radio`, `web-streaming`) fails to load on an
older core (a core rolled back alone, a partial update), and its page shows
"unavailable" instead of the contract-mismatch message. The next incompatible
change of the kit bumps the number as usual.

Five things learned during this work stream, to know before writing a
third-party plugin's UI:

- **A translated label placed in a `Select` must be rendered by the page,
  not left to `<SelectValue>`.** This is the one rule of this list that has
  been reported twice by users, on two different pages. reka-ui hands an
  option's text to its Select when the item mounts (`SelectItemText`,
  `onMounted` → `onOptionAdd`) and **never re-reads it**, so a label that
  changes afterwards is ignored until the list is first opened — opening
  remounts the items, which is what eventually heals it and makes the bug
  so puzzling to diagnose. The pattern:

  ```vue
  <!-- Wrong: shows the previous language after a language change. -->
  <SelectTrigger><SelectValue /></SelectTrigger>

  <!-- Right: `SelectValue` renders the slot it is given in preference to the
       text it captured, and an ordinary reactive binding cannot go stale. -->
  <SelectTrigger><SelectValue>{{ labelOf(value) }}</SelectValue></SelectTrigger>
  ```

  The mount-time half of this trap is gone — a component is no longer built
  before its catalog (see `catalog` above) — but a **language change** swaps
  the catalog under a component that stays mounted, and that half remains.
  It only concerns text coming from `t()`: options labelled with data from
  the server (device names, station names) are immune, which is why most
  pages never met it. `RadioAdmin.vue` and `CdAdmin.vue` both carry the
  pattern, with the reason written beside it.

- `assets/vue.js` is the **runtime-only** build of Vue (no embedded
  template compiler): a plugin module must ship **precompiled templates**
  (`.vue` SFCs put through `@vitejs/plugin-vue`, or hand-written `h()`),
  never a `template: "<div>...</div>"` string evaluated at runtime — it
  would fail silently at runtime, not at build time. `vue-router`, for
  its part, is **deliberately not** in the import map: a plugin module
  must not use `useRoute` or `RouterLink` — its own copy of `vue-router`
  would bundle its own injection keys, incompatible with the shell's
  router.
- The admin protocol only carries **text** (`AdminResult::Asset { body:
  Option<String>, .. }`, see `crates/ritornello-proto/src/admin.rs`): a
  binary asset (font, sprite, wasm) would have to be base64-encoded by
  the plugin then decoded on the ESM module side. This is an accepted
  ceiling of the relay, not an oversight.
- A plugin's assets are only served on **a single path segment**
  (`/plugins/<name>/<file>`, no subdirectory): a plugin's build must
  therefore produce **flat** file names. A deeper path (e.g.
  `/plugins/<name>/assets/ui.js`) matches no core route and answers
  **404**. It used to fall through to the SPA fallback, which returned
  200 with the HTML shell: a dynamic `import()` received HTML, a very
  confusing failure mode since nothing flagged the error.
- The fonts declared by the core's themes (see
  [interface.md](interface.md)) come from a CDN, the only external
  resource of the whole interface; a plugin module that wanted its own
  fonts should follow the same fallback logic (system font when offline)
  rather than blocking rendering.
