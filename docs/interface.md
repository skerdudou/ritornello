# The interface

## Web remote and command API

The home page (`http://<host>:8080/`) is a remote control built around the
Player card and the preset tiles, not a settings form: the cover and the
current track are the subject, one primary Play/Pause button dominates the
transport, and volume is a slider rather than two step buttons. It is a
single `HomeView`, a single `GET /api/player` connection (SSE, see below)
and a single set of components; the difference between the phone and the
desktop arrangement is Tailwind breakpoints, not two separate views (see
"Layout" below).

The page embeds buttons for 11 of the protocol's 27 commands: standby,
source switch, mute, previous/next, play/pause, stop, eject, the two
play modes, random and repeat (see "Transport" below), and the remote
lock's padlock (see "The remote lock" below). Three more
commands are sent by controls that are not buttons — the preset tiles send
`Select`, the progress bar sends `SeekTo`, the volume slider sends
`SetVolume`. Three are the sleep timer's menu — `SetSleepTimer`,
`ExtendSleepTimer`, `CancelSleepTimer` (see [Sleep timer and
alarms](#sleep-timer-and-alarms)). The remaining ten belong elsewhere: `VolumeUp`/`VolumeDown`
and `SeekForward`/`SeekBackward` are the physical remote's hold-to-repeat
and step keys (see "Physical remote" below) — the web page dropped its own
±5%-volume and ±`seek_step_s`-seek buttons in this refonte, in favour of
the slider and the progress bar respectively, so these four commands no
longer have a web control at all; `Plus10` belongs to the physical remote,
which has a single key and no other way past preset 10 (the web tiles reach
the same numbers through their own page arrows, described under
"Presets"); `SelectSource` (a source named rather than cycled to) exists
for the MPD server plugin, whose clients send `load` — see
[plugins.md](plugins.md); and `ToggleRandom`/`CycleRepeat` are the
physical remote's own form of the two play-mode keys, sent instead of the
web page's absolute `SetRandom`/`SetRepeat` because a physical key does
not know the current value of the mode it moves — see "Physical remote";
and `ToggleInputLock` is the same story for the remote lock, sent by a
physical key's long press where the page's padlock sends the absolute
`SetInputLock`; and `InputLockRefused` is the physical remote's answer to a
key it refuses while locked (see "Locking the remote" below).

`Next`/`Prev` are interpreted by the active source: preset for the radio,
track for the CD player — these are not two distinct command pairs, only a
semantic that varies with the source. A binding that still references
`NextTrack` or `PrevTrack` (the old name) is no longer valid: it must be
rewritten as `Next`/`Prev`.

The remote goes through `POST /api/command`, whose body is exactly a
protocol command — the same channel the Input plugins feed, so no business
logic is duplicated:

    curl -X POST http://<host>:8080/api/command \
      -H 'content-type: application/json' -d '{"cmd":"VolumeUp"}'
    curl -X POST http://<host>:8080/api/command \
      -H 'content-type: application/json' -d '{"cmd":"Select","arg":3}'

Handy for driving the device without a remote (from a phone on the local
network, or over SSH while debugging). Its `204` means only that the
command was **enqueued** on the same channel the Input plugins feed — not
that it was applied. The applied state (the new volume, the new preset,
whatever changed) arrives separately, on the `GET /api/player` stream
described next; a client that wants to know the outcome watches that
stream, it does not infer it from the response to its own `POST`.

The **Player** card (active source, volume, mute, standby, and the current
track with where the information came from) is fed by a pushed stream from
`GET /api/player` (SSE) — nothing is polled, and the state follows the
infrared remote as well as other browser tabs and, per the paragraph
above, the web remote's own commands.

### Layout: one page, three widths

A single `HomeView` renders every arrangement; the breakpoints are
Tailwind's `md` and `lg`, not a separate mobile view or a fork in the code.

- **Below `md` (phone).** One column: the cover, the track block, the
  progress bar, the transport, the volume slider and the preset tiles
  stack in that order, then a fixed bottom tab bar (see "Navigation") sits
  under everything, clear of the phone's own gesture bar.
  The plugins' admin pages reflow their tables instead of scrolling
  sideways: a radio station is two lines (number and name, then the URL
  with its up, down and delete keys), a web-streaming entry is two lines
  (selection, number and order keys, then the title), and the MusicBrainz
  station table puts the URL on its own line with each value under its
  column name. The text buttons of `generic-input` become named icons (the
  word stays as `aria-label` and `title`), and long unbroken names, URLs
  and log lines wrap. The phone guard of `e2e/phone.spec.ts`
  (`e2e/overflow.ts`) checks every harness page at 360 px, the home page,
  four dialogs at 412 and 360 px, and any box that scrolls sideways unless
  it carries `data-scrolls-sideways`.
- **From `md` (desktop/tablet).** Two cards side by side, inside a
  `max-w-7xl` column (1280 px; every page shares it): the Player card on
  the left (cover, track block, progress bar, transport, volume), the
  Presets card on the right. The navigation stays at the top of the page,
  as before this refonte.
- **At every width.** The Player card's header changes source in one of
  three ways, chosen by how much room its row has (`headerMode.ts`: the keys,
  the gaps, and the standby key and badge that share the row). With at least
  two sources, and when they fit, **one icon key per source** — the input
  selector of an amplifier: one click reaches the wanted source, the active
  one is pressed (`aria-pressed`), and each key is named by the source's
  name (`aria-label`). The icon is the one the source plugin announced (see
  "A source's icon" in [plugins.md](plugins.md)), or the source's initial
  when it announced none. When the keys do not fit, the **cycle key**
  (`SourceCycle`) comes back, with the source pill beside it. Before the
  source list has been read, or when `GET /api/presets` failed, the cycle key
  is also what shows, so a failed catalog never leaves the page without a way
  to change source. So does an active source that is not in the list (the core
  keeps it while mpv plays after its plugin died, which a page reload shows):
  no icon key could be pressed, so the narrow mode's pill names it. With a
  single source there is nothing to choose and no source key at all. A click
  on an icon key posts `SelectSource` with the name; like the preset names,
  the list is reloaded on each source change, so a plugin switched on while
  the page is open shows at the next change. The
  Player card is a landmark region (`role="region"` with an accessible name):
  it has no visible title any more, the source keys or pill take that place.
  There is no longer a source bar above the cards.

![The home page in light mode, at desktop width: the Player card on the left, the preset tiles on the right](captures/home-light.png)

![The same home page in dark mode](captures/home-dark.png)

![The home page at phone width: one column, the four-tab bar fixed at the bottom](captures/home-phone.png)

### The Player card

The cover and the current track are the subject: nothing above them
competes for attention any more. Unless the header shows one icon key
per source (which say the source themselves), a pastille badge in the
card's header names the active source (`etat.source`, or "No source"
before the first frame), with a small dot lit next to it while something
is actually
playing (`playback === 'playing'`); a second badge reads "STANDBY" in
standby. That dot is `bg-current` and not `bg-primary`: it inherits the badge's
own text colour, so it contrasts with its own background **by construction**, in
every theme. Painted in `primary` it put the theme's green on the secondary
badge's blue — two saturated, neighbouring hues, reported unreadable by the
owner. The colour carries no meaning anyway: it is the dot's **presence** that
says something is playing, since it is only drawn then. Same idiom as the active
preset tile's dot. The corner of the card carries the two commands that act on the
whole appliance rather than on what's playing — source switch (see the header modes above) and standby — deliberately apart from the transport below it, which only ever
acts on the current source.

The cover is a fixed square — 224 px on the phone, 176 px on desktop, next
to the text rather than above it — so the layout never jumps when an
image arrives after the text. It never disappears: a muted square with a
music-note glyph stands in for it, both while no `cover_href` is present
and when the browser failed to load the one that was (without this flag
the browser's own broken-image icon would show instead of the intended
fallback; it resets on the next `cover_href`, so one failure doesn't
condemn the square for the rest of the session). **Clicking it enlarges it**,
full screen over a dark veil, at full resolution. There the image zooms: a
pinch takes it from ×1 to ×4, a finger or the mouse drags it once zoomed,
with edges that stop like a phone's photo gallery (the image never leaves a
gap on an axis where it is larger than the screen), a double tap (or double
click) returns it to ×1, and on a desktop the wheel zooms around the pointer.
A press closes the view only at ×1, whatever its length, and never at the end
of a gesture — the click the browser fires at the end of a drag (mouse or one
finger) would otherwise take away the image being looked at
(`useCoverZoom.ts` decides, `zoomMath.ts` computes). Resizing the window
returns it to ×1, since the old edges no longer hold. Escape and the
close button always close, zoomed or not — the button is there so the view can
be left from the keyboard by something that announces itself. A track change
closes it too: the next track's image appearing full screen is not something
anyone asked for, and the view always reopens at ×1. The card's square itself
never zooms. There is no button when there is no image — the ♫ fallback is
not a picture, and a button that opens nothing is worse than none. In standby only the cover
itself dims, to half opacity (`PlayerCard.vue`'s own `opacity-50`) — not
the rest of the card: the transport and mute buttons look
dimmed too, but that's the kit's standard `disabled:opacity-50`, a
side-effect of being disabled (see "Buttons the appliance would ignore"
below), not a deliberate standby style, and it is why the STANDBY badge,
the header text, the source keys and the Standby button itself — never
disabled, since standby and the choice of a source are the two things that
still work — stay at full opacity throughout.

Above the title, a small highlighted line reads `P1 · FIP` — the preset
number in `primary` and, when the source declares one, its name after the
separator (`preset_name` in its frames — the configured station name for
the radio; the CD plugin never declares one, since a track number is not
a name). It lives and dies with `preset` below it: both clear together as
soon as nothing is playing anymore, and neither survives a source change.
Under it, the source's own `status` sentence shows when there is one and
the device isn't in standby (the "STANDBY" badge already says it): "NO
DISC", "AUDIO CD", or whatever the active source or the core itself
produced (see [plugins.md](plugins.md)). Title, artist and album follow
when at least one of the three is known; when none is, nothing is drawn
there — an "0:34" alone would inform nobody, so the block simply doesn't
appear — but the cover square stays exactly where it was, still the thing
that carries the layout. The release year, when a contributor knows it
(`year`), sits on the album line after a middle dot — "Kind of Blue ·
1959" — where a year is read; it also shows alone, since a stream may know
the year without the album. Under that line, when there is anything to put
there, comes a single bottom row: a pair of small badges saying who
supplied the text (`origin`) and, when it differs, who supplied the cover
(`cover_origin`) — the first question to ask in front of a wrong title;
then, when no position is known but a duration is, a small duration figure
— the one piece of timing information left when the progress bar (below)
has nothing to draw at all; then, on the same line as the origin badges,
when the payload carries `links`, one small icon per listening platform
(YouTube, Deezer, Apple Music — inline SVG) opens the track there in a new
tab (`rel="noopener noreferrer"`). These icons are the one deliberate
exception to "no hard-coded colour" anywhere else in this interface: each
one keeps its platform's own brand colour in every palette, light or
dark, rather than following the theme through `currentColor` — a brand is
not a colour role the theme owns. Each icon has a translated
accessible name ("Listen on YouTube"…) and sits in a 44 px touch target,
and the row reserves that height even with no link so that a link arriving
late never pushes the volume slider out from under a thumb already resting
on it; a platform this page does not know is drawn not at all rather than
under a default icon. The platform set is closed on the protocol side, the
URL having already been checked against that platform's hosts before it
ever reaches the page — see [plugins.md](plugins.md).

That stream and the display plugins' socket carry the very same
payload — `PlayerState`, one structure serialized once per transport —
rather than two views kept separately in sync. One of its fields is
carried for the displays alone: `overlay`, the transient overlay a
display plugin is showing right now (the volume/mute readout, the
remote's pending `+NN`, or a source's ephemeral message — see
[plugins.md](plugins.md) for its shape). The payload carries it because
the same structure feeds the displays, but the SPA **ignores** it: the
web UI already shows the volume in plain sight (the slider, below), and a
browser page has none of a twenty-column physical display's real-estate
constraints, so there is no cramped "now playing" line for a transient
message to interrupt in the first place. One practical consequence:
selecting an empty preset from the web remote produces no on-screen
feedback today — the "empty preset" message reaches only the physical
display, through this same field. The one toast the home page can show
(see `HomeView.vue`) is unrelated: it reports HTTP failures of
`POST /api/command`, not source-declared overlays.

Two more fields of the pushed `Morceau` carry the album cover, when there
is one: `cover_href`, **always** a local URL of the appliance, of the
form `/api/cover/{key}` — never the address the cover was actually found
at, since it is the appliance that fetches an image, not the browser
(see [plugins.md](plugins.md) for the chain that produces it) — and
`cover_origin`, described above. Both are absent when no cover is held.

Three more carry the lyrics, the cover's twins: `lyrics_href`, likewise
always a local URL, of the form `/api/lyrics/{key}` — the words themselves
never ride a frame published several times a second — `lyrics_synced`,
`true` when the lyrics behind it are timestamped, and `lyrics_origin`, who
supplied them (a Source's name, `tags`, or a plugin's name; see
[plugins.md](plugins.md#the-lyrics-chain) for the chain that retains them).
All three are omitted when no lyrics are held, `lyrics_synced` also when
they are plain text.

`GET /api/lyrics/{key}` answers with the lyrics as JSON, already parsed:
`{"synced":[{"t_ms":31480,"text":"…"},…],"plain":null}` when they are
timed, `{"synced":null,"plain":"…"}` otherwise — both keys always present,
the lines sorted by time, an empty `text` being a pause. The key is a hash
of the content, so the answer is `Cache-Control: private, max-age=31536000,
immutable` with the key as its `ETag` (an `If-None-Match` naming it gets a
`304`): other words get another URL, and what someone listens to is nobody
else's business, shared caches included. It is answered **from memory
only** — the core keeps the last eight sets of lyrics it published and
stores each before the state naming it goes out — so the route never waits
on a disk or a share. A key it no longer holds is a `404`, logged at debug
level only: a page still holding a previous track's href after eight changes
is ordinary.

**The microphone.** On the card's bottom row, beside the `(?)`, a microphone
button appears when the track has lyrics (`lyrics_href`), and opens them in
a dialog. **The text is fetched when the dialog opens, never before**:
lyrics are read by someone who asked for them, and fetching them at every
track change would cost the device a request per song for a dialog almost
nobody opens; the URL being immutable, a second open of the same song is
answered by the browser's cache. When the lyrics are timed **and** a
position is known, the dialog follows the song: the line being sung is
highlighted and scrolled to the middle, none before the first line (an
intro). Scrolling by hand — wheel, touch, a drag of the scrollbar — holds
that following for four seconds, so the text is not yanked from under the
finger of someone reading ahead. Without a position (a radio no plugin
tracks) or without timestamps, the whole text shows, unhighlighted —
highlighting the first line for ever would claim a precision nobody has.
The dialog says who supplied the lyrics under the text. **It survives the
song**: when the track changes under it, the next song's lyrics replace the
previous ones, and when the next song has none the dialog says so and stays
open — the card keeps its row for that — rather than closing on the
listener's behalf. A failed fetch (a `404`, a dropped network) reads as "no
lyrics for this track", and a reopen tries again.

Two further optional fields of the same `Morceau` feed the track block:
`year`, the release year as a number, and `links`, a list of
`{"platform":"youtube"|"deezer"|"apple_music","url":…}`. Both are
**omitted** from the frame rather than sent as `null` or `[]`, so a frame
without them is byte-for-byte what it was before they existed; the SPA
types them optional for the same reason.

### The remote lock

A padlock key sits in the Player card header, just before the standby key.
It shows the state of the **remote lock** — closed and filled while locked,
open and outlined otherwise, with a label that says what a tap does ("Remote
locked: tap to unlock" / "Remote unlocked: tap to lock") — and a simple tap
flips it, sending the absolute `SetInputLock` (`{"cmd":"SetInputLock","arg":true}`
to lock, `false` to unlock): the page knows the current value, so it does not
need the toggle. The state arrives on the `/api/player` stream as
`input_locked`, **omitted** while unlocked, so another tab or a key press on
the remote moves the padlock too.

What the lock does is ignore the keys of the input plugins that **honour**
it: `generic-input` does (the infrared or keyboard device), `mpd` does not
(a client of the network protocol is not a hand on the remote), and the page
is never locked — otherwise nobody could unlock it. A key `generic-input`
refuses still gets an answer: its press shows LOCKED on the displays, at most
once every 3 seconds and without the lock sound (see "Locking the remote"
below). Standby never greys the padlock: both lock commands pass the core's
standby gate, so a locked remote can be unlocked whatever the device is
doing.

The padlock is greyed in one case only: **unlocked, with no connected input
plugin honouring the lock** — `generic-input` switched off, or not yet
reconnected after a restart — since locking would then lock nothing while
the page said locked and the device chimed. Its label says so ("No connected
remote plugin honours the lock"). The core counts the input relays whose
plugin announced `input_lock`, each one leaving the count when its connection
ends whatever the cause, and publishes `input_lock_available` on the same
stream (**omitted** while none is connected). A locked padlock is never
greyed, available or not: a lock must always be removable from the page.

The lock is forgotten when the core restarts, except for the restart an
update provokes, which keeps it (see "Locking the remote" below); a power
cut or a manual restart unlocks.

Every lock change also plays a short **lock sound** on the device, chosen in
the Player card (below): the chosen sound, with its locking or its unlocking
motif. It is
mixed into what plays — the music is never lowered — or plays alone when
nothing is playing, standby included, without waking anything. It follows the
volume and the mute, and is silent while a file is still loading. While the
music is **paused** it plays too: the music branch is held at gain 0 in mpv's
filter chain, mpv is unpaused for the chime and paused again, and a seekable
file is put back at its exact position. A live stream is not seeked, so it
ends up about 1.4 s further behind live, and the listener may hear about one
audio buffer of music at the unpause. Near the end of a seekable file
(remaining less than the chime plus 1 s) no chime is played, since it would end
the file and advance the playlist. A user command during a paused chime (play,
pause, next, seek, stop, source, power…) first ends the chime and puts the file
back, then applies; volume, mute, +10 and the lock commands do not. The
setting `lock_sound` is `none` or one of five sounds `a` to `e` (default `a`),
part of `GET`/`PUT /api/settings`.

The padlock counts in the header's width budget (`headerMode`), like the
sleep timer and standby keys it closes the row with: a header too narrow for
the source icons plus it falls back to the cycle key.

### What Stop leaves on screen

Stop used to empty the Player card. It now keeps the track that **Play would
start**, shown as it was (title, artist, cover) but with nothing playing and no
progress, so the screen answers "what will I hear?". What that is depends on
the source, and Next and Previous follow the same idea while stopped: they
**move that choice without starting anything** (no mpv action, no sound), and
Play then starts what the screen shows.

- **files**: Stop arms the entry that was playing; the end of a pass (repeat
  off) draws the next pass at once and arms its first entry. Next and Previous
  walk the current order (the shuffled one if random is on) and wrap around.
  Turning random on while stopped, or editing the list under random, keeps the
  armed entry at the head of the pass. Loading another playlist while stopped
  arms its first entry. The tags and an embedded cover are read from the file
  itself; a folder cover, when the source has one, comes first. On a share, that
  read can be slow, and a late answer never lands on a track that has moved on.
- **radio**: Stop arms the station, and the screen shows its number and name
  only: the song that was on air, its cover and whatever the plugins said
  about it go at Stop. Next and Previous move to the neighbouring station
  without tuning in. A reshuffle of the station table while stopped follows
  the armed station by its URL, not its number; deleting the armed station
  arms the one now at its number, or nothing.
- **cd**: a known disc that is not playing arms its track (on insertion, on
  Stop, and at the end of the disc, where it is the first track of the pass).
  Next and Previous move it, bounded by the disc, and Eject disarms. The
  MusicBrainz title and cover are looked up while it is armed.
- **any other source** (every third-party one, until it opts in): Stop clears
  the screen, as before. See [plugins.md](plugins.md) for the contract.

A `metadata` plugin sees the armed track only if it asked for it; one that did
not sees nothing playing until Play.

On the console display, line 1 starts with the playback state as one glyph
followed by a space: ▶ playing, ║ paused, ■ stopped (the overlay and
standby screens show none); these are glyphs the console font (Lat15-Fixed16)
actually contains. A running sleep timer adds its minutes at the end of that
line, and the next alarm follows the standby clock (see [On the console
display](#on-the-console-display)).

### Progress bar

Under the track block, a thin bar shows the elapsed time next to the
total duration, both drawn from the pushed `position_s`/`duration_s`.
Four states, and the payload distinguishes all of them:

- **position unknown** (`position_s` absent — a stopped device, standby, a
  stream nobody follows): nothing at all is drawn, not even the elapsed
  figure;
- **position known, no duration**: the elapsed figure alone, no bar —
  a bar with no end to reach would teach nothing, so none is drawn rather
  than one that never fills;
- **duration known too, not `seekable`**: a plain filled bar with no
  handle and no keyboard focus, elapsed time and total duration both
  shown — exactly the Radio France case, where knowing you're 1:27 into a
  4:14 track has value even without being able to jump inside it;
- **duration known and `seekable`**: a real slider (the kit's `Slider`),
  draggable at the pointer over a 44 px tall contact zone around a 6 px
  visual track, and operable by keyboard (arrow keys move by one
  `seek_step_s`, Home/End jump to the ends — captured ahead of the
  slider's own handler, so the step always matches the physical remote's).

`seekable` is a field of its own rather than a deduction from `duration_s`
being known, because the two diverge exactly where it matters: a Radio
France station declares the duration of the song it names on a direct
nobody can rewind, while a plain file carrying no duration tag can still
be sought end to end — mpv knows the position best precisely there. The
bar itself, though, needs both: a file reported `seekable` with no known
duration still falls back to the elapsed-figure-alone state above (no
handle to place without an end to place it against), until a duration
arrives or the position is lost.

**Exactly one `SeekTo` leaves per gesture, at release.** While a finger or
the pointer is down, the fill and the elapsed figure follow it locally —
no command is sent yet; releasing (or a plain click) commits the value
with a single `SeekTo`. After release, the bar holds the value it aimed
for rather than the payload's, until an SSE frame arrives whose
`position_s` lands within one `seek_step_s` of it — without that, the
frame already in flight from *before* the seek would land first and drag
the handle back for an instant, on a page whose whole point is to trust
what it shows. `SeekForward` and `SeekBackward` still exist in the
protocol and drive the physical remote's stepping (see "Physical
remote"); the web page itself sends only `SeekTo`, and — like every seek
command — it is silently ignored on content that isn't seekable: no
error, no overlay. The step, `seek_step_s`, lives in the core rather than
in a key or a button, the same reasoning that already keeps the volume's
step off the volume control itself (below): a remote never has to be
reprogrammed just because the step it sends should now be bigger or
smaller. It is adjustable on its own card of the config page, 10 s by
default and bounded 1-120 s under the same `422`-on-write contract as the
timings described there.

### Transport

Three keys and a dominant Play/Pause: `|◀`, then the large `▶`/`❚❚`
button, then `▶|` — the order of a hi-fi remote and of VLC, previous/next
either side of the frequent gesture. `Stop` and `Eject` sit apart, in
retreat (to the right on desktop, at the end of the row on the phone).

**The trio is centred, not the whole row — and at every width.** All five
buttons used to be direct children of one `justify-center`, so `Stop` — and
`Eject` when the source has a drawer — counted towards the centring and pushed
previous/play/next left by half their width. A flexible spacer of the same
growth on the left restores the middle of the card to the three keys that
matter, and the secondary group's column grows the same way on the right, which
is what holds the trio in the middle.

It carries **no `md:` variant**: a first pass hid the spacer past `md` and
realigned the row to the left, which left the trio stuck against the edge with
`Stop` at the far end — the defect the owner reported on a screenshot. A unit
test asserts the absence of those variants, since the classes are the whole
mechanism and jsdom computes no layout.
Play/Pause is the one filled, round, primary-colored button on the page —
64 px on the phone, 48 px on desktop, larger than the other three keys at
every width — and its icon now actually
follows `playback` (▶ at rest or paused, ❚❚ while playing) instead of a
fixed glyph: the field existed in the payload before this refonte and
simply wasn't read yet.

`playback`, one of `playing`, `paused` or `stopped`, is additive in the
idiom this protocol already uses twice (`InputMessage.held`,
`PluginStatus.stalled`): absent from the JSON when it is `stopped`, so no
existing frame changed shape and an older frame still reads. It is
deliberately *not* a deduction from `position_s` being known, because the
two diverge exactly where it matters — a paused playback keeps its
position, and a stream that is playing may have none at all. The core
computes it at publication from `lecture`, `standby` and a single
`paused` flag, rather than maintaining it along the five paths that stop
playback: one point cannot be forgotten, five sprinkled assignments would
be forgotten at the sixth path added. The MPD server plugin needs the
same field for its `state: play|pause|stop` (see [plugins.md](plugins.md)),
which was the original reason it was added.

**The two seek keys and both volume keys are gone from the web page.**
Decided in this refonte, on the strength of VLC, Deezer and Windows Media
Player having none either: the progress bar (above) and the volume
slider (below) do that work now. `SeekForward`/`SeekBackward` and
`VolumeUp`/`VolumeDown` remain in the protocol and drive the physical
remote (see "Physical remote") — the web page just no longer offers a
button for any of the four. Ten commands remain on the page (standby,
source switch, mute, previous, play/pause, next, stop, eject, random,
repeat); a binding that still expects the web UI to grey
`SeekForward`/`SeekBackward` or expose a ±volume control is stale.

**Below the transport, a second row carries the two play modes**, shuffle
and repeat — new controls, not a repurposing of anything that was
there. Shuffle is a toggle (`aria-pressed`, filled in `primary` when on,
muted when off, the same idiom as the active preset tile's dot). Repeat is
**one button with three states**, off, all and one, in that order and
back to off; it is filled in `primary` as soon as it is not off, and in
the "one" state it carries a small "1" badge, the convention of every
mainstream player, since the icon set has no repeat-one glyph of its own.
Both send the **absolute** form of their command: `SetRandom` with the
opposite of the value the page already holds, and `SetRepeat` with the
*next state of the cycle* after the one the page already holds — never
`ToggleRandom`/`CycleRepeat`, which are the physical remote's own form for
a client with no state of its own to read (see "Physical remote"). Sending
the toggle here too would let two clients that cross a change undo each
other's intent instead of converging on whichever was pressed last.
"Random" means drawing the whole list once, without a repeat, then
stopping — not a dice roll at every track; "repeat all" means starting the
same list over once it ends; and "repeat one" means the playing track
starts over at its natural end, while a manual next or previous still
changes track and the new one repeats in turn. With shuffle on, "one"
wins at a track's natural end, and shuffle only steers the manual skips.
See [plugins.md](plugins.md) for where each source actually implements
them. Both keys are greyed, never hidden, on a source with no finite list
to apply them to (the radio): the user asked to still see that the
function exists, even where this particular source cannot honour it — read
from `has_finite_list`, the capability a source declares for itself (see
[plugins.md](plugins.md)). **And a greyed key never claims to be on**: the
core refuses all four mode commands while the active source has no finite
list, and publishes the two modes masked by that same capability, so
`random` is never `true` and `repeat` is never anything but `off` (and is
then omitted from the frame, like `random` when it is `false`) in a frame
where `has_finite_list` is `false`. The rule lives in the core rather than
on this page because the core is the only party that knows the capability,
and this page is only one of four ways in — the physical remote's keys and
the MPD server's `random`/`repeat`/`single` commands meet the same
refusal, where they used to walk straight past it. Refusing is not
forgetting, though: the two modes are persisted settings of the
**device**, not of what is loaded, so the value comes back untouched on a
source that can honour it, survives a source change and a stop, and is
read back after a restart.

**Buttons the appliance would ignore are disabled or hidden**, never
offered as if they worked:

- in **standby** the core returns without doing anything for everything
  but `Power` and the choice of a source (the first lines of
  `handle_command`), preset tiles included — those buttons used to lie:
  the request left, the server answered `204`, and nothing happened. The
  choice of a source (an icon key, the Source key, the remote, an MPD
  `load`) wakes the device on it (the Source key, which cycles, on the
  **next** source): the active source gets `Wake`, another is switched to
  without waking the one being left, an unknown one leaves the device
  asleep. An MPD `add` never wakes it, whichever source the entry belongs
  to: the MPD plugin emits nothing for it in standby;
- `Eject` is **hidden outright** rather than merely disabled when the
  active source declares `can_eject: false` (`SourcePlugin::can_eject` —
  see [plugins.md](plugins.md)); the page never compares `source` to
  `"cd"`, a plugin name coming from `plugins.toml` and free to change
  without anything here noticing. It is a capability of the **source**,
  not of what is loaded: the CD player answers `true` with an empty tray
  too, since that is exactly when one opens it. `can_eject` is
  remembered on the same schedule as `preset_count` below: forgotten on
  a source change and on standby, kept on a stop.

`PlayPause` and `Stop` are still offered unconditionally outside standby.
That used to be for lack of knowing whether anything was playing — the
payload said nothing on the subject before `playback` existed — and it no
longer is, yet the rule hasn't been revisited on the strength of it,
deliberately: hiding *asserts* the action doesn't exist, and `Stop` on a
stopped device is a legitimate no-op rather than a non-existent one. A
state not yet received (the fraction of a second before the first frame)
disables nothing: the remote opens usable, and the first frame corrects
it.

While something plays, one frame goes out every second carrying a fresh
`position_s`, on top of whatever else changed; nothing goes out for this
reason alone at rest, since deduplication already discards a frame
identical to the last one and a stopped or standby device has no position
left to advance. A transient `overlay` in flight (ignored by the SPA, see
above, but relevant to the physical display and to the timings on the
config page) rides along untouched by this ticking.

### Volume

A horizontal slider, 0-100, the speaker icon on its left and the value in
percent on its right — no more `−`/`+` buttons, on either width. The icon
**is** the mute toggle (`aria-pressed`, a barred-speaker glyph when
muted): that's where the ear looks for the volume control in the first
place. Muting dims and strikes through the percentage figure and shows a
"MUTED" badge, but keeps the number itself legible — it's the value that
comes back once mute is lifted, same as before.

The slider moves in steps of 5, like the physical remote's volume keys. It
sends `SetVolume` while the thumb is dragged, at most every 150 ms, plus
the final value at release (the progress bar above, built on the same
kit `Slider`, still sends once, at release). Sends go one POST at a time:
while one is in flight only the newest value waits, so a burst never
queues and the last value always wins. The figure follows the pointer
locally, and the thumb holds the released value until the echo of that
final send; the echoes of the intermediate sends are recognised as such and
do not pull it back, another source (the remote, an MPD client) releases it
at once, and a 2 s backstop releases it if no echo ever comes. Keyboard:
arrow keys move by 5, Page ↑/↓ and Shift+arrows by 10, Home/End jump to the
ends — this is what makes the slider's own `role="slider"` sufficient for
accessibility, without a pair of ± buttons alongside it. A value off the
grid (an MPD client's `setvol 33`) is shown as is, and the next key lands
on the grid: from 33, the arrows give 35 and 30, Page ↑/↓ give 40 and 20.
`VolumeUp`/`VolumeDown`, with their hold-to-repeat cadence from
`GET /api/settings`, remain the physical remote's gesture (see "Physical
remote" and the config page's volume-hold card); the `SetVolume` the
slider sends is the same absolute command the MPD server plugin's
`setvol` already used (`ritornello-proto::Command::SetVolume`) — no
change on the core's side.

### Presets

A tile is a number and, when known, a name — a 56 px row on the phone,
48 px on desktop, the one matching what's playing filled in `primary`
with a trailing dot. On the tiles, the one matching **what is playing**
is highlighted: the preset for the radio, the track for the CD. The
active source is what declares it (the `preset` field of its frames, see
the protocol) — the core never interprets what `Select(n)` was supposed
to mean — and it goes out as soon as nothing is playing anymore.

The name comes from `GET /api/presets`, a read-only route added in this
refonte: it serves, as-is, the `Catalogue` the core already keeps for the
physical displays (`presets_par_source`, built from the `Preset` entries
each source declares in its `presets` frames) — no new protocol payload,
just an HTTP window onto one the core already held.

    curl http://<host>:8080/api/presets
    {"sources":[
      {"name":"radio","presets":[{"index":1,"name":"FIP"}]},
      {"name":"cd"}
    ]}

A source that doesn't enumerate its presets (the CD player, an aux input)
has no `presets` field at all, rather than an empty list — the page falls
back to bare numbers for it, same as `preset_count` below already does.
The SPA loads the catalogue once on mount and reloads it whenever the
active source changes (the SSE stream says so, nothing is polled for
this); a failed load keeps the previous names rather than blanking the
tiles, since a passing outage shouldn't un-name a station.

The tiles are not hardcoded to nine keys: the active source also
declares, in `preset_count`, the **highest preset number it is currently
using** — stations for the radio, tracks for the CD — not a literal count
of how many exist, and the page shows only the numbers up to that
ceiling. The distinction is usually invisible: through the admin pages
presets are numbered contiguously (1..N), so the ceiling and the count
coincide. A hand-edited, sparse configuration breaks that
equivalence — two stations at presets 1 and 40 declare
`preset_count: 40`, and the console display then reads "RADIO  1/40" —
which is the field doing exactly what it promises, not a bug. Absent
means the source says nothing on the subject, so the page falls back to
the historical 1-9 layout rather than being disarmed by a source that has
not been updated; `Some(0)` is a distinct, meaningful answer ("nothing to
number", an empty CD tray — an empty grid under the title, no tile and no
count). The remembered count is forgotten on a source change and
on standby (the newly active source re-declares it on activate/wake) but
**not** on stop — a stopped radio still has its stations. In standby the
grid takes its count from the catalog (`/api/presets`, kept in standby)
for the active source — empty when it lists none — so the tiles stay
visible, disabled.

Past the ninth preset, bare digits cannot reach further: the physical
remote's **`+10`** key, once bound, accumulates a tens offset held by the
**core**, cumulatively (each press adds 10), wrapping back to 0 once it
passes the last useful decade (`(count / 10) * 10`, so a count of 20
still lets `+10 +10` then `0` reach preset 20; with no known count, the
offset saturates instead of wrapping) — the web page has no `+10` button
of its own, it reaches the same numbers through its own `<`/`>` page
arrows, described next. It is shown as `+NN` through the same overlay
slot as the volume/mute overlay, but its own deadline: the config page's
`tens_window_ms` setting, 5 s by default and independent from the
volume/mute overlay's own `overlay_ms` (see the config page section
below). The `+NN` overlay lasts exactly as long as the offset stays armed
— not an arbitrary display duration, since that equality is what
guarantees a digit is never composed blind. A further `+10` within that
window extends it rather than starting a new one. The next digit
(`Select`) consumes the pending offset — effective number = offset +
digit — and clears the overlay; any other command abandons a pending
offset outright, since pressing, say, a volume key mid-sequence is a
change of mind, not a step of it. An offset that pushes the selection past
255 (the ceiling of a source's numbers) selects nothing, rather than landing
on the last preset.

Key **`0` is worth ten**, so a decade covers `offset + 1 .. offset + 10`:
1-10, then 11-20, then 21-30. `0` alone picks preset 10, `+10` `0` picks 20.
It used to select nothing at all — a key inert until another had been pressed
first — and a decade then ran 10-19, which put preset 10 out of reach of the
bare digits. The owner asked for pages of ten starting at 1; since the physical
remote and the web grid must name the same groups, the change lives here rather
than in the page alone. The last useful offset is therefore
`((count - 1) / 10) * 10`: with twenty stations that is 10, whose decade covers
11-20, where the previous reading needed an offset of 20 to reach station 20.

The web page mirrors the same decade window **locally**, through two
`<`/`>` arrows in the card's header (shown once the count exceeds
ten), around a "11–20 of 23" window, instead of a `+10` button: page k is `10k+1`
to `10k+10` — the same boundaries as the core's offset, so both interfaces
agree on what "the same page" means. Not six or twelve tiles for layout's sake, either: the keypad has
ten digits, and that is what fixes the size of a page. Unlike the core, the page does **not** wrap:
`<` is disabled on the first page and `>` on the last, and there is no
auto-return to page 0. The physical remote wraps because it has a single
key and no way back, so wrapping is its only way to reach everything; a
pair of arrows has a way back, so wrapping would just be gratuitous and
confusing. Picking a preset does not change page either — trying several
presets from the same group should not require paging back each time.
The browser always sends the absolute number to `Select`.

**The page follows what is playing.** On arrival and whenever the
highlighted preset moves to another decade — the infrared remote's
`+10`, another browser tab, a CD stepping from track 9 to 10 — the tiles
place themselves on the page containing that number. Without it the page
asserted 1-10 while station 24 played, and the highlight that answers
"which preset are we on" was only visible after paging to it by hand. The
number is clamped to the last non-empty page, so a source declaring a
preset beyond its own count cannot open an empty page. With no preset
declared, a **count** change (another source, an ejected disc) resets to
page 0 — that is what carries the "changing source returns to the first
page" guarantee. A plain stop does not move the page: the count survives
a stop, and so does the page. Paging by hand survives every frame that
changes neither the preset nor the count.

**Two ways to lay the card out.** A button at the end of the card's header
switches between the pages and a **list**; it is always there, whatever the
number of presets. The list shows every preset in one column inside a frame
that scrolls by itself (it never exceeds 60% of the viewport height or 32 rem);
it brings the playing preset into view by moving **that frame only**, never the
page, and leaves it where it is when the row is already fully visible. In the
list the arrows and the "11-20 of 23" window are hidden: they belong to the
pages, which stay 1-10, 11-20, ... tied to the remote's keypad and its `+10`
key. The choice is remembered per browser in `localStorage` under
`ritornello.presets.layout` (`pages` or `list`; anything else, or a storage
that throws, reads as `pages`), never on the server.

**Swiping turns the page.** On a touch screen or with a pen, in the paged
layout only, a horizontal swipe over the card does what the arrows do: left is
the next page, right the previous one, with no wrap at either end. It counts
from 50 px of travel when the move is at least twice as long horizontally as
vertically. The card declares `touch-action: pan-y pinch-zoom`, so the browser
keeps vertical scrolling and pinch-zoom for itself (and cancels the gesture,
which aborts the swipe) while horizontal moves reach the card. A swipe never
selects the tile it started on: a click arriving within 500 ms of its end is
swallowed. A mouse does not swipe; it has the arrows.

### Navigation

**From `md` up**, the top bar carries the brand, a link to the config
page ("Configuration"), one to the system page, and one per plugin with
an admin backend, in the order `/api/status` reports them (so, of
`plugins.toml`) — unchanged from before this refonte.

**Below `md`**, the top bar is replaced by a fixed bottom tab bar, four
entries whatever the number of plugins: **Listen** (this page),
**Plugins**, **System**, **Settings** (the config page, under its short
label). Tapping "Plugins" opens `/plugins/`, a list of every plugin with
an admin page — same order and the same connected/unavailable badges as
the config page's own table — **or**, when exactly one plugin has an
admin page, that page directly: a one-entry list would teach nothing a
direct link doesn't. The route exists either way; nothing on desktop
links to the list itself, the top bar already shows each plugin.

![The radio plugin's administration page, reached from the "Plugins" tab: reorderable stations and directory search](captures/radio-admin.png)

Icons throughout the remote, the volume, the transport and the
navigation come from `@radix-icons/vue` (already a dependency, for the
theme toggle); the handful Radix doesn't have — eject, standby — are
small hand-drawn stroke SVGs in the same 15 px grid, kept next to the
components that use them (`components/icons/`). The admin pages of
individual plugins are untouched and keep their own glyphs.

## Physical remote

If a key does not respond, open `http://<host>:8080/plugins/generic-input/`,
pick the device from the list (a device just plugged in appears on its
own within five seconds; "Refresh" lists it at once), click "Learn" on the
action's row, press the key, then "Save". No
restart is needed: the table is re-read on every key press. To start from
a base, load the `mce` or `keyboard` preset.

The "press a key" prompt is a **dialog**, naming both the action and the
device it is listening to, and it waits half a minute — long enough to hunt
for the right key on an unfamiliar remote. Escape, the veil, the cross and
"Cancel" all give up on it, and all cancel the listening session on the
device rather than just closing the box. Its checkbox **adds** the captured
code to the ones already on that row instead of replacing them, which is
how one action ends up answering to several keys of the same device — that
remote's "OK" and its "Play" both driving play/pause, say.

One code on two actions is the mistake the page will not let you save: both
fields turn red **as you type**, each naming the other action, and "Save"
stays out of reach until one of them lets the code go. The plugin refuses
such a table anyway; the page merely says so before the round trip rather
than after it.

Two of the table's rows are the **toggle** form of the two play modes,
"Shuffle" and "Repeat" — bound like any other action, and sending
`ToggleRandom`/`CycleRepeat` rather than the web remote's absolute
`SetRandom`/`SetRepeat` (see "Transport" above): a physical key has no
way to know the current value of the mode it moves, only to step it, and
the one "Repeat" key steps through the same cycle as the web button, off,
all, one, then off again.

**Locking the remote.** One more row, "Lock (long press)", binds the key
that locks and unlocks the remote: holding it for two seconds sends
`ToggleInputLock`. It is a **hold** rather than a press so that a stray
touch cannot lock the device, and no preset binds it by default — the owner
picks the key with "Learn" like any other. While locked, the plugin ignores
every other key; only this long press still gets through, so the remote can
always be unlocked from where it is held. The device answers on the
displays with a LOCKED / UNLOCKED message (the console's included), and on the web page with the padlock (see "The
remote lock" above). A key refused while locked is not met with silence
either: its press shows LOCKED again (the plugin sends `InputLockRefused`, at
most once every 3 seconds, whatever the device, so a remote drummed on does
not re-arm the message or bother the core on every key: LOCKED stays up while
keys keep coming, and goes the overlay duration after the last refusal sent),
in standby too, without the lock sound and without
changing anything; its autorepeats and its release say nothing. The lock is forgotten when the core restarts, except for the
restart an update provokes, which keeps it (the core writes it to `state.json`
on every change and reads it back only then, as it does for the sleep timer);
a power cut or a manual restart unlocks. While the remote is locked, this page
shows a "Remote locked" banner at its top saying how to unlock it, so keys
tested there and ignored are not taken for a broken remote.

**A row per installed source, appended at the end of the table.** Below
the fixed actions, the page lists every source the core currently
announces (the same list the "change source" key cycles through), each
bindable to a key of its own — "jump straight to the radio" rather than
cycling to it. A source bound this way but later **uninstalled** — its
plugin removed from `plugins.toml`, or simply switched off — keeps its row
rather than disappearing from the table: dropping it silently would erase
the binding itself the next time the page is saved, telling the operator
nothing about why their key stopped working. Such an orphan row is labelled
as such (the source's name, marked "not installed") and remains fully
editable — its code can still be cleared or reassigned — it is only the
source it names that is gone.

## Sleep timer and alarms

Two radio-alarm-clock gestures: falling asleep to music — a countdown at the
end of which the device goes to standby, without cutting off abruptly unless
asked to — and waking up to it — recurring alarms, set like a phone's, which
take the device out of standby and may arm a sleep timer of their own ("wake
me at 7, turn off at 8"). The core owns both (`core/sleep_timer.rs`,
`core/alarms.rs`); the page and the displays only show what it publishes.
None of it has run on the Pi yet: see [What has not been
verified](installation.md#what-has-not-been-verified).

### The sleep timer key

A key in the Player card's header, **beside the standby key**: both act on
the whole device rather than on what plays. At rest it is a moon. While a
timer counts down it reads the time left, counted down **in the browser**,
once a second, from the deadline the core pushed
(`sleep_timer.ends_at_unix_s` in the `GET /api/player` frame): the core
publishes the deadline when it changes and never a frame per second for the
timer alone. The countdown therefore reads the **device's clock**, not the
browser's: every `/api/player` SSE frame carries `device_unix_ms`, stamped
when the frame is sent, and the page pairs it with the moment it received
the frame to know how far the device's clock is from its own. It is needed
because the Pi has no real-time clock: DietPi sets the time from NTP at boot
and then once a day, so between two syncs it drifts, and a browser whose
clock differs used to show, say, 2:23 on a 2-minute timer while the device
still went to standby on time. Past the deadline the key reads what the device is doing instead
— "After this track" while it waits for the end of the track, "Fading out"
during the fade.

A click opens the menu, a dialog of the kit (which has no dropdown menu): the
end mode first, then the duration. The keys **5, 15, 30, 45 and 60 min**
start nothing: each only **fills** the field below them (and gives it the
focus), so "15" can be corrected to "20" — the owner's choice of a starting
point over a one-click start. The key matching the field reads as pressed.
The field takes a **whole number of minutes from 0 to 600**, the core's own
bounds (below), and its **Start** button or Enter starts the timer, replacing
a running one (including one an alarm armed). **0 is a timer**, due at once:
it is how "end of track" is asked for with less than a minute of the song
left (the device then waits for the track to change, within the usual
five-minute cap). Anything else (empty, 601, 2.5) leaves the button disabled
and sends nothing; the field reads `customMinutes` (`components/sleepTimer.ts`),
where both bounds live. The alarm dialog keeps its own minimum of 1
(`ALARM_SLEEP_MIN`). The field is empty at each opening. While a timer runs, **+15 min** and **Cancel** come first. The mode
is **remembered**: the menu opens on the mode of the last timer started
**from the menu** (an alarm's own timer does not change it), which
the core keeps in `state.json` (`settings.sleep_timer_mode`, default `fade`,
served by `GET /api/settings`). Starting a timer is what records it; a `PUT
/api/settings` never overwrites it, so saving another card cannot reset it.

The key is **disabled in standby**: there is nothing to put to sleep, and the
core drops the three timer commands there like every command the standby gate
does not let through. The commands themselves, for a script:

    {"cmd":"SetSleepTimer","arg":{"minutes":30,"mode":"end_of_track"}}
    {"cmd":"ExtendSleepTimer","arg":15}
    {"cmd":"CancelSleepTimer"}

`mode` is `immediate`, `fade` or `end_of_track`. `minutes` runs from 0 to
600 (0 puts the deadline at now); an alarm's `sleep_after` stays 1 to 600. A
`SetSleepTimer` outside the bounds is ignored (no timer, mode not remembered). `ExtendSleepTimer` with no timer
running, or with 0, does nothing, and never leaves more than 600 minutes to
run: past that it extends up to the ceiling only.

### What happens at the deadline

The device goes to **standby exactly as the Power key puts it there** — the
source deactivated, the player stopped, `standby` persisted. If nothing is
playing at the deadline (paused, stopped), that happens at once whatever the
mode. Otherwise the mode decides:

- **Immediate** — standby at the deadline.
- **Fade** — the volume goes down to zero over **10 s, in 20 steps of
  500 ms**, a straight line from where it was; then standby. The steps are
  written to mpv only: they are not persisted and show no volume overlay, so
  the stored volume stays the one from before the fade, and mpv is set back to
  it once the player is stopped. The next listening starts at the level it
  left, never at zero.
- **End of track** — the device keeps playing until the playing track ends,
  then goes to standby **at once, with no fade**: the fade would be heard over
  the next track. It waits **5 minutes at most**, after which the track is cut
  short by a fade as above. Which source will be playing is not known when the
  timer starts, so the choice is made at the deadline: a stream with no title
  at that moment has no track to finish and fades at once. What counts as the end of a track: mpv moving to the next entry or
  chapter of finite content (files, CD); the end of the content itself,
  whether or not another pass would start; a new ICY title, different from the previous one; a changed title
  from the file's tags or from a `metadata` plugin. A track the user skips to
  on the CD is not the end being waited for: the wait goes on to the next
  natural change, or the cap. The cap reached while nothing plays any more
  goes straight to standby.

### Touching the device while it winds down

**During the fade**, an ordinary command **cancels neither the fade nor the
timer** (the owner's decision): it is applied, the fade runs to its end and
the device goes to standby. In detail:

- a volume key, the slider, MPD's `setvol` — change the volume **to
  restore** (persisted, overlay shown as usual), not the level going down:
  the ramp never climbs back up;
- Mute — mutes, and the fade goes on;
- Play/Pause, Stop or Power — **standby at once**, at the volume to restore;
- a source switch — happens, and the fade goes on over the new source.

Only the timer's own menu stops the wind-down — Cancel, +15 min (counted
from now) or a new timer — and each sets the volume back.

**While waiting for the end of the track** the volume is untouched, so there
is nothing to restore. Play/Pause, Stop or Power put the device in standby at
once. A source switch keeps waiting, on the new source and under the same
cap; the first title the new source announces names the track already playing
and is not a boundary. The menu can still extend (from now) or cancel.

A manual entry into standby always ends the timer.

### Alarms card

A card of the config page: one line per alarm, phone-style, in time order —
the time, the days, what it plays, and an **on/off switch** right on the line.
A click on a line opens its dialog; "Add an alarm" opens the same dialog on a
new one (weekdays at 07:00, resume, volume 30). Deleting is done from the
dialog. Each alarm has:

- a **time**, hour and minute, in the device's local time and written in its
  12/24-hour form (the [Date and time](#date-and-time) setting). No zone is
  shown or asked: the device already has what it needs to set its clock, and
  shows it in standby;
- its **days**, at least one — a one-shot alarm is out of scope, and the
  dialog refuses to save with no day ticked. The days are listed **Monday
  first**, in every language;
- what it **plays**: "Resume" (what the Power key would do) or a named
  source (what choosing that source in standby would do — the radio replays
  its last station). A source the alarm still names after its plugin was
  uninstalled stays offered, so opening the alarm does not silently
  retarget it. There is **no preset**, by the owner's decision: a preset is
  only a number whose meaning the radio alone knows, and it moves when the
  stations are reordered;
- a **volume**, applied at once when it rings;
- an optional **turn off after** N minutes (1 to 600) and its end mode,
  which arms an ordinary sleep timer when the alarm rings — visible,
  extendable and cancellable as if started by hand.

The alarms are settings (`settings.alarms` in `state.json`), written through
the same `PUT /api/settings` as every other card: the switch and the
dialog's Save send the **whole** settings with the new list in it, the way
the other cards save — so they also carry another card's unsaved edits. The
list on screen is what the core accepted: a refused write leaves the line as
it was. The `PUT` replaces the list (a body without `alarms` empties it) and
answers `422` with a translated message for an hour outside 0–23, a minute
outside 0–59, no day, a volume outside 0–100, two alarms sharing an `id`, a
sleep timer outside 1–600 min, a source alarm without a name, or an alarm
that does not read at all. One alarm in the wire form:

    {"id":1,"enabled":true,"hour":7,"minute":0,"days":["monday","friday"],
     "target":{"kind":"source","name":"radio"},"volume":30,
     "sleep_after":{"minutes":60,"mode":"fade"}}

`target` is `{"kind":"resume"}` for "Resume"; `sleep_after` is absent when
off. An `alarms` that is not an array is refused the same way. Reading
`state.json` is tolerant **alarm by alarm**: one that does not read
(hand-edited, or written by a later version), or that breaks one of the
rules above — the same rules, not a copy — is dropped alone with a warning,
rather than taking the all-or-nothing path that would reset every other
setting; of two alarms sharing an `id`, the later is dropped. The remembered
timer mode and the alarms' record of their last firing are tolerant in the
same way: a value this core cannot read is the default (`fade`, no record).

### When an alarm rings

- If the device is **playing** — awake and not paused, **even muted** — the
  alarm does **nothing**: no volume, no source, no timer. An alarm never
  interrupts a listening, and one that falls during a sleep timer's fade or
  wait finds the device playing.
- Otherwise it first **cancels a running sleep timer** — one set the night
  before must not put the device back to sleep minutes after it woke, and a
  fade whose playback ended must not keep ramping under the alarm (its volume
  is set back first, as Cancel does). Then it **unmutes**, applies its
  **volume** (persisted, as if set by hand, with no overlay), and plays its
  target:
  - **in standby** — "Resume" is the waking half of Power; a source is
    woken on directly;
  - **awake, paused or stopped** — "Resume" is a Play (the pause resumed,
    or the armed track started) — **never Power**, which would put the
    device to sleep; a source is a Play if it is already the active one,
    otherwise a switch to it, as a manual selection would do.
- If after that wake or switch nothing plays — a source whose arrival plays
  nothing, like the CD with its default "on arrival: nothing" — the source
  is asked to play as the **Play key** asks it: an alarm is meant to wake to
  music. A source that already plays on its wake gets no second request.
- A source that is not wired (plugin absent or refused) falls back to
  "Resume". A CD alarm with no disc behaves as choosing the CD by hand and
  pressing Play does: nothing plays, and the display says there is no disc.
- Last, the alarm's sleep timer, if it has one, is armed.

Each step is best effort: one that fails is logged and the next still runs,
so an mpv that misses the unmute does not cost the wake.

**Once per minute, never twice.** The core checks the alarms one second past
each minute boundary, on an absolute deadline recomputed after each check —
never an interval, which drifts and can skip a whole minute. A check that
runs late in its minute still rings it; a second check in the same minute
rings nothing. An alarm rings at most once per **local day-minute**: the
firing minute is recorded (in `state.json`, before the alarm acts, so a
restart meanwhile cannot ring it again), and a minute rings only if it is
later than the recorded one **and** another local minute — the autumn change
repeats an hour, and an alarm inside it would otherwise ring twice. A
recorded minute more than one minute **ahead** of now is treated as stale
(written while the clock was wrong) rather than silencing every alarm until
that date. Several alarms due in the same minute: the first in the list
rings, alone. A minute the device slept through (a power cut, a crash, the
clock jumping forward) is not caught up — with one exception, below. In the
same way, an alarm set inside the hour the spring change skips (02:30 where
the clock goes from 02:00 to 03:00) does **not** ring that day: that local
minute never exists.

`next_alarm` in the player frame — `{"weekday":"monday","hour":7,"minute":0}`
— is the earliest enabled alarm strictly after the current minute, within the
coming week; it moves on at each minute check and with each change of the
list.

### Across an update restart

A restart of the core loses the sleep timer, by the owner's decision —
**except the restart an update provokes**, so that an automatic update at
3 a.m. does not leave the device playing all night. It is the restart
described under [Automatic update policy](#automatic-update-policy) (the
installer's marker or the rollback's report, still fresh):

- the timer is written to `state.json` (`sleep_timer`: the deadline and the
  mode) whenever it changes. A deadline still ahead is re-armed for what is
  left of it; a deadline passed meanwhile sends the device **straight to
  standby**, without waking first. A timer that was already waiting for the
  end of a track or fading is written with the moment of writing as its
  deadline, so it always reads as expired;
- an alarm whose minute fell **while the device was being updated** rings
  at once, once, under the usual rules (nothing if the device plays). The
  minutes looked at run from the update's own instant up to and including the
  minute the restart ends in, but **never more than 15 minutes back** — a
  minute counts only if it starts inside that window — so an update stuck
  for an hour does not ring an alarm an hour late. Several due: the latest
  rings, alone. The alarm wins over "the device stays as it was";
- the remote lock, written to `state.json` on every change, comes back as it
  was, so a remote locked against a child is not unlocked by a 3 a.m. update
  (see "Locking the remote" under the physical remote).

Every other start — a power cut, a crash, a manual restart outside that
window — drops the timer and the lock, and catches nothing up.

### On the console display

The console shows both, each as an addition to an existing line that is left
out whole, never truncated, when it would pass twenty columns:

- **in standby**, the next alarm follows the clock on line 2, in the
  device's 12/24-hour form: `07:12  A Mon 07:00`. Without a clock (system
  time not set yet) the line stays empty: an alarm with no time beside it
  would be a puzzle;
- **while a timer runs**, line 1 ends with the minutes left, rounded up:
  `▶ RADIO  3/12  Z 10m`. While waiting for the end of the track it counts
  down to the 5-minute cap, and during the fade to the fade's end. An
  overlay hides it like everything else.

`A` and `Z` are plain letters and the day names are English three-letter
abbreviations: the console translates nothing (everything else it writes
reaches it already translated) and its font, Lat15-Fixed16, has no bell nor
moon. The countdown is computed by the console from the deadline; its
ten-second heartbeat (see [Date and time](#date-and-time)) now also runs
while a timer is set, and writes only when the minute changes.

## Config page

The former status page is now the **config page**, at
`http://<host>:8080/config` — `/status`, its historical URL, redirects
there, so existing bookmarks and links keep working. It opens on
self-update and plugin management (below), then the audio output and
language pickers, the rest of the settings cards described here, and the
recent error log. The Alarms card is described with the sleep timer, under
[Sleep timer and alarms](#alarms-card); the Equalizer card [below](#equalizer-card). Every plugin — its connection state, its admin link,
and now whether it is declared, installed or neither — lives in the
plugins table, not in a separate list.

A **sticky table of contents** sits alongside the cards (from the `lg`
breakpoint up): the entry for the section currently scrolled into view is
highlighted — an `IntersectionObserver` watches each section against a
band at the top of the viewport, and the first section still visible
there wins, so the highlight tracks what's actually being read rather
than whichever callback fired last. Clicking an entry scrolls smoothly to
its section.

### Update card

Backed by `GET /api/update`. It opens on one line: never checked, no release
published yet, only prereleases published, up to date **with the newest
release, by its number**, or an update available (the installed and the
offered version, in that order, so a reader notices if they were ever
swapped).

Under it, the version of the core that runs, read from the core's own row,
which the core fills from its own version even before any check: the number
does not wait for GitHub. It is the System page's version line, same label key
(`system_version`, "Core version") and same number, since both read the core's
own version. Every component keeps its own number, so a release that does not
ship the core leaves that number behind: the line then says the release did
not change it. `release_version` and `release_url` name the newest release
read, never the one carrying the core, and the notes link opens that one.

**"Only prereleases published" is a sentence of its own and not a shade of
"no release published yet."** The two differ in the one way that matters to
whoever reads them: this one names a switch that reader owns. A device whose
"Offer prereleases" switch is off, reading a repository whose only published
release is a beta, used to be told nothing was published — a statement about
the repository, and a false one, which also hid the single gesture that would
have changed the answer. A **draft** still reduces to "no release published
yet", and cannot be told apart from an empty repository from the device's
chair: GitHub lists drafts to a reader with push access alone, and this core
polls with no token.

An error from the last check, and a one-off note naming what a
just-finished install placed, show below it when there is one — **except
for the core**, whose install ends this process before it can write that
note, so the page comes back reading "Never checked" until the next check
(the automatic run for that day has already been counted, so on an
unattended device that is the next night; **Check** answers at once at any
time).

**A switched-off plugin's row shows the version, origin and kind read from
its binary, without running it.** The core reads a small block of data embedded in
the file, as bytes (see [The manifest block in your
binary](plugins.md#the-manifest-block-in-your-binary)). A binary built before
that block existed shows `?` until it has been installed once by hand; a third
party's binary without a block always shows `?` while it is switched off.

A note that a rollback happened is read once, at process start, from the
report the rollback service leaves behind. It is **not** limited to that
run: the report is never deleted, so the note stays until a core update
this device actually keeps supersedes it — a device that was reverted and
never updated again is still running the reverted version, and that is
still the last thing that happened to it. Two sentences and not one: a
rollback that put everything back says so, and one that restored nothing,
or failed on part of what it tried, says *that* instead. The second case
leaves the device down on purpose (the unit does not restart a service it
could not repair), so the sentence has to be the honest one when the
operator finally brings it back by hand. See
[Automatic update policy](#automatic-update-policy) and
[installation.md](installation.md#enabling-automatic-updates-once-by-hand)
for what it can and cannot write.

**Check** asks GitHub for the list of releases — one small JSON document
per repository it consults, this project's own first and then up to sixteen
others (see [Update sources](#update-sources)), all asked at once under one
20-second deadline so that one slow stranger costs only its own rows — and
downloads no archive. **Configure sources** on the same card opens the list
of those repositories. **Install** opens a confirmation dialog listing every
component, pre-ticking the ones out of step with what a release offers,
except a third-party plugin (its own repository decided that, not this
one) and a component already known to need a manual step. Leaving the
core unticked while an update is offered for it warns on every other
ticked row: installing a plugin without the core it was built against
risks the protocol refusal described in
[plugins.md](plugins.md#writing-a-plugin-of-your-own) — this warning
comes first, that refusal is the backstop if it is ignored. Confirming
installs only the ticked names; installing the core ends the process so
systemd starts the replacement (see the paragraph below on what that does
to the device's power state), installing a plugin stops and relaunches
only that plugin.

**A break is judged before anything is downloaded.** Each plugin row
carries a second line, its *fit*: how that plugin's wire contracts sit with
the core it will meet (the offered core when the core is ticked or no core
update is on offer, the running core when the core is left unticked).
Compatible says nothing; limited says which features are inactive; refused
says which contract differs. The versions come from the `contracts` of the
`catalogue.json` of the release that carries each component's archive. A
component whose release publishes none is **not installable from the
device**, its switch is disabled and the row says why (installing by hand
remains possible).

When the offered core breaks the wire, ticking it shows a banner: the
plugins left unticked, or not updated by this release, will be refused until
they are updated, and the plugins that would be refused are listed. The
list is recomputed as ticks change. Each row warns on its own:

- a plugin that will be refused if left as it is, judged from its **running
  announcement** (`installed_with_core`, not from what the release offers: a
  third-party plugin the release does not touch, or a plugin whose installed
  binary the new core accepts, is told apart);
- a plugin ticked while the breaking core is not, which the running core
  will refuse unless the core is updated too. The core installs anyway if the
  owner leaves a dependent out: this is a warning, not a veto.

Confirming a ticked breaking core installs the compatible plugins first,
then the core with its ticked dependents in **one** request, so that no
moment leaves the old core facing a new plugin. If preparing any member of
the group fails, nothing of the group is placed and the page names the
member and says the rest waits; room is checked for the group's total, and
the group's failure is the one the page shows. See
[installation.md](installation.md#a-breaking-core-is-installed-with-its-dependents)
for the sequence, the rollback and what the device does not do at night.

### Automatic update policy

Four settings, backed by `GET`/`PUT /api/settings`: **Off** (default —
a device that starts phoning home because it was updated is not a
behaviour to inherit silently), **Check** (a silent daily or weekly
check, updating the row above without installing anything), **Check
and install** (the same check, followed by installing whatever it found
out of step in the official release), and **Check and install,
third-party plugins included** (`check_and_install_all`, which also updates
the third-party plugins and language packs already on the device from the
repository each came from). An hour (0-23, 3 by default) and a cadence — daily, or
weekly on a chosen day — decide when: once past that hour, on each day
or each week that has not already run one, so a device that was off
exactly at that hour still gets it once it comes back, rather than
waiting for the next cycle.

The hour is counted in the **device's** time zone, not the browser's, and a
Raspberry Pi image often ships set to UTC. When the two zones' **names**
differ (UTC's aliases count as one zone; two zones that happen to share an
offset today still differ), a sentence under the hour input names the device's
zone and the browser's, and converts the configured hour into the browser's
time, instead of letting an owner believe "3" means 3 in the morning where
they sit. The warning only informs: the hour is saved as typed, and the zone
is changed from the [Time card](#time-card) of the System page.

An automatic install only ever touches a component the device **already
has**, running or switched off: under no setting does it introduce a plugin or
a language pack the device does not have, and the first three never touch a
third-party component at all (see [Third-party plugins](#third-party-plugins)
below). It can restart the core and any plugin it updates, the same as a
manual install. A switched-off plugin is updated at night under the same scope
rules and stays switched off: the new binary runs when it is switched back on.
One whose version is unknown is still left alone.

**It never installs a major update.** When the offered core breaks the wire
(another bootstrap or contract major), the night run leaves out the core. It
never installs a plugin the running core would refuse either, break or not;
the plugins it accepts are still installed. The update card then says that a
major update waits for a manual gesture and lists what the new core would
refuse, and the dialog installs the break as one group (see [Update
card](#update-card)). This holds only for a core that carries it, and every
core published so far predates it: such a core installs whatever is out of
step, the core included. So the first break (`PROTOCOL_VERSION` 1 to 2) **will
be installed unattended and ungrouped** by a device on "Check and install" or
on "Check and install, third-party plugins included", at its first scheduled
run after that release is published, with a rollback that restores the core
alone. Before publishing that release, set every device's policy to Off or
Check, then install it with `ritornello-install` or a watched Install (see
[installation.md](installation.md#what-has-not-been-verified)).

**The fourth setting has a price on rollback.** The value is written to
`state.json` as `check_and_install_all`. A core older than the one that
introduced it — reached by a rollback, or by a channel switch that installs an
older core (unticking "Offer prereleases" once a stable release older than
this version exists) — does not know that name, and its loader has no repair for an
unknown policy: it discards the **whole** file and starts from the defaults,
so the volume, the language and every other setting are lost along with the
policy, which comes back `off`. A core of this version or later, rolled back
from a still newer one, rewrites an unknown policy name to `off` and keeps
everything else (`state::load`); damage anywhere else in the file still
resets everything, as before. Either way the device stops updating by itself
until its operator picks a policy again.

**It also never installs the same version twice by itself.** The device
writes down, per component, the version of the archive an automatic or
manual install last placed, and keeps that note across restarts. Without
it, a core release that does not start would be installed, fail, be put
back by the rollback — and be installed again the next night, and every
night after, until a newer release appeared. Two consequences of that
note are worth knowing:

- **Install** on this page is never affected. Ticking a component the
  automatic policy has given up on installs it, which is also the way out
  if that note is ever wrong;
- a plugin whose new binary **died before announcing itself** has no
  known version, which normally keeps the automatic policy away from it
  for good. A version this device placed is one it may replace, so the
  next release repairs it on its own — at the cost of one *successful*
  placement per released version, never one per night. An install that
  fails before the files are placed (no room, a bad checksum, the
  privileged step refused) writes nothing down and is retried the next
  night, exactly as it is for a component whose version is known.

The note is written for a hand-clicked install as much as for an
automatic one: what it records is that this device was given that archive
and did not keep it, which is no less true when a person asked for it. So
an automatic run will not repeat, at three in the morning, a version that
failed under somebody's finger — and that person can still try it again
whenever they like.

**A restart that follows an update keeps the device as it was, rather
than reading the Startup card again — a device in standby stays in
standby.** Each of the two things that can restart the core leaves its own
dated file first, and the core reads both: the installer leaves the pending
marker, and the rollback leaves its report. For as long as either is fresh
(ten minutes, `MARKER_WINDOW_S` in
`crates/ritornello-updater/src/marker.rs`) the core resumes whatever it was
doing the instant before instead of consulting "Startup", the same way
"previous state" does (see [Startup card](#startup-card)).

**Two files and not one**, because the rollback *consumes* the installer's
marker — it has to, or a second failure would roll the device back twice —
so the core it puts back would otherwise find nothing at all and read
"Startup", whose default is *on*: a device asleep at 3 a.m. would wake at
3:01 after a failed update. That was a real defect on this branch, fixed by
having the restored core read the rollback's own report.

Every restart on this path — an install, or the rollback that follows a
failed one — completes within that window with room to spare, so this
covers any ordinary case; only a boot that starts more than ten minutes
after either file was written falls back to reading the Startup setting as
normal. A device asleep at 3 a.m. that updates itself at 3 a.m. is still
asleep afterwards, whether the update took or was reverted.

The same restart, and only it, also keeps a running sleep timer and the
remote lock, and rings an alarm the update made the device miss: see [Across
an update restart](#across-an-update-restart).

**A plugin gesture arms nothing.** The rollback net is for the core, whose
install and whose crash-loop are the same event; a plugin runs in a process
of its own and cannot crash-loop the core. So installing or uninstalling a
plugin leaves no marker — and clears any the last core update left — which
is what stops an unrelated core failure, minutes later, from quietly
undoing the plugin gesture instead of addressing its own cause.

### Prereleases, and how a device asks for them

One switch in the automatic-checks card, **off by default**: "Offer
prereleases". It lives in that card because that is the card with a save
path — the update card above it has none — and its label names its real
scope, because it governs **every** check: the scheduled one, and the
"Check" button above it. For our repository and for every third-party one
alike, since what it states is this owner's appetite for unfinished
software and not a fact about who publishes.

What it changes is one rule in the reading of a release list, and nothing
else. A **draft** is dropped whatever the switch says: publishing is the
green light, and a device could not read one anyway — GitHub lists drafts
only to a reader with push access, and the core polls with no token. A
**prerelease** is a published release GitHub flags as such: dropped when
the switch is off, read like any other when it is on. Past that filter
nothing differs — the same fold picks the newest release carrying each
component, the same `SHA256SUMS` is verified, the same rollback net arms
behind a core install.

Three consequences, none of them accidental:

- **A tester is never stranded on a beta.** A component that a prerelease
  shipped had, by definition, changed since the last *finished* release —
  which is the baseline the workflow measures a finished release against — so the
  finished delivery ships that component too, and the device installs it
  in the ordinary way.
- **Turning the switch back off rolls nothing back.** It stops prereleases
  from being *offered*; what is installed stays installed until some
  finished release offers a different version of that component. The way
  back to a finished version is that version being published, or an
  install by hand — never a silent downgrade, which this device has no
  concept of.
- **A prerelease number is a real version number.** The device decides by
  equality and never by order (`differs`), so `0.2.1-beta.2` and `0.2.1`
  are simply *different*: that is what makes the finished release replace
  the beta, and it is also why every prerelease must carry its own number.
  See [installation.md](installation.md#publishing-a-prerelease) for the
  numbering rule and what enforces it.
- **It composes with the automatic policy, deliberately.** A device set to
  "Check and install" *and* to prereleases installs betas on its own,
  which is the point of an edge channel and is the composition of two
  settings its owner turned on one after the other — neither implies the
  other, and both default to the cautious answer. The same holds for
  "Check and install, third-party plugins included". The net underneath is
  the same one every automatic install has: a core that fails to start is
  rolled back, and a version this device already placed once is not
  installed again by itself, so a bad beta cannot become a nightly loop.

### Plugins table

One row per plugin, plus one row per component a release offers that
this device has neither declared nor installed. Four install states,
each licensing its own gestures, and the first two are opposite
situations that must not be confused with each other:

| State | What it means | Gestures |
|---|---|---|
| Declared, binary present | The ordinary case | Enable/disable switch, reorder, Uninstall |
| Declared, binary **missing** | `plugins.toml` names it but nothing is on disk | Install, or Uninstall (removes the declaration) |
| Binary present, **undeclared** | A file sits in the plugins directory that nothing declares | Declare, or Remove the binary — **neither, while an erasure is already in flight for it** |
| Neither, offered by a release | The device has never had it | Install only — there is no declaration to remove and no binary to erase |

Only a genuinely declared row (the first two) carries an order arrow or
an enable/disable switch: the other two have no line in `plugins.toml`
for either to act on, and the arrows are disabled rather than hidden at
either end of the declared list, so a greyed arrow reads as "already
there" instead of inviting a press that can only fail.

**A privileged plugin has neither Install nor Uninstall on this page —
in any of the four states above.** Today that means the files plugin
alone: installing or uninstalling it is more than placing or erasing a
binary in the plugins directory, since it ships with a *companion*,
`files-mount` — a component of its own carrying a root-run helper outside
that directory, a systemd unit and a polkit rule — which goes in and out
with it, and this page can place or erase none of those. Doing only the
unprivileged half used to be exactly the defect this closed — an
uninstall that stopped the plugin and forgot it, while its helper, its
unit and its polkit rule stayed enabled at boot. In place of the
button, the row shows a sentence naming `ritornello-install`, the
separate program that installs and removes a component's privileged
parts along with the rest of it. The core enforces the same rule
itself, independently of this page, so the sentence is not merely a
courtesy: asking directly for either gesture is refused the same way.
**Updating one is allowed, while its companion does not move.** The
plugin's own archive carries nothing but its binary, so a privileged
plugin that `plugins.toml` declares is offered in the update dialog like
any other and placed through the same privileged step. The one condition:
the version the release offers for its companion (the archive
`ritornello-files-mount-<version>-<arch>.tar.gz`, never a row of its own)
must be **equal** to the version `ritornello-install` recorded placing, in
`/var/lib/ritornello-install/installed.toml`, which the core reads and
never writes. A release that moves the companion — the two are built
from one shared crate, and a release guard makes a change to it move
both — means the update also changes the mount helper, which only
`ritornello-install` can place. That, and every unknown (no registry, as
on a device deployed before `ritornello-install` existed; a registry
silent about the companion; a release that carries no companion), is
known at the check: the row is disabled from then on, with a sentence
naming the companion and saying to update with `ritornello-install`. It is
decided again at every check, so the row comes back once
`ritornello-install` has updated the companion, and a registry that could
not be read once does not keep it refused. The core asks the same question
again at the press, before anything is downloaded, since the registry can
change in between.
**The core's own row follows the same rule for its root files.** Its
archive carries its systemd units, its polkit rules and the updater, which
this page never places. The core's update is offered only while each of them
is, by the identity the release's `inventory.json` gives it, the one
`ritornello-install` recorded placing; otherwise the row is disabled with a
sentence naming the files that changed (or saying the device cannot tell,
for a release or a registry with no identities) and to update with
`ritornello-install`. Decided at every check, asked again at the press, and
the downloaded archive is held to its inventory (see
[installation.md](installation.md#the-core-updates-itself-only-while-its-root-files-stay)).
Which plugins are privileged, and which companion each ships with, are two
short lists the core carries and
checks against `deploy/packaging.toml` (see
[plugins.md](plugins.md#ritornello-plugin-files--audio-files-local-or-on-a-share)),
never something a plugin announces about itself.

**Uninstall and "Remove the binary" answer before the file is gone**, and
that is deliberate: erasing it goes through the same privileged step as an
install, behind the same queue, so it can take up to two minutes. The
declaration is removed and the plugin stopped straight away, so the row
comes back at once as an undeclared binary — which is the truth, since that
is exactly what the device holds at that instant.

**What that row says while the erasure is in flight is "Erasing the
binary…", and it offers neither of the two gestures above.** Both would ask
for something already on its way: declaring a file about to vanish, or
queueing a second erasure behind the first. The page keeps probing until the
mark clears, so the row settles on its own rather than waiting for a reload
— and an owner who reads it is told what is happening instead of being
offered a button that makes an ordinary uninstall look like a job left half
done. That reading was the defect this replaced.

If the erasure itself fails — no polkit rule, most likely
(see
[installation.md](installation.md#enabling-automatic-updates-once-by-hand))
— the reason is shown on the Update card above, in the same place an install
refusal appears, and the row falls back to the plain "Installed but not
declared". A row in **that** state, with a sentence up there, is telling you
the binary is still on the device.

**An uninstall leaves a row you can act on.** `GET /api/update` serves a
stored snapshot, so the uninstall writes the component's new state into it
rather than leaving it to the next check: the row becomes the undeclared one,
then — once the binary is gone — the fourth state above, offering Install. It
goes only when nothing offers that component, because there is then genuinely
nothing to click; publishing a release, not uninstalling, is what makes a
component installable again.

**The physical remote's source key now cycles through the sources in
this table's own order, not alphabetically.** Reordering, by dragging a row's
⠿ handle (a finger holds it 0.4 s first; a mouse at once) or with the ▲▼ arrows, changes both: which source the key lands on next, and (see
[plugins.md](plugins.md)) metadata priority for the fields more than one
plugin can supply.

The handle is the only grab, so a finger anywhere else on the row scrolls the
page; the arrows remain the keyboard path. While a row is held, the drop
point shows as a dashed placeholder, and bringing the pointer within 120 px
of the top or bottom edge of the window scrolls the page, at about 830 px a
second. The order dropped stays on screen until the core answers; a refusal
shows the previous order again. The same gesture reorders the radio's
stations, the web-streaming presets and the `files` playlist.

### Third-party plugins

A plugin announcing a `repository` other than this project's own is
checked against **that** repository instead — its own releases, never
this project's — and shown as such in the update dialog. Checking only
reads that repository's release list, the same as for an official
component; its archive is not opened until an install is actually
confirmed, and at that point it may carry nothing but its own binary —
no systemd unit, no polkit rule, no locale catalog, nothing else — or the
install is refused (the full contract, including how the core tells a
third-party plugin from its own, is in
[plugins.md](plugins.md#writing-a-plugin-of-your-own)).

A third-party plugin **can** be installed fresh from this page, when a
source offers a name nobody on the device owns (not ours, not already
installed, not reserved, and offered by exactly one source — see the author
contract in [plugins.md](plugins.md#publishing-from-your-own-repository)). The
"Add a plugin" dialog lists it with its repository and version, and a second
confirmation names that repository and warns that the plugin will run on the
appliance with the same rights as the others; nothing is sent before it is
accepted. A name two sources offer is listed as contested, naming both, with
no Install button. The core writes the plugin's `[[plugin]]` block itself.
Updating one already installed is the same gesture as for an official
component, against the repository it announces.

The automatic policy touches a third-party component only under its fourth
setting, and only to update one the device already has: it never adds one,
whatever it is set to.

None of installing, uninstalling or reordering — official or
third-party — has run on the device this project actually ships on; see
[installation.md](installation.md#what-has-not-been-verified).

### Update sources

The **Configure sources** button on the update card opens the list of
repositories the device reads (`GET /api/update/sources`). Three kinds of row,
in this order:

- **the official repository**, always first and always read; it cannot be
  removed;
- **repositories announced** by an installed, running plugin or named by an
  installed third-party language pack: accepted as facts, listed with the
  plugins that announced them, and read-only. An announced address that is not
  a GitHub repository is listed too, marked as not checkable, and never asked;
- **repositories the operator added** (`POST /api/update/sources` with
  `owner/repo` or a `https://github.com/owner/repo` URL, `DELETE
  /api/update/sources/{owner}/{repo}`), the only rows with a Remove button. A
  repository that is both announced and added keeps its row and its
  announcement when the stored copy is removed; that row carries a Remove
  button too, and the button removes only the stored copy.

An addition is refused with a sentence of its own when it is not a GitHub
repository, is the official one, is already listed, or when sixteen
non-official, checkable sources are already listed; the limit is the same as
the check's. Each row also says what the last check learned from it: not
checked yet, did not answer, publishes nothing for this appliance, or the
plugins and languages it published — never "up to date", which a source that
did not answer cannot claim. The official row carries no such line: it is
read on every check, and what it said is the update card's own state. A
repository named only by an installed language pack says so instead of
naming a plugin. Adding a source also queues a check, so what it offers
appears in "Add a plugin" without waiting for the next one.

**Third-party plugins are offered only once this appliance can read a
release of Ritornello's own.** Whose name a plugin is cannot be judged
against a release that was not read, so while the check finds none for this
appliance — nothing published, or only betas and "Offer beta versions" off
— "Add a plugin" lists no stranger's plugin, and says that turning on "Offer
beta versions" lets it read the betas. Updates of third-party plugins and
packs already installed, and new third-party language packs, are still
offered meanwhile: neither needs that judgement.

### Audio output picker

Backed by `GET`/`PUT /api/audio-output`. The list comes straight from
`aplay -L`: each entry shows the device's **description** first, its
technical ALSA name in small print beneath — the `null` PCM (discards
audio) is filtered out, it has no place in an audio chain.

The first entry, **"System default"**, sends `device: null`: no device is
imposed on mpv (`audio-device=auto`), so the OS default applies. That is
the state of a fresh install — `audio_device` is `None` until a device is
explicitly picked — and it stays available afterwards to go back to
"whatever the system decides". A `PUT` with a named device persists it in
`state.json` and pushes it to mpv immediately; the currently selected
device is kept visible even if it disappears from `aplay -L` (a card
unplugged since), rather than leaving the picker blank.

### Equalizer card

A ten-band graphic equalizer, at `/config#equalizer`: vertical sliders for
31, 62, 125, 250, 500 Hz and 1, 2, 4, 8, 16 kHz, each from **-12 to +12 dB**
in 1 dB steps, with its value under it. Because it is an mpv filter chain
owned by the core, it applies to **every source**, whichever plugin plays.

- **Enabled** switches the chain on. Off, the sliders keep their values and
  the audio is left untouched.
- **Automatic compensation** (on by default) lowers the overall level by the
  combined peak of the curve, so boosting a band does not clip. Off, a
  boosted curve may clip.
- **Presets.** Seven built-in ones (flat, pop, rock, classical, jazz,
  electronic, voice; their names are translated, their gains are fixed) and up
  to **20 named user presets**, stored on the device. The selector reads
  **Custom** whenever the sliders differ from the selected preset.

Backed by `GET`/`PUT /api/equalizer`. `GET` answers the settings
(`enabled`, `auto_preamp`, `gains`, `preset`, `user_presets`), the band
frequencies and the built-ins. `PUT` is a **full replacement**: the body is
strict (every field required, an unknown one refused, so a body without
`user_presets` cannot wipe them). A body that parses but does not validate
(a missing or mistyped field, a gain out of range, a preset too many) is
refused with a `422` whose `error` is already translated; a body that is not
JSON at all, or not sent as `application/json`, gets the framework's own
`400`/`415`, untranslated. The route never touches mpv: it writes the shared copy
and hands the change to the core's loop. The settings live in `state.json`
(`equalizer`), read leniently as a whole: a block that does not pass
validation is replaced by the defaults, and nothing else in the file is
affected.

### Startup card

Whether the device starts **on** (resumes the active source), in
**standby**, or in the **previous state** — whatever it was doing when it
last stopped. On by default. Persisted in `state.json`
(`settings.startup_power`, one of `on` / `standby` / `previous`) and read
once at process start, so a device configured for standby boot does not
start playing again on its own after a power cut or a reboot.

"Previous state" reads a second persisted field, `standby`, written on
every transition — the two halves of the `Power` key and both branches of
startup — so it describes what the device was actually doing rather than an
intention: on after a crash mid-listening, standby after a power cut that
followed a deliberate standby.

### Volume-hold card

The two timings that pace a **held** volume key on the physical remote
(`VolumeUp`/`VolumeDown`; the web remote's volume is a slider and has no
hold gesture of its own — see "Web remote and command API" above): the
delay before the first repeat, and the interval between the following
ones. Backed by
`GET`/`PUT /api/settings`, with bounds enforced on write (a `PUT` outside
them answers `422`): initial delay **200-5000 ms**, interval **100-2000
ms**.

### Overlays card

Two more durations, both 5 s by default and bounded **1000-15000 ms**
(same `422`-on-write contract), backed by the same `GET`/`PUT
/api/settings`: `overlay_ms`, how long the volume/mute overlay and a
source's transient messages (e.g. "empty preset") stay on screen before
the "now playing" view returns; and `tens_window_ms`, the remote's `+10`
entry window described above. They are deliberately two independent
settings, not one shared timer: the volume/mute overlay may want to
shrink one day without shortening the time left to key in a two-digit
preset, and vice versa.

### Lock sound

In the Player card, above its Save button: a selector (None, or A to E, each
named) for the sound played at every lock change (see
[The remote lock](#the-remote-lock)), saved with the card's Save button like
the other player settings. Beside it, a play button (▶, "Play on the device")
plays the sound **on the device**, not in the browser, so what is heard is what
a lock change will sound like; it plays the value on screen, saved or not, and
is disabled for None. Under them, a note explains why nothing will be heard
when the player is muted ("Muted: nothing will be heard."), read from the same
player stream as the Home page; a paused player plays the sound, so it has no
note.

The button posts `POST /api/lock-sound/preview` with `{"sound": "<value>"}`:
`204` when the preview is queued (also for `none`, where nothing is), `422`
with `{"error": …}` for an unknown value, `429` when a preview is already
queued; the page treats that `429` as a quiet no-op (no toast). `PUT
/api/settings` refuses an unknown `lock_sound` with the same `422`, rather than
storing the default.

### Seek step card

One setting, `seek_step_s`: how far `SeekForward` and `SeekBackward` move
in what's playing, in seconds. 10 s by default, bounded **1-120 s** (same
`422`-on-write contract, backed by the same `GET`/`PUT /api/settings`).
Living in the core rather than on the key means the same reasoning as the
5% volume step: a remote never has to be reprogrammed just because the step
it sends should now be bigger or smaller.

### Album covers card

Eight settings on the same `GET`/`PUT /api/settings` and the same
`422`-on-write contract, in **one card**. They answer two questions that must
not be confused — what the appliance *keeps*, and what it *reads and
produces* — and the field help below carries that distinction. It was briefly
drawn as two cards, "what is kept in memory" and "what is read to publish";
as headings the two read as unrelated rubrics, and they left the page's table
of contents announcing a heading no card carried. One subject, one card, in
the order a reader meets it: what the cache may hold, the ceilings on what
may be read, the count the budget implies, then the re-encoding switch and
the four settings that describe nothing but the thumbnail.

**`cover_cache_budget_mio`** comes first. 50 MiB by default, bounded
**8-256**. It is the memory the cover cache may occupy, and it replaced a
count of entries: a number of covers said nothing about memory
— one had to multiply it by two other settings to learn what it cost, and the
product could reach absurd figures without anything objecting. The figure the
user reads is now the memory itself, and the number of covers becomes a
consequence the page estimates for them.

What is charged against it: the bytes of covers **downloaded from the
internet**, and each **retained thumbnail** at its **real weight** — whatever
the encoder actually produced, which is what `payload_cost` charges, not a
ceiling. What is not: a local cover — a `folder.jpg` on a share, or a picture
embedded in the audio file — which keeps only a path and so weighs on this
budget solely through its thumbnail. Past the budget, eviction goes
cheapest-to-rebuild first: stale thumbnails, then the oldest thumbnail, then
the oldest source that actually costs bytes. A zero-cost source is never
evicted to free bytes it does not have.

The **live estimate** concludes the card rather than sitting mid-card — it
depends on nearly every setting above it, the switch included, so naming its
inputs only makes sense once they have all been read — and is recomputed as
the boxes are typed in: "at least N covers in the worst case (every cover
from the internet), about M for a library of local covers". Both figures
divide the budget by the cost of one **entry**, `max(predicted thumbnail
weight, cover_passthrough_max_ko)`: the honest figure whenever the threshold
is the larger of the two, since an image already light enough to pass
untouched is charged its own weight, up to the threshold. The worst case adds
`cover_download_max_mio` on top of that entry cost, since every cover there
also pays its own download; the typical one does not, since a local cover
never leaves the share. With re-encoding off, a local cover costs nothing at
all and the second half of the sentence is replaced by a different one — the
cache still holds only **a few hundred** entries whatever they cost, an
internal belt (`cover.rs::MAX_ENTRIES`, 256) against a library of free paths
growing without end.

**That belt is no longer only for re-encoding off.** At the product's own
defaults it already decides the typical figure on its own: 50 MiB of budget
divided by a 150 KiB entry is 341, and the page reads 256 instead — the
entries belt, not the memory budget, is what stops the count there. The byte
budget has quietly stopped being the limiting factor at ordinary settings; it
only becomes one again with a larger budget, or a threshold and edge small
enough to shrink the entry cost well under a kilobyte. That belt is
deliberately *not* presented as a memory bound, because it measures something
else; but the sentence must not promise that every cover fits either, because
past it cover 257 evicts cover 1 and the browser meets a `404` on a key the
core itself published.

A small **`(?)`** on the card's own title opens the cache's **real** state —
`GET /api/cover-cache`, read-only, loaded when the panel opens and again only
on the reload button, never on a timer — for what the estimate, being a
prediction, cannot show: what is actually held right now. It sits on the title
and not beside the estimate at the foot of the card, where it read as a
footnote on that one sentence: what it opens is the state of the cache the
whole card configures. Same shape as the Memory card on the System tab, and
the same `HelpButton` at its ordinary `inline` size.

**It answers one question — where does the memory go — and its shape is that
answer.** Four lines, read top-down as a summary and then its breakdown: how
many times the encoder has run since boot, the occupied total against the
budget, then full-size images held with their weight and thumbnails held with
theirs. Those last two **add up to** the total above them, and that closure is
the panel's one load-bearing property: every byte the cache holds belongs to
exactly one of them. The re-encoding count opens the list rather than joining
them because it is the only line that is not memory at all.

That property is what an earlier version of this panel did not have. It
reported *mechanisms* instead — thumbnails re-encoded, thumbnails supplied,
full sizes downloaded — and the owner found the hole by opening it while
playing a radio: all three lines read zero while the memory climbed. A cover
that a station announces as a single URL is none of the three. It is
downloaded whole, held whole, charged to the budget in full, and, being under
the re-encoding threshold, produces no rendition to count either. Whatever
each line said about its own mechanism, a panel where a held byte belongs to
no line cannot be read.

**Where a cover came from is therefore not a line.** A thumbnail a
contributor supplied and one the encoder produced occupy exactly the same
memory, so they share a line; a network cover held whole and a full size
downloaded on an enlargement share the other. What distinguishes them is
*work*, not memory, and work is what the **re-encodings** count reports — a
cumulative count of encoder runs since boot, which is why it opens the panel
rather than sitting among the lines that account for bytes. A pass-through is
not counted: a station whose covers already satisfy the rule costs the
appliance no encoder time, and the honest answer there is zero.

Weights are stated in the unit that fits the value — kibibytes below a
mebibyte, mebibytes above — while the budget is always in mebibytes, since
that is what the user typed on the card just above and the two must stay
comparable. Fixed at mebibytes, the occupied line printed "0" beside a cache
holding several hundred kibibytes of radio covers, which is the ordinary
state of this device.

Two things the panel deliberately does **not** show. Local covers: a file
beside the track or a picture inside it costs a path and no bytes, so it
appears on neither line — the panel accounts for memory, and they spend none.
And the entry-count belt (`cover.rs::MAX_ENTRIES`, 256), which still evicts
and is still the only thing that ever evicts a library of free paths, but
measures a count rather than bytes and had no place among four lines that
measure bytes. "Nothing held in memory" is judged on the occupied total, and
says exactly that rather than claiming an empty cache: a NAS library reads
zero on every line here while holding hundreds of covers.

**`cover_download_max_mio`** (2 MiB by default, bounded **1-20**) is the
largest cover the appliance will download from the internet **automatically**
— at the moment a track is announced — and hold whole in memory. It is the
other half of the worst-case estimate above, and it is not
`cover_source_max_mio`: one bounds a transfer volunteered by a third party,
the other bounds any read at all.

**`cover_source_max_mio`** closes the ceilings and is never greyed out: it
bounds what the core agrees to *read*, whatever happens next, and it is the
only guard left when re-encoding is off.
20 MiB by default, bounded **1-20** — the upper bound is `COVER_MAX_BYTES` expressed in the setting's unit, not a
comfort choice. That constant is the promise made to display plugins about
what they may receive, and the MPD plugin sizes its own bounds on it without
being able to read the core's settings, so this setting can only lower it.
For a `folder.jpg`, it is the cheapest guard of the lot: judged on the file's
size, before a single byte of its content is read. Not so for a cover
embedded in the audio file: `lofty` exposes no way to learn a picture's size
without parsing the container first, so there the cap is judged only after
the file has been parsed and the picture copied into memory — cheap to state,
not cheap to enforce, for that source.

**The two ceilings above used to be separately *named* rather than
separately *meaningful*.** Before the pair, nothing ever downloaded a
full-size cover from the network at all: the announcement path fetched at
most a thumbnail, under `cover_download_max_mio`, and enlarging a cover in the
web page only ever showed those same bytes back. A contributor may now supply
a `cover_thumb` alongside its `cover` (see the protocol documentation) — a
ready-made reduction of the very same image — and the core takes it at its
word: **only the thumbnail is fetched at the announcement**, still under
`cover_download_max_mio`, while the full-size reference is kept as a mere
string, costing nothing more than a path, until somebody actually enlarges
the cover. Enlarging it downloads the full size on the spot, and this
download is bounded by `cover_source_max_mio` instead — ten times the network
ceiling by default, because a reader who explicitly asked to see the original
is not asking the same question as "should the appliance spend bandwidth on
every track it plays". This is what makes a multi-megabyte cover affordable
to announce at all, without a third setting: the two existing ceilings simply
started applying to two different moments of the same cover's life, which is
also what finally makes them worth explaining apart rather than merely
naming apart.

The downloaded full size is **memoised**, so a second enlargement of the same
cover is free — charged to `cover_cache_budget_mio` like any other retained
bytes, once it is actually in hand. **A pair only ever forms over a *remote*
full size**: a cover whose full reference is a local file is not paired at
all. A file on a share re-reads at no cost — the same rule that already made
a `folder.jpg`'s own thumbnail free — so there is nothing to memoise and
nothing to gain; and the bare URL of a pair is served `immutable` for a year,
a promise the local branch refuses to make on purpose, since a file on a
share can be replaced under the appliance (its answers are stamped with the
file's modification date instead). Pairing a local cover would have bought
nothing and made that year a false promise.

**`cover_rendition`** is the switch. On (the default), the core renders a
thumbnail before pushing a cover on a socket; off, the original bytes are
pushed as they are, and the memory peak of one publication goes from about
1.8 MiB back to about 72 MiB for a 20 MiB cover — the bytes, their base64,
and the JSON line. A defensible choice on a machine with the RAM, but one to
make knowingly. The switch greys the four settings below, which describe
nothing but the thumbnail; it does not clear them, so their values still
travel in the `PUT` and re-checking the switch finds what was set.

**`cover_max_edge_px`** (640, bounded 64-2048) is the thumbnail's longest
edge, aspect ratio preserved. **`cover_jpeg_quality`** (85, bounded 40-100)
applies to JPEG only: a cover with an alpha channel is re-encoded to PNG,
losslessly, because flattening its transparency would mean picking a
background colour — a visual decision the device has no business making on
someone else's artwork. The pushed frame's mime always states the format
actually produced.

Right there, among those two settings, the page prints the **predicted
weight** of one thumbnail at the current edge and quality — "at these
settings a thumbnail weighs about M KiB" — computed **in the browser**, from
a table measured against a real library
(`web/app/src/composables/coverWeight.ts`): 73 KiB at q75, 98 at q85, 120 at
q90, all at the 640 px default, interpolated between those points and clamped
rather than extrapolated outside them. This model deliberately has **no copy
in Rust**: it exists only to explain a setting change before it is even
saved, no decision in the core ever depends on it, and a second copy in the
core would only give the two a chance to drift apart.

At the 640/q75 default the page itself prints **72** KiB, a KiB under the 73
KiB just quoted — not a typo. The density behind the measured 73 KiB (74 752
bytes ÷ 640² pixels) is 0.1825 bytes/px; the model keeps only two decimals of
it, 0.18, because a bench that measured three points has no standing to imply
a fourth-decimal density. Multiplied back by 640² that rounded density gives
73 728 bytes, i.e. 72.0 KiB, not 73: the model reproduces the bench's other
two points exactly (their densities happened to round with nothing left
over) but not this one. 73 KiB is what the bench measured; 72 KiB is what the
rounded model says about it — both true, a KiB apart.

**`cover_passthrough_max_ko`** (150, bounded 16-2048) answers a different
question from the predicted weight above — not "what will the encoder
produce", but "below what weight is re-encoding not worth doing at all". A
cover already lighter than this — and no wider than `cover_max_edge_px` — is
pushed exactly as it is. 150 is not an arbitrary round number: it is twice a
measured 72-73 KiB, two figures that landed on the same value — what the
product's own encoder produces at the default edge and quality (median over
78 covers of a real library) and what Cover Art Archive's `front-500` weighs
(73 KiB, measured). It is also the rule that decides whether a **supplied**
thumbnail (`cover_thumb` in the protocol) is served untouched or re-encoded
from itself — see the pair, above.

It replaced a single setting, `cover_max_bytes_ko`, compared against two
different things under two opposite intentions: the weight of the
**original** as this threshold, and the weight of the **thumbnail the
encoder produced** as a ceiling past which the cover was dropped. One knob
was raised to stop dropping covers and lowered to tighten thumbnails, and no
value ever felt right on it. That ceiling is now `Rendition::net`, described
next, and is not a setting at all.

**The safety net on what the encoder produces is not a setting**, and that
absence is deliberate. `Rendition::net` derives it from the edge alone — two
bytes per pixel of the thumbnail, floored at 256 KiB, which is 800 KiB at the
640 px default. The figure it is measured against is the bench's **maximum**,
not its median, and the distinction was got wrong once already: at 640 px and
q90 the bench re-encoded 41 of its 78 covers, whose median output was 120 KiB
(0.30 byte per pixel) and whose heaviest was 246 KiB (0.61). One byte per
pixel therefore left a factor of 1.6 over the worst cover measured, not the
factor of three first claimed here — and JPEG quality is adjustable up to
100, where a file commonly weighs two to three times its q90 weight. The net
could therefore fire at a **valid** setting and drop the cover, which is what
the adjustable ceiling it replaced never did. Two bytes per pixel restore about 3.3 of headroom on that
same worst cover. Past the net, nothing is pushed, and the log names the knob
to try first — the quality — before treating it as a defect worth
reporting.

**`cover_max_pixels_mpx`** (16, bounded 1-64) is the decompression-bomb
guard, and the only one that really protects: a file's size says *nothing*
about what decoding it costs. A 200 KiB PNG can declare 30000 × 30000
pixels, which is 3.6 GiB of buffer. Dimensions are read from the header
before any allocation, and the value is also handed to the decoder's own
allocation limit, covering a header that lies about itself. The useful figure
is not the megapixel count but the memory it costs — `w × h × 4`, so 16 Mpx
is 64 MiB — which is why the label carries the arithmetic.

The order of those steps is the protection, not an implementation detail:
header dimensions, then the pixel guard, then the pass-through for an image
already small in *both* pixels and bytes, then decode and encode on a
blocking thread. Swapping the last two would let a bomb through on its
weight, since a bomb is precisely a file that is tiny in bytes and immense in
pixels.

One consequence worth knowing: with re-encoding on, a cover whose bytes do
not decode is dropped. The header check only reads magic bytes, so a
truncated file used to pass it and reach every display, each showing a broken
square its own way. The device now settles it once, centrally.

Thumbnails **are** memoised, and used not to be. What forbade it was the key,
not the cost: a key that hashes the *path* goes stale the moment someone
replaces the image under that path, and replacing it is exactly the
triggering gesture. A retained thumbnail is therefore filed under an identity
that carries three things — the cache key, a **stamp** of the source (its
modification date and size), and the rules that produced it. Replace the file
and the stamp changes; lower the longest edge and the rules change; either
way the old thumbnail is never looked up again, and the next reconciliation
of the budget throws it out.

**A pass-through of a cover already held in memory is the one thing not
memoised**, and the rule behind that is worth stating because it is not
"memoise everything that was served". The table is a memo for *work*, and
there are only two kinds it can save: an encode and a read. A pass-through
performed no encode — the bytes handed back are the source's own — so the memo
is worth keeping only when obtaining the source cost something. For a cover on
a share or embedded in a track it did, and the memo is what spares a second
trip to a share that may be asleep. For a cover downloaded from the internet
there is nothing to spare: those bytes are already in the cache, so the memo
held **a second copy of them**, charged to the budget alongside the first, for
as long as the entry lived, so a cover of this kind cost twice its size.

Where that bit hardest is worth naming, because it is not the browser. A cover
supplied as a pair is answered by the route before the rendition machinery is
reached at all, so it was never doubled that way; the doubling appeared on the
**display** side, where the thumbnail is read out of the payload to be put on
the wire — which means it appeared the moment an MPD relay subscribed, for
exactly the covers the pair exists to serve untouched. What
that changed is which bound the cache actually hits: at the threshold's own
value, a doubled entry costs 300 KiB, and the 50 MiB budget then stops at
around 170 covers — the entry belt, which is meant to be what bounds a cache of
cheap entries, never gets to apply. Undoubled, 256 of them fit in 38 MiB and
the belt is again what binds, as designed. What is given up in exchange is a
repeat: a second request re-copies the payload and re-reads the image header,
both bounded by the very threshold that decided the pass-through, and neither
involving a decode.

The rendition serves the HTTP route too, but **only on request**.
`GET /api/cover/{key}` streams a `folder.jpg` from a share without ever
holding it whole, but that guarantee does not extend to a cover embedded in
the audio file: a container must be parsed to find the picture's bytes, so
that full-size case holds the picture whole, as a `Vec`, once it is served.
`GET /api/cover/{key}?size=thumbnail` returns the same rendition the
displays get, for either source. The web page asks for the thumbnail in its
224 px square and for the bare URL in the enlarged view — loading a NAS's
three-megabyte `folder.jpg` into a 224 px square was pure waste over Wi-Fi,
while enlarging it deserves every pixel. The default stays "as it is",
because `cover_href` is published in the state for every consumer of the
protocol, present and future: the thumbnail is a service rendered to whoever
asks, not a change in what the bare URL means. An unknown value falls back to
full size rather than refusing the request — a typo in a URL must not blank
the cover. Its twin for words, `GET /api/lyrics/{key}`, has none of this to
weigh: lyrics are a few kilobytes, kept parsed in memory, and served whole
(see the lyrics fields of the pushed `Morceau`, above).

One user-visible consequence of this is worth stating plainly: an embedded
picture larger than `cover_source_max_mio` now yields a `404` and no cover at
all, where a `folder.jpg` of the same size on a share would still stream —
the cap that costs nothing to check for a file costs a full parse to check
for an embedded picture, so it is enforced there too, and the picture simply
does not come through.

The same memoised thumbnails serve this route, and there is **no count cap on
them**: how many are retained is decided by `cover_cache_budget_mio` alone.
A hidden extra cap would make the page's estimate a lie in exactly the way
the budget exists to remove. Without the memo every page load would decode
and re-encode on a Pi 2, which is the very cost the thumbnail exists to
avoid.

The direction of that identity is worth stating, because it is easy to get
backwards: the **core** owns the stamp, and HTTP *derives* its `ETag` from it
— not the reverse. A validator is a protocol's business and has no place
inside the core's memory. One consequence: a `200` is labelled from the stamp
of the read that produced its bytes, which is not always the stat the route
took on the way in. A caller that joins an extraction already under way
collects a picture read before its own stat, and labelling those bytes with
the newer stamp would pin the wrong image in that browser for good — it
revalidates, the stat still matches, the `304` returns the same stale bytes.
The `304` itself keeps using the route's own stat, which is what makes a
conditional request cost one `stat` and never a container parse.

**Three distinct validators cohabit on this route, and they must stay
distinct.** The full size — the bare URL, `immutable` for a year — is one:
its bytes never change behind a given key, so the key alone is the
validator. The thumbnail variant, `?size=thumbnail`, is a second: it now
*also* carries the rendition rules (edge, quality, threshold, pixel cap) in
its own tag — leaving them out used to be a defect: without them, a setting
changed on the config page left every browser holding an unchanged validator,
told `304`, and going on displaying the old thumbnail forever, however loudly
the page announced the new predicted weight. And a
**stand-in**, served only when an enlarged cover's on-demand download fails,
is a third, carrying a validator of its own — never `immutable`, since the
same URL will serve the real full size the moment the network recovers, and
never the thumbnail variant's own tag either, since the two branches answer
with different bytes as soon as a supplied thumbnail falls outside the
acceptance rule. One validator standing in for two of these would pin a
browser to a stale or a wrong image with no way for the server to correct it;
three keeps every case revalidating honestly.

### Where the metadata comes from

A small `(?)` on the badge row opens a dialog naming, **field by field**, who
supplied what: "Title: icy · Year: musicbrainz · Cover: files · Lyrics: lrclib-lyrics". It replaces the
two origin badges (`origin`, `cover_origin`), which took space on the busiest
row of the screen for two words nobody reads while listening — and which did not
answer the question one actually asks in front of a wrong title. The displayed
text is composed by several hands: the winner of the arbitration, the
`fill_only` contributors filling its gaps, the year and the links which are
taken from any contributor at all, the cover which often comes from elsewhere.
`origin` named only the first of them.

**A contributor that re-reads a source does not become that source.** A radio
announces `"Artist - Title"` as one ICY string; `musicbrainz` splits it along a
pattern learned for that station and checks the split against its database. The
result used to be credited to it — "Title: musicbrainz" — although it taught
nobody anything: the information comes from the station, it only read it
differently. The owner reported it on a radio with no metadata plugin at all,
where ICY was the only real contributor. An enrichment therefore declares
`derived_from`, the core credits the fields to **that** source (including
`origin`, so both halves of a frame agree), and records who reworked them
separately — the dialog reads "Title: icy (reworked by musicbrainz)". The two
facts hold together instead of one erasing the other. A contributor that fetches
elsewhere — a TOC lookup, a cover search — declares nothing and stays the source.

The dialog has a second section: **searched and found nothing**. That is a
different fact from a field's absence, which is also true of a plugin that was
never asked — and the two used to look identical, that is, invisible. A plugin
declares it with `Enrichment::searched`, and such an enrichment is the only
empty one the core accepts. It enters no arbitration: with no text it cannot
win, with no field it fills nothing; it only adds a line here. An outage is
*not* declared this way — a plugin that could not reach its service emits
nothing and retries.

The first row, **Source**, says where what is playing comes from: the stream URL
of a station, the `smb://` address of a file on a share, or its path on the
device (the `location` the active source declares; the cd declares none). It is
selectable text and not a link: an address to read or copy, and a stream URL
opened in a browser tab would only start a download. It is also the one thing a
radio that identifies nothing has to say, so the `(?)` is present for that row
alone.

There is no button when there is nothing to explain: a `(?)` opening an empty
dialog promises an explanation and gives none, which is the ordinary case before
a track is identified and has no address either. `origin` and `cover_origin`
stay in the protocol: they are what a three-line display can show, and dropping
them would take that away for the sake of a dialog no display can open.

### Date and time

Two settings, not one, and not a free pattern. The owner asked for the pair
explicitly, and the split defends itself: the order of a date's components and
the 12/24-hour choice do not vary together from one country to the next — one
reader may want `2026-12-31` with 24-hour time, another `12/31/2026` with
12-hour. A `strftime`-style pattern would cover both and hand the owner a blank
display on the first typo, on an appliance where nobody reads a log; the three
closed date forms (`31/12/2026`, `2026-12-31`, `12/31/2026`) cover what
countries actually write and cannot be malformed. The separator belongs to the
form rather than being a third setting: `2026-12-31` with slashes is read
nowhere.

**No timezone setting among these preferences**, deliberately. They govern how
a time is *written*, not which time it is. A display runs *on* the appliance, so
its clock is already the right one; the web page formats in the browser, so in
the timezone of whoever is looking — which stays right for a phone that
travels. A third preference could only contradict one of the two. The device's
own zone, the one the displays and the automatic update's hour follow, is a
different thing: it is a property of the machine, set from the [Time
card](#time-card) of the System page and not stored in Ritornello's settings.

They serve two consumers. The **displays** draw a clock in standby: the standby
word keeps the first line, since it says *why* nothing is playing, and the time
takes the second. The preference travels **in the state frame**
(`PlayerState::clock`) rather than being fetched sideways — a display never
reaches for anything, everything it shows arrives on that channel. Pushing the
already-formatted time was the alternative and was rejected: it would mean one
frame a minute, forever, including when nobody is watching, where this value
only moves when the user changes it. The console display therefore keeps its own
ten-second heartbeat and redraws; `ConsoleDisplay` compares its render to the
previous one, so nothing is written until the minute actually turns. The clock
is read through `libc::localtime_r` — already this repository's idiom for what
the C library does on its own — rather than by adding a date crate for two
integers.

The second consumer is the **recent errors** list on the System page. The core
logs in UTC, which is right for a file and reads badly when you are looking for
what happened five minutes ago, so the page rewrites the leading timestamp into
the configured format and the browser's timezone. It does so **before**
filtering: what you search is what you see, so a search for "14:03" matches the
time on screen and not the UTC the core wrote. A line whose timestamp is not
recognisable is left exactly as it is.

## System page

![The system page, captured on a development machine (hence the missing temperature and frequency): CPU, memory, history graph, load average, storage](captures/system.png)

`GET /api/system` reports OS metrics. **Every metric is optional and is
`null` when the machine does not expose it** — no thermal zone under WSL, no
cpufreq in most VMs, no `rpi_volt` sensor outside a Raspberry Pi — while the
set of keys stays stable:

```json
{
  "temperature_c": 47.8, "cpu_mhz": 900, "load": [0.12, 0.15, 0.09], "cpus": 4,
  "memory": { "total_kb": 948000, "available_kb": 512000 },
  "disk": { "total_kb": 30000000, "available_kb": 24000000 },
  "under_voltage": false, "under_voltage_since_boot": false,
  "uptime_s": 84213, "service_uptime_s": 3600,
  "hostname": "ritornello", "ip": "192.168.1.20",
  "os": "Debian GNU/Linux 12 (bookworm)", "kernel": "6.6.51+rpt-rpi-v7",
  "version": "0.2.0", "can_power_off": true, "can_reboot": true,
  "logind_reachable": true,
  "cpu_total_jiffies": 9880976, "cpu_idle_jiffies": 9877777,
  "under_voltage_acknowledged": false,
  "timezone": "Europe/Paris", "utc_offset_seconds": 3600,
  "device_unix_s": 1793800000,
  "timezone_settable": true, "timedated_reachable": true,
  "timezone_polkit_answered": true
}
```

Sources: `/sys/class/thermal/thermal_zone0/temp`,
`cpu0/cpufreq/scaling_cur_freq`, `/proc/loadavg`, `/proc/meminfo`
(`MemAvailable`, not `MemFree`), `statvfs("/")` (`f_bavail`, so the blocks
reserved for root are not counted as free), the `rpi_volt` hwmon
`in0_lcrit_alarm`, `/proc/uptime`, `/proc/sys/kernel/{hostname,osrelease}`,
`/etc/os-release`, `/proc/stat`'s aggregate `cpu ` line. The IP address is
the local end of a UDP socket *connected* to a routable address: no packet
is sent and no internet access is needed — the kernel is merely asked
which interface faces the default route.

`under_voltage` is the *instantaneous* alarm — it can flip back to `false`
between two polls, and an episode lasting milliseconds is easy to miss
entirely at a 5 s poll interval, or slower. `under_voltage_since_boot`
answers a different question — has this ever happened since the device
booted — from the firmware's own sticky flag (`vcgencmd get_throttled`,
bit 16 of the mask; the kernel exposes no sysfs/procfs equivalent). It only
ever turns `true`, never back to `false`, because the firmware itself only
clears it at reboot: once seen `true`, the core stops spawning `vcgencmd`
at all, since nothing further can change the answer. `null` on anything
short of a Raspberry Pi with `vcgencmd` reachable (missing binary, `video`
group not granted — see [installation.md](installation.md)).

`cpu_total_jiffies` and `cpu_idle_jiffies` are cumulative counters since
boot, not a percentage: a percentage is a delta, so the page differences
its own successive polls rather than the core remembering a previous
reading — shared state that two browser tabs polling out of phase would
corrupt. `cpu_idle_jiffies` is `idle + iowait`, because `iowait` is time
spent waiting on a disk, not doing work, the same way `top` treats it.

`can_power_off` and `can_reboot` answer logind's `CanPowerOff`/`CanReboot`,
asked **once at startup** and cached: the page polls, and spawning `busctl`
twice per poll would be absurd. Installing the polkit rule therefore takes
effect at the next service start (see
[installation.md](installation.md#shutdown-and-reboot-from-the-web-ui)).

`logind_reachable` says whether that probe got an answer **at all**, and the
page needs it to pick which sentence to show under the two disabled buttons.
An answered "no" means the polkit rule is missing — declined at install — or
that polkitd itself is missing: logind answers "no" in both cases and does
not say which, so the sentence names both and points to
[installation.md](installation.md#shutdown-and-reboot-from-the-web-ui). No
answer at all means logind itself is not there — a masked or unloadable
`systemd-logind`, which no polkit rule will fix. The two look identical from
the buttons alone, and naming the wrong one costs an evening.

`timezone` is the device's IANA zone, read at every poll from the
`/etc/localtime` link (or `/etc/timezone` when that is a copied file), with no
process spawned; `null` when nothing names it. `utc_offset_seconds` is its
offset from UTC right now, in seconds east, obtained from the C library
(`tzset` then `localtime_r`), so it is the offset of the moment and not of the
zone's standard time. `device_unix_s` is the device's clock when the response
was built: the page cannot learn it from its own `Date.now()`, and a clock that
is wrong is worth showing.

`timezone_settable`, `timedated_reachable` and `timezone_polkit_answered`
follow the pattern of the power fields, and for the same reasons: a startup
probe, cached for the process, and facts kept apart because they call for
different repairs. `timedated_reachable` says whether `systemd-timedated`
answered; `timezone_settable` is true only when it did **and** polkit says
this process may call `set-timezone` (asked of polkit directly,
`CheckAuthorization`, because the only other way to know would be to try a
change). `timezone_polkit_answered` says whether polkit gave a readable yes
or no at all. Unlike logind, polkit asked directly does tell its two "no"s
apart: an answered "no" means the rule is not in place — the permission was
declined when Ritornello was installed — while no answer (the call failed,
timed out, or replied in a shape the core does not read) means polkitd is
absent, as on DietPi by default, or was too slow to start; rerunning the
installer would fix nothing then. No answer from timedated means it is absent
or slow to start (it is bus-activated, so the first call starts it). Each
call waits 3 s at most.

`POST /api/system/timezone` takes `{"timezone": "Europe/Paris"}`. A name that
is not a plausible zone name is refused with `422` before anything is spawned.
Otherwise timedated's `SetTimezone` is called, non-interactively, and awaited
up to 5 s (no route may block): `204` on success, `502` when it refuses — with
timedated's or polkit's own message verbatim whenever it wrote one, as for the
power actions, or a catalogue sentence otherwise. A `502` by timeout is not
proof that nothing changed: the call already sent is not cancelled, so the
zone may still apply, and the next `GET /api/system` shows what is really
set. After a success the core re-reads the zone at once (`tzset`), and the
automatic update's schedule and the console display's standby clock follow
without a restart.

`POST /api/system/power` takes `{"action": "poweroff" | "reboot" |
"restart-service"}`. An unknown action is refused with `422` and a
catalogue-resolved `error` message. `poweroff` and `reboot` run `systemctl`
and wait up to 5 s: `202` when it succeeds or is still running (the machine
is going away); `502` when it refuses, carrying **logind's own message
verbatim** whenever it wrote one — that sentence names the missing polkit
rule, which a silent `202` would hide, and it is never translated — or a
catalogue fallback naming the exit code when stderr was empty; `500` when
`systemctl` could not be started at all, with the underlying error folded
into a catalogue phrase.
`restart-service` answers `202`, sends `SIGTERM` to mpv, and exits the process
300 ms later; systemd restarts it because the unit says `Restart=always`. It
needs no privilege, which is why there is no `can_restart_service` field.
Outside systemd, that action stops the process for good.

Killing mpv explicitly is not redundant: it is spawned with
`kill_on_drop(true)`, but `std::process::exit` does not unwind and so runs no
`Drop`. Without the signal mpv outlived the core and kept playing, holding the
audio device the restarted core wants back. The service never showed it —
systemd kills the unit's remaining cgroup processes before restarting — so the
symptom only appeared in a development run, where nothing supervises.

The SPA polls `GET /api/system` rather than receiving a stream: unlike the
player state, which the core produces anyway, these metrics exist only
because someone asked for them. The poll starts when the SPA loads and runs
until the page closes — from any page, System tab open or not, hidden tab
included — and only a confirmed power action suspends it. Only a shutdown
leaves it suspended: after a service restart or a device reboot the page
waits for the core to answer again — up to 30 s for the service, up to 120 s
for a full reboot, a Pi taking 20 to 40 s on healthy hardware — and then
resumes the poll. Leaving it suspended would freeze the graph on *every*
page until a full reload, with nothing on screen to say why. That is a
deliberate reversal of the rule that used to stand here ("do not make a
mostly idle device work for nobody"): a history graph that measures only
while someone watches it teaches nothing, and reading `/proc` every 5 s
costs nothing measurable. One reservation, accepted: browsers throttle a
hidden tab's timers, so samples taken while the tab is in the background are
spaced out rather than regular — the graph stays truthful because its x axis
comes from the sample timestamps, not from the rank of each point.

The period is chosen on the System page — 1, 2, 5, 10, or 30 s, defaulting
to 5 s — and lives with the poll rather than with the page: it survives
navigation, and only a full reload brings it back to 5 s. It is persisted
nowhere, neither in `localStorage` nor in `/api/settings`, being a viewing
comfort rather than a device setting. The history graph carries three curves
— CPU, RAM, and, on a machine with a sensor, temperature in °C plotted on
the same 0-100 axis, a Pi's temperatures living in that range and the legend
carrying the unit — over 240 samples at the chosen period: 20 minutes at the
default 5 s, 4 minutes at 1 s, two hours at 30 s. Nothing is stored, and
nothing is lost on navigation either — which is the whole reason the poll
moved out of the page.

The "Recent errors" card at the bottom shows the 8 most recent WARN/ERROR
lines from `GET /api/logs`; a button opens a dialog over the whole buffer
(500 lines), with a field that filters it. Eight lines rather than the
buffer: unrolled in the page, they would push everything else off the
screen.

A second button, always offered, opens the same dialog over the **full
journal**, `GET /api/journal`: every line from INFO up, the core's and the
plugins', the last 5000 of them. The journal is fetched only when that
dialog opens, never with the page.

- **Two rings, not one filtered on read.** The journal is chatty (a line per
  track, per cover, per announcement), and in a single ring it would push
  out the error the card exists to show. Each ring evicts only its own kind.
- **The plugins' lines are relayed by the core.** A plugin's stdout and
  stderr are no longer inherited from the core: the core reads them line by
  line, removes the colour codes `tracing` writes even when its output is
  not a terminal, puts the plugin's name after the timestamp
  (`2026-10-06T20:25:04Z [files] WARN …`, so the page still rewrites the
  time into the local one), writes the line to its own stdout so journald
  still has it, and keeps it. Before this, a plugin's lines reached
  journald only: a cover the `files` plugin refused to archive, for
  instance, was invisible from the page.
- **What counts as an error.** For a plugin line: a level of WARN or ERROR,
  or any line from stderr, where nothing is written on purpose (a panic).
  A plugin's DEBUG and TRACE lines go to journald only: the level filter is
  the core's, not left to each plugin (`files` sets none of its own).
- **No secret in a line.** The route is readable by anything on the
  network, like every route of the device. The code was audited for log
  lines that could carry one (SMB passwords travel through a 0600
  credentials file, never on a command line or in a message), and the one
  that printed a user-typed stream URL now strips its credentials and its
  query (`shown_url`, `musicbrainz`). A new log line must keep it that way.
- **Memory.** Every line is cut at 1 KB, so 5000 lines weigh a few hundred
  KB in practice and 5 MB at the very worst, whatever a plugin prints.
- **What stays in journald only.** Lines older than the ring, and anything
  logged before a restart: the rings live in memory.

### Time card

Below the metrics, above the power card, the System page shows the device's
time: its local time, the zone's name and its offset, drawn from
`device_unix_s` and `utc_offset_seconds` so that it is the **device's** time,
which is what the automatic update and the displays use, whatever the
browser's. A picker lists the zones the browser knows, and a button picks the
browser's own zone, for the owner who is sitting in the room the device is in.
Choosing one posts it to `/api/system/timezone`; a refusal shows its message
beside the card.

The card is greyed, with a sentence, when it cannot work: one when timedated
does not answer, one when polkit does not answer (check that polkitd is
installed), and one when polkit answers "no", the permission having been
declined at install time (`timedated_reachable`, `timezone_polkit_answered`,
`timezone_settable`, judged in that order). The same distinction as the power
buttons, for the same reason: only the last is repaired by running the
installer again, the others by fixing the device, and naming the wrong one
costs an evening. The shut-down and restart buttons grey the same way when
logind refuses, with the sentence "not allowed when Ritornello was installed,
or polkit is missing" for an answered "no" — logind does not tell the two
apart — and the logind sentence above for no answer at all.

### Alerts

A warning triangle beside **System** — in the top nav, and on the corner of
the System tab of the phone's bottom bar — says that something on the
machine needs a look; the page itself then lists one sentence per alert, at
the top. The alerts are judged **in the browser**
(`web/app/src/composables/systemAlerts.ts`), from the polls the SPA already
makes on every page: the core keeps no history, and the one alert that
matters most only exists as a duration.

| Alert | Rises at | Falls back below |
|---|---|---|
| Temperature | 80 °C | 75 °C |
| Processor | an average of 90 % of **one core** over the last 3 minutes (22.5 % of a quad-core Pi) | 70 % of that |
| Memory, disk | 90 % used | 85 % |
| Under-voltage, now | `under_voltage` true | `false` |
| Under-voltage, since boot | `under_voltage_since_boot` true | acknowledged, or the next boot |

Each alert falls back at a lower value than it rises, so that a sensor
hovering around a threshold does not make the triangle blink. The processor
threshold is a share of one core because the case it was written for — an
infrared receiver gone wrong, its process writing errors to the system log in
a loop — saturates a single core, a quarter of the machine, which a
threshold on the whole machine never sees. The three-minute window keeps a
short burst quiet: an `apt-get` run measured on the Pi holds about one core
for a minute or two. The average is weighted by time (a hidden tab polls far
less often). Until the page's own history covers the window — on arrival,
above all — the kernel's 5-minute load average stands in, as a share of the
machine (`load / cores × 100`, one runnable task on a quad-core reading
25 %): a process already looping when the page opens is seen at the first
poll. Only a stand-in, since a load also counts tasks waiting on a disk; the
apt-get run above read 0.76, under the 0.9 of a quad-core's threshold. When
the core stops answering, the alerts are cleared: the connection badge
already says so, and the last figures are stale.

The under-voltage that matters is the past one: an episode lasts
milliseconds, a poll almost never lands on it, and the firmware's sticky bit
(`under_voltage_since_boot`) is what actually shows it. That alert stays lit
until the owner presses **Acknowledge** on its line —
`POST /api/system/under-voltage/acknowledge`, `204` once recorded, `503` when
the run has nowhere to record it, `500` when the write fails or takes more
than two seconds. The core writes the kernel's `boot_id`
(`/proc/sys/kernel/random/boot_id`) to `under-voltage-ack` beside
`state.json`, reads it back once at startup, and reports
`under_voltage_acknowledged` in `GET /api/system` only while the two match:
a restart of the service keeps the acknowledgement, a reboot voids it with
nothing to clean up — and the firmware clears its bit at the same moment.
A file of its own rather than a field of `state.json`, so that an older core
reached by a rollback never reads it. An acknowledgement never hides a live
episode (`under_voltage` true), which has no button.

The thresholds are constants, not settings.

## Internationalization (i18n)

The interface is multilingual. The base language is **English**, embedded
in every binary; every other language — French included — is provided by
external TOML text, decentralized per component, read from **one root**:

    /etc/ritornello/language-packs/          # installed packs
      ritornello-lang-fr/
        pack.toml      # language, version, and the modules this pack covers
        common.toml
        core.toml
        radio.toml
        cd.toml

- What an **install** writes: one whole directory per pack, named after the
  pack's own id (`ritornello-lang-<language>` for ours,
  `ritornello-xlang-<language>-<12 hex digits>` for a pack a third-party
  source published, the digits hashing that source's `owner/repo`), replaced
  wholesale by every install and never merged
  (`crates/ritornello-core/src/langpack/store.rs::install`), configurable
  through `RITORNELLO_LANGUAGE_PACKS` (default
  `/etc/ritornello/language-packs`). The sweep (`inventory`) enforces the
  same naming: a directory whose name is not exactly `pack_id` of its own
  `pack.toml`'s declared language is skipped and logged, never listed. A
  hand-placed directory under any other name — `french/` declaring
  `language = "fr"`, say — would otherwise produce a second row for a
  language the release's own pack already covers, one that no Remove
  button can ever act on (`store::remove` looks the directory up by the
  same id it should have been named).
- **There used to be a second root**, `/etc/ritornello/locales/`: a
  hand-written layer an operator edited directly, which outranked every
  installed pack and which an update could never overwrite. The owner
  judged the "my own manual corrections" feature not worth its weight and
  removed it entirely (2026-09-23, no backward compatibility): nothing
  reads that path any more, and a component archive that carries it is
  refused like any other unknown shape
  (`update::archive::ETC_PREFIXES`). A device deployed before this
  delivery may delete `/etc/ritornello/locales` by hand.
- **The resolution chain, per key: chosen language → the device's
  fallback language → English → the key itself.** Each of the first three
  is itself a small stack — an installed pack, before the module's
  embedded text (`Registry::sources_for` enumerates the two, strongest
  first) — and the module's own vocabulary is itself tried before
  `common`'s. Two tiers, times two vocabularies, times three languages: up
  to **twelve** layers can be consulted for one key, in that fixed order
  (`Registry::chain_for`). **The chosen language wins over specificity,
  deliberately**: a generic word `common` happens to carry in the chosen
  language is preferred over a well-chosen, module-specific word from the
  fallback language — someone who asked for a language gets that
  language's vocabulary exhausted before any other language is even
  tried. A missing key never errors: it degrades one language at a time,
  down to showing the bare key as the last resort — a visibly wrong
  string is easier to report than a silently blank one.
- Language **picker** on the config page (`/config`): it lists `en` plus
  the **union of every language at least one module — the core or a
  connected plugin — translates** (`GET /api/locale`'s `locales`,
  `ritornello_i18n::union_of_languages` over every module's installed pack
  and announced catalogue), each shown by its name in its own language
  ("Français", "English"). This replaced an earlier version that listed
  only the core's own `core/<lang>.toml` packs — the origin defect this
  chantier was opened to fix: a plugin could ship a language the core had
  never heard of, and nothing on the page offered it. The change is
  applied live and persisted (`state.json`) — resolution moves entirely
  inside the core, against its shared registry; **no plugin is ever
  notified of it** (language-packs chantier, task 11 retired the
  `SourceReq::SetLocale` frame that used to carry it to source plugins
  only).
- **Completeness and the fallback setting**, next to the picker
  (`LanguageCard.vue`): a language whose union of modules is not fully
  translated shows "core + *N* plugins /*total*" (a whole phrase key with
  named parameters, never a number concatenated onto a label) and a
  second control to pick that language's **fallback** — the device's own
  setting (`PUT /api/locale`'s optional `fallback` field, `fallback_current`
  in the response), offered only among the languages the *core itself*
  ships (`fallback_candidates`, `Registry::core_languages`): the owner's
  rule reserves a fallback to what is guaranteed to resolve everywhere,
  never a plugin-only language. **The chosen language is filtered out of
  its own fallback candidates** — offering French as its own fallback
  would let the control render a no-op and look like it had acted. A
  complete language shows just its name — nothing to annotate, nothing to
  offer a fallback for.
- **The fallback result**, a second line under the completeness
  annotation once a fallback other than `en` is actually picked: "the only
  way to know if the fallback served" — how many of the modules still
  missing in the chosen language the fallback actually closes, as a true
  set union of the two languages' own complete modules (not an upper
  bound), down to "nothing left in English" when it closes every gap.
  Picking `en` itself as the fallback changes nothing over the chosen
  language alone, so this line stays empty rather than repeating the
  completeness annotation right above it.
- **Adding a language**: a gesture on the config page, not a file copy.
  Right under the language picker, `LanguagePacksRow.vue` lists the
  languages a pack is installed for, with "Update" and "Remove", and the
  "Add a language" button opens `AddLanguageDialog.vue`, its mirror of the
  "Add a plugin" dialog, listing the languages the release or a source
  offers and the device has no pack of (each offered pack names its source
  when one is a third party's). Both dialogs run the update check themselves when
  they open (`useUpdateCheck.ts`): nothing when the last check is under an
  hour old and succeeded, one `POST /api/update/check` otherwise, a wait
  and no second enqueue when a job is already running, and a Retry button
  on a failure or a full queue. "Install" / "Update" / "Remove" are
  `POST`/`DELETE /api/languages/{language}` — the
  update worker fetches, verifies and writes the pack itself (see
  [Update card](#update-card)). **One gesture covers a language, not one
  pack:** Install fetches every pack on offer for it, ours and each source's,
  each into its own directory; one refused does not cancel the others, and
  the first refusal is what the page shows. Remove takes every installed pack
  of that language, and puts the interface back in English if that language
  was the one in use. A language with several packs, or whose single pack is
  a third party's, lists one line per pack — where it comes from and its
  installed version, or "Not installed" — and offers Update when any of its
  installed packs has a different version on offer, or Install when a pack
  of it is on offer and not installed (`install_available`: a source's pack
  for a language the device already has). **Both run the language's whole
  install**, so Update also installs a source's pack of that language the
  device does not have yet. The page keeps reading the row for as long as
  the update worker says it is busy: an install begins with a full check,
  which waits up to twenty seconds for silent sources before any pack is
  fetched. A third-party pack is held to its source: its `pack.toml` must name
  the repository that published it, or it is refused (the author side is in
  [plugins.md](plugins.md#publishing-from-your-own-repository)).
  There is no other route: a language nobody
  has published a pack for cannot be added by hand any more.
- **Overlaps, and which pack speaks.** When two installed packs of one
  language carry the same module, the official pack speaks unless the
  operator records a preference. The language card then shows, under that
  language, one selector per shared module (`PUT
  /api/languages/{language}/preference`, `null` to clear it). Between two
  third-party packs, with ours absent from the overlap, the one installed first
  speaks, the id breaking a tie. A preference is
  accepted only for an installed pack that carries that module in that
  language, and at most 256 are stored (422 otherwise; a removal is always
  accepted). A stored preference survives its pack's removal and is simply not
  honoured while the pack is gone. Nothing is shown for a language whose packs
  share no module. A missing key
  or module automatically falls back through the chain above (per-key
  degradation, never an error). A pack file that is present but unreadable
  (permissions, invalid TOML) is ignored **with a trace in the logs**.
- The packs this project ships — French, German, Spanish and Italian,
  one `[<language>]` section each in `deploy/language-packs.toml` — are
  built from `deploy/locales/` by
  `scripts/package-release.sh --languages` — the same path the release
  workflow uses to publish every pack — and `deploy/deploy.sh` places the
  packs it builds under `/etc/ritornello/language-packs/`, exactly as an
  install would.
- **What an update does to a pack, and what it never touches.** No release
  archive carries any translated text at all any more
  (`scripts/packaging.py` stages no locale file for the core or a plugin):
  installing or updating a component writes nothing under
  `/etc/ritornello/language-packs/`, so a component update never touches
  translated text at all — **this used to be false, and was the defect the
  whole language-packs chantier was opened to remove.** A language pack's
  own update is contained: installing `ritornello-lang-<language>` replaces
  only that one pack's own directory under
  `/etc/ritornello/language-packs` (`langpack::store::install` removes the
  old directory first, then writes the new one whole), never any other
  pack's.
- **What picks up an installed or removed pack.** The registry sweeps the
  pack root once, at startup, and again on every `Registry::resweep_async`
  — which `Core::set_locale` and `Core::set_fallback` call. **The config
  page does not call either just because it was saved**: `ConfigView.vue`'s
  `saveDisplay` compares the picked language (and, only while it is
  incomplete, the fallback) against what was last loaded and sends nothing
  to `PUT /api/locale` when neither moved — an operator who hand-edits a
  pack's file directly and re-picks the language already selected sees a
  success toast and no resweep at all. Two gestures actually resweep: `sudo
  systemctl restart ritornello`, or an **actual** change of the interface
  language (or, for an incomplete language, the fallback) — even briefly
  switching away and back counts, since each direction is a real change the
  page does submit. There is no third gesture, and re-selecting the
  language already in force is not the second one.
- **A plugin page's catalog is asked for in an explicit language**, and the
  request waits for `/api/status` — the answer that carries the selected
  language. Asked without it, the core falls back to its own current
  interface language (`AppState.locale_current`, defaulting to `en` only
  when nothing has ever been selected): no plugin process ever holds a
  language of its own to fall back on instead — resolution is the core's
  own registry lookup, by locale, on every request. The bare, unstamped URL
  remains the fallback for the one case where nobody knows the language:
  `/api/status` itself failed.
- **A routed view is not rendered before the catalog has come back.** Not a
  matter of polish: a view mounted without a catalog renders translation
  keys, and while most labels recover on the next render, a dropdown does
  not — the kit's `SelectItemText` hands its text to the Select once, when
  the item mounts, and never re-reads it. `audio_default_device` therefore
  stayed in the audio-output list on the configuration page for the life of
  the page, reported from use. Holding the view back fixes every list at
  once, present and future, where patching each dropdown would have held
  only until the next one was written. "Come back" means **answered or
  failed** — a page withheld forever because `/api/i18n` is down would be
  worse than one showing keys — and the gate is one-way, so the language
  picker does not blank the page each time it is used. The header and the
  bottom nav are deliberately not held back: their labels are plain
  bindings that recover on their own, and hiding the whole chrome would
  trade a fixed defect for a bigger visual jump.

## Theme

The interface offers a mode key and a picker opening a dialog with the
**42 themes** from [tweakcn](https://tweakcn.com) (Apache-2.0). This is a
**device** setting, like the language: it is persisted in `state.json`
(`theme` and `mode` fields) and therefore applies to every browser visiting
the interface. Default: `northern-lights`, light mode.

The mode key cycles through **light, dark and auto**. It shows the current
state, not the next one: the sun or the moon of the mode actually painted,
with a small **A** over it in auto, and the state spelled out in its
tooltip. Auto is stored as the word `auto`, which the core only validates:
each browser resolves it against its own system preference
(`prefers-color-scheme`) before the first paint, and repaints when that
preference changes while the page is open. One device can therefore be dark
on a phone at night and light on a desk at the same moment — the setting is
shared, its resolution is not. A core older than this mode reads `auto` as
unknown and falls back to light, keeping the theme.

The fonts declared by the themes are loaded from a CDN — the interface's
only external resource. Offline, the display falls back to the system font
with no other consequence.

To regenerate the presets from upstream:
`cd web/kit && node scripts/fetch-presets.mjs`.
