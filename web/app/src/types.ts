import type { ModeChoice } from '@ritornello/ui'

/** Wire names of the five contracts a plugin can serve. */
export type Contract = 'source' | 'display' | 'input' | 'metadata' | 'admin'
export interface ContractVersion {
  major: number
  minor: number
}
/** One contract on which a plugin and this core disagree. */
export interface ContractGap {
  contract: Contract
  plugin: ContractVersion
  core: ContractVersion
}
/** Why a plugin was refused, tagged by `reason`. */
export type Refusal =
  | { reason: 'legacy'; found: number }
  | { reason: 'missing_contract'; contract: Contract }
  | { reason: 'unexpected_contract'; contract: Contract }
  | { reason: 'major'; gaps: ContractGap[] }

export interface PluginStatus {
  name: string
  kind: string
  connected: boolean
  admin: boolean
  /** Launched, not yet announced, and **past** the normal timeout: a diagnostic. */
  stalled?: boolean
  /** Launched just now, not yet announced, and that is normal. Mutually
   * exclusive with `stalled`, from which it only differs by the elapsed time —
   * but that difference is everything: "stalled" accuses, "starting" observes. */
  starting?: boolean
  disabled?: boolean
  /** Connected, but its admin page does not answer the ping: a long `set_data`
   * holds its lock (most often a network share). Computed at the time of
   * `/api/status`, so it can change from one refresh to the next. */
  busy?: boolean
  /** Fingerprint of the plugin's UI assets, when it announced one. Absent for
   * a plugin with no admin page, or one predating the field. */
  ui_version?: string
  /** Version of the plugin binary, as its announcement gave it. Absent for a
   * binary predating the field. */
  version?: string
  /** Where this plugin's releases live, as its announcement gave it: a full
   * URL, verbatim and unparsed. Absent for a plugin whose manifest names none
   * or one predating the field. Read by the core — a plugin announcing our own
   * repository is one of ours, anything else is third-party — and relayed here
   * for completeness; the update rows carry the interpreted `owner/repo` as
   * `ComponentOffer.third_party_repo`. */
  repository?: string
  /** Why this plugin was refused, present **only** when it was. Its presence
   * is the refusal itself. */
  incompatible?: Refusal
  /** Contracts on which this plugin is ahead of this core by a minor: it is
   * wired and connected, but some of its features are inactive. Absent when
   * nothing is limited. */
  limited?: ContractGap[]
  /** Declared, and its binary is not on disk. Optional: absent when false. */
  missing_binary?: boolean
  /** A binary sitting in the plugins directory that nothing declares — the
   * twin of `missing_binary`. Computed from the same scan that feeds
   * `ComponentOffer.availability: 'undeclared'` on `/api/update`, so the two
   * payloads cannot disagree about it. Optional: absent when false. */
  undeclared_binary?: boolean
  /** The bare file name in the plugins directory, present only when
   * `undeclared_binary` is true. `name` above is the **component** name,
   * recovered from this file by the core so "Declare" can ask the release
   * for it; erasing the binary directly
   * (`DELETE /api/plugins/binaries/{file}`) has to name the file itself,
   * since a hand-dropped binary may carry no component name the release
   * would recognise at all. */
  binary_file?: string
  /** This undeclared binary's erasure is queued behind the update worker and
   * has not answered yet — an uninstall a moment ago, or a press of "Remove
   * the binary". The row shows that instead of offering either gesture
   * again, and the probe stays armed until it clears. Optional: absent when
   * false. */
  removal_pending?: boolean
  /** This plugin is one of the repository's privileged plugins: its
   * packaging places files a privileged install alone can place (a root
   * service, a systemd unit, a polkit rule), so installing or uninstalling
   * it from this page can only ever do half the job. Optional: absent when
   * false. */
  privileged?: boolean
}
export interface StatusPayload {
  plugins: PluginStatus[]
  active_source: string
  /** Informational: the version of each contract this core speaks, by wire
   * name. The page does not read it to explain a refused or limited plugin:
   * each gap already carries the core's side (`ContractGap.core`). */
  contracts: Partial<Record<Contract, ContractVersion>>
  /**
   * Identifier of this run of the core, used by the shell as the `v=` stamp
   * of a plugin's catalog URL (see `PluginRoute.vue`'s `catalogQuery`).
   *
   * A restart of the core (which is also what a language pack edit ends
   * with) changes it, which is what lets the catalog be served `immutable`
   * without ever going stale.
   */
  session: string
  /**
   * The current UI language, always populated by the core (it defaults to
   * `en` server-side rather than omitting the field). Used as the `lang=`
   * stamp of a plugin's catalog URL, alongside `session`.
   */
  locale: string
}
/**
 * Where one component stands against the release, mirroring
 * `update::state::Availability` field for field.
 */
export type Availability =
  | 'aligned'
  | 'update_available'
  | 'binary_missing'
  | 'not_installed'
  | 'undeclared'
  | 'unknown'

/**
 * One row of `UpdatePayload.components`, mirroring `update::state::ComponentOffer`.
 *
 * `installed`, `offered`: `Option<T>` **without** `skip_serializing_if` on the
 * Rust side, so they serialize as `null` and are typed `T | null` here.
 * `installable`, `third_party_repo`, `needs_installer` **do** carry that
 * attribute, so they are typed `T?` (absent, not `null`) — a different
 * statement: "unknown yet" versus "known to be nothing".
 */
export interface ComponentOffer {
  name: string
  kind: 'core' | 'plugin' | 'third_party' | 'language_pack'
  declared: boolean
  binary_present: boolean
  installed: string | null
  offered: string | null
  availability: Availability
  /** Absent until an archive has been read. `false` is the files plugin. */
  installable?: boolean
  /** For a `third_party` row: the repository its binary announced, as
   * `owner/repo` when that is a GitHub URL the core can address, and the raw
   * announced string when it is not — in which case the row is third-party and
   * **not checkable**, so `offered` stays `null` and `availability` stays
   * `unknown`. Absent on every other kind of row. */
  third_party_repo?: string
  /**
   * A plugin that ships with a companion only (`files` → `files-mount`): the
   * companion's name when this release moves it, or the device cannot tell
   * which version it has. The row is then `installable: false`, and the reason
   * is this, not the plugin being privileged: the update must go through
   * ritornello-install.
   */
  needs_companion?: string
  /**
   * The core's row only: the files its update changes that only
   * ritornello-install places (its systemd units, its polkit rules, its
   * updater), when they differ from — or cannot be compared with — what the
   * installer recorded. The row is then `installable: false`. Empty when the
   * release names none to judge by: still refused, with nothing to name.
   */
  needs_installer?: string[]
  /** A plugin announced by two or more repositories that disagree: every one of them, lowercased and sorted. Absent on every other row. */
  conflict_repos?: string[]
  /** What the offered version speaks, from the catalogue of the release
   * carrying its archive. Absent when that release publishes none. */
  speaks?: Speaks
  /** A plugin row: its verdict against the core it will meet — the offered
   * core when the core has an update, the running one otherwise. Judged from
   * the live announcement when the row installs nothing. */
  with_core?: Fit
  /** A plugin row that installs something: its verdict against the running core. */
  with_running_core?: Fit
  /** A plugin row whose binary announced itself: that binary, left as it is,
   * against the same core as `with_core`. Set with or without an update;
   * absent for a plugin that announced nothing (disabled, not started). */
  installed_with_core?: Fit
  /** The core row only: the offered core breaks the wire against the running one. */
  breaking?: boolean
  /** Set together with `installable: false`: why. */
  not_installable_reason?: NotInstallableReason
}

/** What a component speaks, mirroring `compat::Speaks`. */
export interface Speaks {
  protocol: number
  contracts: Partial<Record<Contract, ContractVersion>>
}

/** A plugin's verdict against one core, tagged by `fit` (`update::state::Fit`). */
export type Fit =
  | { fit: 'compatible' }
  | { fit: 'limited'; gaps: ContractGap[] }
  | { fit: 'refused'; refusal: Refusal }

/** Why a row cannot be installed from the device (`update::state::NotInstallable`). */
export type NotInstallableReason = 'contracts_unpublished'

/** Left by the rollback unit, mirroring `ritornello_updater::rollback::Report`. */
export interface RollbackSummary {
  at_unix_s: number
  restored: string[]
  failed: string[]
  core_restored: boolean
}

/** The payload of `GET /api/update`, mirroring `update::state::UpdateState`. */
export interface UpdatePayload {
  /**
   * Tagged like the Rust enum: `{ kind, detail? }`. `installed` is the
   * transient report of a just-finished install (Ruling 55: added after this
   * type's first draft, adjacently tagged like `failed`) — it does not
   * replace the row flipping to "up to date", which is the durable signal.
   */
  outcome:
    | { kind: 'never_checked' }
    | { kind: 'no_release' }
    /**
     * Something is published and every published release is a prerelease this
     * device declined — a different sentence from `no_release`, because this
     * one names a switch the reader owns.
     */
    | { kind: 'only_prereleases' }
    | { kind: 'ok' }
    | { kind: 'installed'; detail: string }
    | { kind: 'failed'; detail: string }
  release_version: string | null
  release_url: string | null
  last_check_unix_s: number | null
  components: ComponentOffer[]
  /**
   * The offered core breaks the wire against the running one: never installed
   * automatically, it waits for a gesture here (`update_major_waiting`).
   * Always sent by the core.
   */
  major_update_waiting: boolean
  /** What is happening right now, as a catalog message, or `null` when idle. */
  busy: string | null
  /** Left by the rollback unit. `null` when nothing has ever rolled back. */
  last_rollback: RollbackSummary | null
}

export interface AudioDevice { name: string; description: string }
export interface AudioPayload { devices: AudioDevice[]; current: string | null }

/** A preset the user saved: only the ten gains, never `enabled` nor `auto_preamp`. */
export interface EqualizerUserPreset { name: string; gains: number[] }
/**
 * The stored equalizer, mirroring `crates/ritornello-core/src/equalizer.rs`'s
 * `EqualizerSettings`. It is also the `PUT /api/equalizer` body, which is a
 * full replacement: every field is required, unknown fields are refused.
 * `preset` is `builtin:<id>`, `user:<name>` or `null`.
 */
export interface EqualizerSettings {
  enabled: boolean
  auto_preamp: boolean
  gains: number[]
  preset: string | null
  user_presets: EqualizerUserPreset[]
}
/** A builtin preset, its name already translated by the core. */
export interface EqualizerBuiltin { id: string; name: string; gains: number[] }
/** `GET /api/equalizer`. */
export interface EqualizerPayload {
  settings: EqualizerSettings
  bands_hz: number[]
  builtins: EqualizerBuiltin[]
}
/**
 * One candidate language's measured completeness, mirroring
 * `crates/ritornello-core/src/status/locales.rs`'s `LanguageCompleteness`:
 * `complete` is what the owner's display rule pivots on ("nothing shown for
 * a complete language, just its name"), `done`/`total` are the raw numbers
 * the phrase key needs (`{done}`/`{total}`, never a concatenated string).
 */
export interface LanguageCompleteness {
  language: string
  complete: boolean
  done: number
  total: number
  /**
   * Names of the modules `Complete` for this language (fix round 1, task 14
   * review). Lets the SPA compute the true set union between a chosen
   * language and a candidate fallback, instead of `Math.max(chosen.done,
   * fallback.done)` — a bound that was exact only when one language's
   * covered set contained the other's, and reachable up to "N still in
   * English" when the truth was 0, in the exact configuration this feature
   * targets (a plugin-only chosen language, a core-language fallback).
   */
  complete_modules: string[]
}
/**
 * Widened for task 14 of the language-packs chantier (task 12's own report:
 * "task 14 will need to widen it to actually use completeness/
 * fallback_current/fallback_candidates"). Leaving it at `{ locales, current
 * }` compiles fine — a structural interface silently drops the extra JSON
 * fields — but keeps every field task 12 built invisible to the SPA.
 */
export interface LocalePayload {
  locales: string[]
  current: string | null
  /** Completeness for every language in `locales`, in the same order. */
  completeness: LanguageCompleteness[]
  /** The device's persisted fallback language, or `"en"` (never `null`). */
  fallback_current: string
  /** The core's own installed languages only — never the plugin union. */
  fallback_candidates: string[]
  /**
   * One row per language a pack is installed or offered for, mirroring
   * `status::locales::LanguagePackRow`. Keyed by **language**, not by pack
   * id: livraison 2, where several packs may carry one language, is the
   * single place that will need to widen this into a list per language.
   */
  packs: LanguagePackRow[]
}

/**
 * One entry of `LocalePayload.packs`, mirroring
 * `status::locales::LanguagePackRow` field for field. Both `installed` and
 * `offered` are `Option<T>` without `skip_serializing_if` on the Rust side,
 * so they serialize as `null` and are typed `T | null` here, not `T?` —
 * "known to be absent", not "field omitted".
 */
export interface LanguagePackRow {
  language: string
  /** The **official** pack's installed version (third-party packs: `packs`). */
  installed: string | null
  /** The **official** pack's offered version. */
  offered: string | null
  /**
   * Some pack of the language — ours or a third party's — is installed and
   * offered in another version. Decided by the core, so a language whose
   * official pack is current still shows Update for a third party's news.
   */
  update_available: boolean
  /**
   * Some pack of the language is offered and not installed — on a language
   * that already has one, a source's pack for it. Decided by the core; the
   * row's Install runs the language's whole install, which fetches it.
   */
  install_available: boolean
  /** Every pack of the language: the official one first, then third parties. */
  packs: LanguagePackDetail[]
  /** One entry per module two installed packs of the language both carry. */
  overlaps: LanguagePackOverlap[]
}

/** One pack of a language, mirroring `status::locales::PackDetail`. */
export interface LanguagePackDetail {
  id: string
  /** Lowercased `owner/repo`, or `null` for Ritornello's own pack. */
  source: string | null
  installed: string | null
  offered: string | null
}

/**
 * A module two installed packs carry, mirroring `status::locales::Overlap`:
 * `packs` in the order they speak, `active` (the first) is the one that does.
 */
export interface LanguagePackOverlap {
  module: string
  packs: string[]
  active: string
}

/**
 * The language gesture `ConfigView` currently has enqueued, and which one it
 * is — fix round 1, finding 3 of task 10's review. `LanguagePacksRow` used to
 * receive just the busy language and guess the verb from `row.installed`
 * (installed → "removing", not installed → "installing"), which happened to
 * work only because the one thing ever writing that field was this same
 * component's own click. A row that licenses both "Update" and "Remove" (a
 * pack installed, with a newer one offered) makes that guess wrong for an
 * Update in flight — `row.installed` stays non-null, so the guess said
 * "removing" for an install. Named by the side that starts the gesture
 * (`ConfigView`), never reconstructed by the side that only renders it.
 */
export interface LanguageBusy {
  language: string
  action: 'install' | 'remove'
}
export interface ThemePayload { theme: string; mode: ModeChoice }
export interface LogsPayload { lines: string[] }
/** The three values of `settings.startup_power`, on the core side as on the UI side. */
export type StartupPower = 'on' | 'standby' | 'previous'

/**
 * The order of a date's components, as the device writes it. A closed choice
 * and not a free pattern: a faulty pattern would yield an empty display.
 */
export type DateFormat = 'day_month_year' | 'year_month_day' | 'month_day_year'

/** `off`, `check`, `check_and_install`, or `check_and_install_all` (third-party plugins included), mirroring `update::schedule::UpdatePolicy`. */
export type UpdatePolicy = 'off' | 'check' | 'check_and_install' | 'check_and_install_all'

/** Mirrors `update::sources::SourceKind`. */
export type SourceKind = 'official' | 'announced' | 'added'

/** Mirrors `update::sources::SourceReport`: what the last check learned from one repository. */
export interface SourceReport {
  answered: boolean
  plugins: string[]
  languages: string[]
}

/** Mirrors `update::sources::SourceRow`, one row of `GET /api/update/sources`. */
export interface SourceRow {
  /** Lowercased `owner/repo`, or the raw announced text when it is not addressable. */
  repo: string
  kind: SourceKind
  /** The plugins whose announcement named this repository. */
  announced_by: string[]
  /** `false`: shown, never queried. */
  queryable: boolean
  /** Whether the operator added it, and so can remove it. */
  stored: boolean
  /** `null` before any check has answered for this row. */
  report: SourceReport | null
}

/** Mirrors `update::schedule::Weekday`. */
export type Weekday =
  | 'sunday' | 'monday' | 'tuesday' | 'wednesday' | 'thursday' | 'friday' | 'saturday'
/**
 * Mirrors `update::schedule::UpdateCadence`, adjacently tagged
 * (`#[serde(tag = "kind", content = "day")]`): daily carries no day, weekly
 * names one.
 */
export type UpdateCadence = { kind: 'daily' } | { kind: 'weekly'; day: Weekday }

/** Behavior settings, as served by `GET /api/settings`. */
/**
 * Where each piece of what is displayed comes from: the contributor retained
 * for each filled field, and those who searched without finding anything.
 */
export interface Provenance {
  /** By field name: `artist`, `title`, `album`, `year`, `duration`, `links`, `cover`, `lyrics`. */
  fields?: Record<string, string>
  /** The plugins that searched and found nothing for this track. */
  misses?: string[]
  /**
   * Who **reworked** a field without being its source, by field name.
   *
   * Complements `fields` instead of replacing it: "Title: icy, split by
   * musicbrainz" states both facts.
   */
  derived?: Record<string, string>
}

/**
 * The lyrics, `GET /api/lyrics/{key}`. Mirror of the core's `RenderedLyrics`:
 * both keys are always present. `synced` holds the timed lines in order,
 * `plain` the untimed text; either can be `null`.
 */
export interface RenderedLyrics {
  synced: { t_ms: number; text: string }[] | null
  plain: string | null
}

/**
 * Snapshot of the cover cache, `GET /api/cover-cache`. Mirror of
 * `cover::CacheSnapshot` — the field names are the contract, and TypeScript
 * sees nothing of a JSON, so a rename on either side breaks the panel in
 * silence.
 */
export interface CachePayload {
  thumbnails: number
  thumbnails_bytes: number
  full_sizes: number
  full_sizes_bytes: number
  renditions_built: number
  /** Always `thumbnails_bytes + full_sizes_bytes` — see `CacheSnapshot`. */
  used_bytes: number
  budget_bytes: number
}

export interface SettingsPayload {
  volume_repeat_initial_ms: number
  volume_repeat_interval_ms: number
  /**
   * Behavior at service startup: `on` wakes the active source, `standby`
   * leaves the device in standby, `previous` resumes the state it had at the
   * last shutdown.
   */
  startup_power: StartupPower
  /**
   * The order of a date's components. Two separate settings and not a single
   * pattern: the order of a date and the 12/24 h choice do not vary together
   * from one country to another.
   */
  date_format: DateFormat
  /** 24 h clock (`13:05`) rather than 12 h (`1:05 PM`). */
  clock_24h: boolean
  /** Display duration of the volume/mute overlay and of the sources' ephemeral messages. */
  overlay_ms: number
  /** Input window of the remote's `+10` accumulation (time left for the second press). */
  tens_window_ms: number
  /**
   * Memory budget for the covers the core keeps at hand, in mebibytes.
   *
   * Outside the greyed-out re-encoding box: this bound applies no matter
   * what, like the source cap just below.
   */
  cover_cache_budget_mio: number
  /**
   * Cap on a cover **downloaded from the internet**, in mebibytes. The
   * counterpart of `cover_source_max_mio` for a third-party origin rather
   * than a trusted disk or share.
   */
  cover_download_max_mio: number
  /**
   * Cap of the **source** cover, in mebibytes. Always applied, whether
   * re-encoding is active or not — it is the only guard that remains when it
   * is unchecked, and the reason the UI takes it out of the greyed-out box.
   */
  cover_source_max_mio: number
  /** Re-encode covers into a thumbnail, or push the source as-is. */
  cover_rendition: boolean
  /** Longest side of the thumbnail, in pixels. Rendition only. */
  cover_max_edge_px: number
  /** JPEG quality of the thumbnail. Rendition only, and ignored if the image has an alpha channel. */
  cover_jpeg_quality: number
  /** Weight under which a cover is pushed without being re-encoded, in kibibytes. */
  cover_passthrough_max_ko: number
  /** Cap of pixels to decode, in megapixels. Rendition only. */
  cover_max_pixels_mpx: number
  /** Step of the "forward" / "rewind" keys, in seconds. */
  seek_step_s: number
  /** Nothing, check only, or check and install. See `UpdatePolicy`. */
  update_policy: UpdatePolicy
  /** Local hour (0-23) an automatic run may fire at. */
  update_hour: number
  /** How often an automatic run is due. */
  update_cadence: UpdateCadence
  /**
   * Offer prereleases too, from our repository and from every third-party
   * one. False by default: a prerelease is something an owner opts into,
   * never something a device starts installing on its own.
   */
  update_prereleases: boolean
  /**
   * The end mode the sleep timer menu opens on: the last one used, which the
   * core remembers on each `SetSleepTimer` and keeps across a `PUT`.
   */
  sleep_timer_mode: SleepMode
  /** The sound played on the device at every lock change; `none` is silence. */
  lock_sound: LockSound
  /** The loudness of the lock sound, 1 to 4; 2 is the reference. */
  lock_sound_volume: LockSoundVolume
  /**
   * The alarm clocks. Part of the full replace a `PUT /api/settings` is: a
   * body without them empties the list.
   */
  alarms: Alarm[]
}
/** What an alarm plays. Mirrors `state::AlarmTarget` (tagged by `kind`). */
export type AlarmTarget = { kind: 'resume' } | { kind: 'source'; name: string }
/** The sleep timer an alarm arms when it fires. Mirrors `state::AlarmSleep`. */
export interface AlarmSleep { minutes: number; mode: SleepMode }
/**
 * One alarm clock. Mirrors `state::Alarm`. `id` is assigned by this page
 * (highest + 1) and only identifies the alarm within the list; `sleep_after`
 * is absent, never `null`, when the alarm arms no sleep timer.
 */
export interface Alarm {
  id: number
  enabled: boolean
  hour: number
  minute: number
  days: Weekday[]
  target: AlarmTarget
  volume: number
  sleep_after?: AlarmSleep
}
/**
 * State of the player, as pushed by `/api/player`: everything that is volatile.
 *
 * A single, flat object for a single panel. `/api/status` carries alongside
 * the navigation contract, structurally stable and read once at mount time —
 * which is why the volume is not in it.
 *
 * The track's fields are optional: any available information is displayed,
 * even partial. `origin` says who provided it — `"icy"` for what the stream
 * announces itself, otherwise the name of the `metadata` plugin that won.
 */
export interface PlayerPayload {
  source: string
  volume: number
  muted: boolean
  standby: boolean
  /**
   * Numbered key matching what is playing (radio preset, cd track), as the
   * active source declared it — this is what the remote highlights. `null`:
   * nothing is playing, or nothing declared.
   */
  preset: number | null
  /**
   * Number of presets the active source declares (radio stations, cd tracks),
   * or `null` if it does not declare it — the grid then falls back to the 9
   * historical bare keys. `0` is meaningful ("nothing to number", e.g. cd
   * without a disc) and distinct from `null`.
   */
  preset_count: number | null
  /**
   * Readable name the active source gives to the current preset (configured
   * station name for the radio), or `null` when it declares none (the cd, or
   * nothing playing). Lives and dies with `preset`.
   */
  preset_name: string | null
  /**
   * Where what is playing comes from, as the active source worded it: the
   * stream URL of a station, the `smb://` address or the path of a file.
   * Absent when nothing plays or the source declares none (the cd).
   */
  location?: string
  /**
   * The device's wall clock (ms since the epoch) when the core sent this
   * frame. Stamped at send time, so a later connection reads a later instant.
   * Optional: absent from a frame of an older core.
   */
  device_unix_ms?: number
  /**
   * The browser's `Date.now()` when this frame was received, set by
   * `usePlayer` (never sent). Paired with `device_unix_ms`, it carries the
   * device's clock forward between frames (`deviceNowMs`).
   */
  received_at_ms?: number
  /**
   * Already translated state sentence: the status declared by the source
   * ("NO DISC") or the standby word resolved by the core. `null` when there
   * is nothing to say.
   */
  status: string | null
  /**
   * Overlay in progress on the display side. The SPA ignores it — it already
   * shows the volume in plain text, and a browser screen does not have the
   * width constraints of a twenty-column display — but the field travels
   * because the payload is unique.
   */
  overlay: unknown | null
  artist: string | null
  title: string | null
  album: string | null
  /**
   * Release year, when a contributor knows it.
   *
   * Optional, like `links`: the core **omits** the field rather than emitting
   * a `null`, so that a frame without a year stays byte-for-byte identical to
   * what it was before this work.
   */
  year?: number | null
  /**
   * The listening platforms where this track can be found.
   *
   * Absent from the frame when the list is empty, hence optional: the core
   * omits the field rather than emitting an empty array. `platform` is a
   * closed set on the protocol side, and the URL has already been validated
   * against that platform's host — so the UI has nothing to re-check before
   * turning it into a link.
   */
  links?: { platform: 'youtube' | 'deezer' | 'apple_music'; url: string }[]
  duration_s: number | null
  origin: string | null
  /** Local URL of the cover, served by the device. Never an external URL. */
  cover_href: string | null
  /** Who provided the cover: name of the Source, `tags`, or name of the plugin. */
  cover_origin: string | null
  /**
   * Local URL of the retained lyrics (`/api/lyrics/{key}`), served by the
   * device. Absent when no lyrics are known for what is playing.
   */
  lyrics_href?: string | null
  /** The lyrics carry timed lines. Absent when false. */
  lyrics_synced?: boolean
  /** Who provided the lyrics: the source (a sidecar `.lrc`) or a plugin. */
  lyrics_origin?: string | null
  /**
   * Where each field comes from, and who searched without finding.
   *
   * Optional: the core omits it when it has nothing to say, and a frame
   * emitted by an earlier version does not carry it.
   */
  provenance?: Provenance
  /**
   * Where what is playing stands, in seconds, at the instant the frame was
   * published — the core pushes one per second during playback. `null` when
   * nobody knows: nothing is playing, or it is a stream that no `metadata`
   * plugin tracks.
   */
  position_s: number | null
  /**
   * What is playing accepts a seek. Distinct from "a duration is known":
   * Radio France announces the duration of a track on a live stream that
   * cannot be rewound. This field, and it alone, makes the bar clickable.
   */
  seekable: boolean
  /**
   * The active source has something to eject: this is what greys out the
   * Eject key anywhere but on the cd player. A capability of the **source**,
   * not of the content — an empty tray opens too.
   *
   * False by default, and absent from the frame when false (like `seekable`):
   * not knowing means offering nothing.
   */
  can_eject: boolean
  /**
   * The active source has a finite list to shuffle or repeat (radio has
   * none). This is the capability the web remote reads to grey out the
   * random/repeat keys — not `random`/`repeat` below, which say
   * whether a mode is *on*, a different question.
   *
   * Same convention as `can_eject`: `false` by default, not knowing means
   * offering nothing.
   */
  has_finite_list: boolean
  /**
   * Random play is on. The setting behind it is persisted like `volume` and
   * survives a source change or standby, but what arrives here is that
   * setting **masked by `has_finite_list`**: a mode the active source cannot
   * honour is a mode the device is not in, and the core refuses to arm one
   * there. So this is never `true` while `has_finite_list` is `false` —
   * which is what keeps the greyed keys on the radio from also showing
   * themselves as pressed.
   */
  random: boolean
  /**
   * The repeat setting: absent when off, `all` or `one`. Same masking and
   * the same relation to `has_finite_list` as `random`.
   */
  repeat?: Repeat
  /**
   * What the player is doing: `playing`, `paused`, or absent when nothing is
   * playing. This is what picks the play button's icon (▶ or ❚❚). The field
   * was already travelling without being read.
   */
  playback?: Playback
  /** The sleep timer, while one runs; absent otherwise. See `SleepTimerState`. */
  sleep_timer?: SleepTimerState
  /** The next alarm to fire, absent when none is enabled. See `NextAlarm`. */
  next_alarm?: NextAlarm
  /**
   * The remote lock: `true` while the input plugins that honour it (not the
   * page, not mpd) ignore physical keys. Absent when unlocked. A restart
   * forgets it, except the one an update provokes.
   */
  input_locked?: boolean
  /**
   * At least one connected input plugin honours the lock. Absent when none
   * does: the padlock is then greyed while unlocked, since locking would lock
   * nothing.
   */
  input_lock_available?: boolean
}
/** The sound played on the device at every lock change; `none` is silence. Mirrors the core's `lock_sound::LockSound`. */
export type LockSound = 'none' | 'a' | 'b' | 'c' | 'd' | 'e'
/** The lock sound's loudness step; 2 is the reference. Mirrors the core's `lock_sound::LockVolume`. */
export type LockSoundVolume = 1 | 2 | 3 | 4
/** What a sleep timer does when its time is up. Mirrors `ritornello_proto::SleepMode`. */
export type SleepMode = 'immediate' | 'fade' | 'end_of_track'
/** Where a running sleep timer stands. Mirrors `ritornello_proto::SleepPhase`. */
export type SleepPhase = 'armed' | 'waiting_end_of_track' | 'fading'
/**
 * A running sleep timer, mirroring `ritornello_proto::SleepTimerState`.
 *
 * `ends_at_unix_s` is the device's wall-clock deadline (while waiting for
 * the end of a track: the cap; while fading: the end of the fade). The core
 * does not republish every second: the page counts down by itself.
 */
export interface SleepTimerState {
  ends_at_unix_s: number
  mode: SleepMode
  phase: SleepPhase
}
/**
 * The next alarm to fire, in the device's local time. Mirrors
 * `ritornello_proto::NextAlarm`, whose weekday names are the same as
 * `update::schedule::Weekday`'s (`Weekday` above).
 */
export interface NextAlarm {
  weekday: Weekday
  hour: number
  minute: number
}
/** The argument of `SetSleepTimer`. */
export interface SleepTimerArg { minutes: number; mode: SleepMode }
/**
 * `arg` also carries a boolean (`SetRandom`), a repeat value (`SetRepeat`),
 * a source name (`SelectSource`) or a duration and an end mode
 * (`SetSleepTimer`).
 */
export type Command = { cmd: string; arg?: number | boolean | Repeat | string | SleepTimerArg }
/** The repeat setting of the device. */
export type Repeat = 'off' | 'all' | 'one'
/** What the player is doing. Absent from the frame when it is stopped (`seekable` idiom). */
export type Playback = 'playing' | 'paused'
/** A named preset as `GET /api/presets` serves it. */
export interface NamedPreset { index: number; name: string }
/** A source and its list; `presets` is absent when it does not enumerate. */
export interface SourcePresets { name: string; icon?: string; presets?: NamedPreset[] }
/** The catalog of sources, as the core broadcasts it to the displays. */
export interface PresetsPayload { sources: SourcePresets[] }
export interface SystemUsage { total_kb: number; available_kb: number }
/**
 * One process of the Ritornello tree, as served by
 * `GET /api/system/processes` behind the `(?)` of the Memory card.
 *
 * `percent` and `age_s` are nullable for the same reason as the fields of
 * `SystemPayload`: a machine whose `MemTotal` or uptime is unreadable still
 * has a list to show, it just cannot say what share of the whole a line is.
 */
export interface ProcessEntry {
  pid: number
  name: string
  rss_kb: number
  percent: number | null
  age_s: number | null
}

/** `GET /api/system/processes`. Never `null`: an empty list is an answer. */
export interface ProcessesPayload { processes: ProcessEntry[] }

/**
 * OS metrics, as served by `GET /api/system`.
 *
 * Any field the machine does not expose is `null` — no thermal sensor, no
 * cpufreq, no under-voltage probe — and the view displays "—" without
 * treating that as a failure. The key set, however, is stable.
 */
export interface SystemPayload {
  temperature_c: number | null
  cpu_mhz: number | null
  load: [number, number, number] | null
  cpus: number | null
  memory: SystemUsage | null
  disk: SystemUsage | null
  under_voltage: boolean | null
  /** Under-voltage that occurred since boot (sticky firmware bit), distinct
   *  from `under_voltage` (the instantaneous alarm): an episode lasts a few
   *  milliseconds to a few seconds and a 5 s probe has little chance of
   *  landing right on it, whereas this bit stays true until the next boot. */
  under_voltage_since_boot: boolean | null
  uptime_s: number | null
  service_uptime_s: number
  hostname: string | null
  ip: string | null
  os: string | null
  kernel: string | null
  version: string
  can_power_off: boolean
  can_reboot: boolean
  /**
   * Did logind answer the startup probe, whatever its answer was? Separates
   * the two causes of a greyed-out button: a refusal calls for the polkit
   * rule, no answer calls for a running `systemd-logind`. Two different
   * repairs, hence two sentences.
   */
  logind_reachable: boolean
  /**
   * Cumulative counters from `/proc/stat` since boot — never a percentage:
   * two tabs probing out of phase would corrupt a delta computed on the core
   * side. The view compares them between two successive probes.
   */
  cpu_total_jiffies: number | null
  cpu_idle_jiffies: number | null
  /** The owner acknowledged the under-voltage of this boot
   *  (`POST /api/system/under-voltage/acknowledge`): qualifies
   *  `under_voltage_since_boot` only, never the live `under_voltage`. */
  under_voltage_acknowledged: boolean
  /** The device's IANA zone, read from `/etc/localtime`; `null` when the
   *  link names none the core recognises. */
  timezone: string | null
  /** The device's current offset from UTC, seconds east; `null` when the
   *  core could not compute it. */
  utc_offset_seconds: number | null
  /** The device's clock (Unix seconds) when it answered: the Time card
   *  shows the device's time, not the browser's. */
  device_unix_s: number
  /** Polkit lets the core change the zone. False when the operator declined
   *  that grant at installation — but also when polkit did not answer, which
   *  `timezone_polkit_answered` tells apart. Meaningful only when
   *  `timedated_reachable`. */
  timezone_settable: boolean
  /** Did timedated answer the startup probe, whatever its answer was? Same
   *  split as `logind_reachable`: two causes, two repairs, two sentences. */
  timedated_reachable: boolean
  /** Did polkit give a yes or a no at the startup probe? False when polkitd is
   *  absent or too slow to start: then `timezone_settable` being false says
   *  nothing about what was allowed at install, and the page must not say it
   *  does. */
  timezone_polkit_answered: boolean
}
