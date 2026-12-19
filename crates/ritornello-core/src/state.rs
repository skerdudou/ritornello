use anyhow::Result;
use crate::equalizer::EqualizerSettings;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// What the device does with the active source when the process starts.
/// Read once, at launch, by `Core::startup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupPower {
    /// Wake the active source: the device plays again on its own.
    #[default]
    On,
    /// Configure mpv but leave the source asleep, standby on the display.
    Standby,
    /// Whatever the device was doing when it last wrote its state
    /// (`PersistedState::standby`) — on after a crash mid-listening,
    /// standby after a power cut that followed a deliberate standby.
    Previous,
}

/// How a date is written on this device.
///
/// **A closed choice and not a free pattern.** The owner asked for two separate
/// settings, date and time; a `strftime`-style pattern would be more flexible
/// and would give a blank display at the first faulty pattern, on a living-room
/// device where nobody reads a log. Three shapes cover what countries actually
/// write, and each is tamper-proof.
///
/// The **separator** belongs to the shape and is not one more setting:
/// `2026-12-31` with slashes is read nowhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateFormat {
    /// `31/12/2026` — the French shape, and the default.
    #[default]
    DayMonthYear,
    /// `2026-12-31` — ISO 8601, the one that sorts.
    YearMonthDay,
    /// `12/31/2026` — the North American shape.
    MonthDayYear,
}

/// Behavior settings, edited on the config page (`PUT /api/settings`).
/// Container-level `serde(default)`: a partial block in a hand-edited
/// state.json fills in with defaults instead of failing to load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Hold-to-repeat: delay before the first repeated volume step.
    pub volume_repeat_initial_ms: u32,
    /// Hold-to-repeat: delay between subsequent volume steps.
    pub volume_repeat_interval_ms: u32,
    /// On, standby, or "as it was" at launch — see `StartupPower`.
    pub startup_power: StartupPower,
    /// How long the volume/mute overlay and sources' transient messages
    /// (e.g. "empty preset") stay on screen before the permanent view
    /// reappears. Deliberately a separate field from `tens_window_ms`,
    /// not shared: this overlay hides the "now playing" view and may want
    /// to shrink one day, while the tens-offset window below must stay
    /// comfortable regardless — coupling them would forbid tuning either
    /// on its own.
    pub overlay_ms: u32,
    /// How long the remote's pending `+10`/`+20`/... offset stays armed,
    /// shown as the `+NN` overlay: the time left to press the second
    /// digit. Independent from `overlay_ms` for the same reason in
    /// reverse — see that field's comment. The core stores each overlay's
    /// own deadline (`overlay: Option<(Overlay, Instant)>`), so
    /// `show_tens_overlay` reading this field and `expire_overlay`
    /// staying oblivious to which duration produced the deadline keeps
    /// the offset and its overlay disarming together **on expiry**,
    /// whatever the two values are. That alone would not be enough: the
    /// overlay slot can also be taken over before its deadline — by the
    /// abandon guard in `apply_command`, or by a source's transient
    /// message in `handle_source_update` — and both of those explicitly
    /// clear the offset too, so it never survives behind a display that
    /// no longer shows it.
    pub tens_window_ms: u32,
    /// Step of the "seek forward" / "seek backward" keys, in seconds.
    ///
    /// Adjustable where the volume step is fixed, because the right value
    /// depends on what one listens to: ten seconds to catch a sentence again,
    /// a minute to cross a movement.
    pub seek_step_s: u32,

    // ---- How the device writes a date and a time ---------------------------
    //
    // **Two settings and not one**, at the owner's request, and the separation
    // is defensible: the order of a date's components and the 12/24 h choice
    // do not vary together from one country to another. One English speaker
    // may want `2026-12-31` and 24 h, another `12/31/2026` and 12 h.
    //
    // They serve two audiences, and that is why they live here rather than in
    // each consumer: the time on the display in standby, and the date of the
    // "last errors" on the System page.
    //
    // **No timezone setting**, and that is deliberate: the display runs *on*
    // the device, so its clock is already the right one; the web page formats
    // on the browser side, hence in the timezone of whoever is looking — which
    // is right for a phone that travels. One more setting could only
    // contradict one of the two.
    /// The order of a date's components. See `DateFormat`.
    pub date_format: DateFormat,
    /// 24-hour time (`13:05`) rather than 12-hour (`1:05 PM`).
    pub clock_24h: bool,

    // ---- Covers: what is kept, then what is read, then what is produced ----
    //
    // Eight settings in three groups, in **one card**, in the order a reader
    // meets them. They were briefly drawn as two cards ("what is kept in
    // memory", "what is read to publish"); the distinction is real and the
    // field help below still carries it, but as card titles the two read as
    // unrelated rubrics, and they left the page's table of contents
    // announcing a heading no card carried.
    //
    // `cover_cache_budget_mio` comes first: it bounds what the appliance
    // *holds*, and is the only one of the eight that says nothing about any
    // single cover.
    //
    // `cover_download_max_mio` and `cover_source_max_mio` bound what the core
    // agrees to bring in — the first for the internet only, the second for
    // every source. Both live outside the switch: `cover_source_max_mio` is
    // the only protection left when re-encoding is disabled, and the cheapest
    // of all, since it is judged on the file size without reading a byte of
    // its content.
    //
    // The remaining five are the switch (`cover_rendition`) and the four
    // settings that only describe the **rendition** — what the core makes to
    // push onto a socket. Switch unchecked, none of those four means anything:
    // the source leaves as is.
    /// Memory allowed to the covers the device keeps at hand, in mebibytes.
    ///
    /// **The budget, not a count** — and that inversion is the point. A number
    /// of entries said nothing about memory: one had to multiply it by two
    /// other settings to learn what it cost, and the product could reach
    /// absurd values without anything objecting. Here the figure the user
    /// reads *is* the memory, and the number of covers becomes a consequence
    /// the page estimates for them.
    ///
    /// What it bounds: the bytes of covers downloaded from the internet, and
    /// the retained thumbnails. A local cover — a `folder.jpg` on a share or a
    /// picture embedded in the audio file — costs only a path, so it weighs on
    /// this budget solely through its thumbnail.
    pub cover_cache_budget_mio: u32,

    /// Cap on a cover **downloaded from the internet**, in mebibytes.
    ///
    /// Was a hard-coded constant, and its value was chosen against a measured
    /// case: the bare `front` of the Cover Art Archive weighs 2,670,705 bytes
    /// where `front-500` returns 75,249. Two mebibytes rules the first out and
    /// lets the second through.
    ///
    /// **The counterpart of `cover_source_max_mio`, and the pair is
    /// deliberate.** One bounds what the device accepts to *download* from a
    /// third party on the internet; the other what it accepts to *read* from a
    /// disk or a share it trusts. Two origins, two questions, two answers —
    /// rather than one figure that would have to mean both.
    pub cover_download_max_mio: u32,

    /// Cap of the **source** cover, in mebibytes.
    ///
    /// Always active, re-encoding or not. Bounded by
    /// `ritornello_proto::COVER_MAX_BYTES` (20 MiB) by validation, and that is
    /// structural: this constant is a **protocol** promise — it tells the
    /// plugins the maximum they can receive, and the MPD plugin sizes its own
    /// bounds on it without being able to consult the core's settings. This
    /// field can therefore only lower it.
    pub cover_source_max_mio: u32,

    /// Re-encode covers before pushing them, or push the source as is?
    ///
    /// Unchecked, the core no longer decodes anything: it pushes the original
    /// bytes, and the memory peak of a publication becomes that of the source
    /// image again (close to 72 MiB for a 20 MiB cover, between the bytes,
    /// their base64 and the JSON line) instead of ~1.8 MiB for a thumbnail. It
    /// is a defensible choice — a display that wants full resolution, a
    /// machine that has the RAM — but it must be made knowingly.
    pub cover_rendition: bool,

    /// Longest side of the thumbnail, in pixels. The ratio is preserved.
    pub cover_max_edge_px: u32,

    /// JPEG quality of the thumbnail, from 1 to 100.
    ///
    /// Only applies to JPEG: a cover with an alpha channel is re-encoded as
    /// PNG, losslessly, because flattening its transparency onto a guessed
    /// background would be a visual choice the device has no business making.
    pub cover_jpeg_quality: u8,

    /// Weight under which a cover is pushed **without being re-encoded**, in
    /// kibibytes.
    ///
    /// The low threshold, and only that: an image already lighter than this —
    /// and no wider than `cover_max_edge_px` — is served as it is, because
    /// re-encoding it would not meaningfully lighten it. It is also the rule a
    /// **supplied** thumbnail is accepted on (`cover_thumb` in the protocol).
    ///
    /// It replaced a single number that was compared to *two* different things:
    /// the weight of the original as this threshold, and the weight of the
    /// produced thumbnail as a net that dropped the cover. Two opposite
    /// intentions on one knob, which is why no value ever felt right. The net
    /// now lives in `Rendition::net`, is derived from the edge, and is not a
    /// setting at all.
    ///
    /// Getting it wrong is cheap: at worst an image is re-encoded that needed
    /// not be, or one slightly heavier is pushed. That is what distinguishes
    /// it from the net it used to share a number with.
    pub cover_passthrough_max_ko: u32,

    /// Cap of **pixels** to decode, in megapixels.
    ///
    /// The anti-decompression-bomb guard, and the only one that really counts:
    /// the dimensions are read in the header **before any allocation**, and a
    /// file that exceeds them is refused without being decoded. A 200 KiB PNG
    /// can announce 30000 × 30000 pixels, i.e. 3.6 GiB of decoded buffer — the
    /// file size says nothing about the decoding cost, and that is exactly
    /// what this setting bounds where `cover_source_max_mio` can do nothing.
    ///
    /// Its label in the UI carries the `w × h × 4` computation, because the
    /// useful value is not the number of megapixels but the mebibytes they
    /// cost: 16 Mpx is 64 MiB of buffer.
    pub cover_max_pixels_mpx: u32,

    // ---- Automatic updates: when, not whether or how -----------------------
    //
    // The check and install gestures themselves live in `update`; this is
    // only the schedule that decides when they happen on their own. See
    // `crate::update::schedule::due`, the pure function these three feed.
    /// Nothing, check only, or check and install. See `UpdatePolicy`.
    pub update_policy: crate::update::schedule::UpdatePolicy,
    /// Local hour of the automatic run, 0-23.
    pub update_hour: u32,
    /// Every day, or one chosen weekday.
    pub update_cadence: crate::update::schedule::UpdateCadence,
    /// Offer prereleases too — betas and release candidates — from our
    /// repository and from every third-party one alike.
    ///
    /// It governs **every** check, the scheduled one and the button on the
    /// update card, because it says what this owner is willing to be offered
    /// and not when to look. Drafts are dropped whatever it says: see
    /// `update::release::parse_releases`.
    ///
    /// False by default, and that default is the same judgement as
    /// `update_policy`'s `Off`: unfinished software is something an owner asks
    /// for, never something a device starts installing because nobody said
    /// otherwise.
    pub update_prereleases: bool,

    /// How the sleep timer ends, as last chosen in its menu: remembered from
    /// one timer to the next, so the menu opens on the previous choice.
    ///
    /// Written by the core when a timer is armed (`Command::SetSleepTimer`),
    /// never by the config page: `Core::set_settings` keeps the core's own
    /// value over whatever a `PUT /api/settings` carries.
    ///
    /// Lenient at load: a mode this core does not know (written by a newer
    /// one before a rollback) reads as `Fade` instead of taking `load`'s
    /// all-or-nothing path, which would reset every other setting.
    #[serde(deserialize_with = "lenient_sleep_mode")]
    pub sleep_timer_mode: ritornello_proto::SleepMode,

    /// The sound played when the physical remote is locked or unlocked
    /// (`None` is silence).
    ///
    /// Lenient at load: a value this core does not know (written by a newer
    /// one before a rollback) reads as `A` instead of taking `load`'s
    /// all-or-nothing path, which would reset every other setting.
    #[serde(deserialize_with = "lenient_lock_sound")]
    pub lock_sound: crate::lock_sound::LockSound,

    /// The loudness of the lock chime, 1 to 4 (level 2 is the reference).
    ///
    /// Lenient at load: a level this core does not know reads as 2 instead
    /// of taking `load`'s all-or-nothing path, which would reset every other
    /// setting.
    #[serde(deserialize_with = "lenient_lock_sound_volume")]
    pub lock_sound_volume: crate::lock_sound::LockVolume,

    /// The alarm clocks, as edited on the config page (`PUT /api/settings`).
    /// Lenient at load, element by element: see `lenient_alarms`.
    #[serde(deserialize_with = "lenient_alarms")]
    pub alarms: Vec<Alarm>,
}

/// One alarm clock: a time of day, the days it rings on, and what it plays.
///
/// The ids are assigned by the SPA (highest + 1) and only have to be unique
/// within the list; the core never reuses one for anything but identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    pub id: u32,
    pub enabled: bool,
    pub hour: u8,
    pub minute: u8,
    /// Never empty once validated; the order is irrelevant.
    pub days: Vec<ritornello_proto::Weekday>,
    pub target: AlarmTarget,
    /// Volume the alarm sets, 0..=100.
    pub volume: u8,
    /// An optional sleep timer armed when the alarm fires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep_after: Option<AlarmSleep>,
}

/// What an alarm plays: whatever was playing last, or a named source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AlarmTarget {
    Resume,
    Source { name: String },
}

/// A local minute: the local day (`schedule::day_key`), hour and minute.
/// Two different UTC minutes share one when the clock goes back an hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalMinute {
    pub day_key: i64,
    pub hour: u8,
    pub minute: u8,
}

/// The sleep timer an alarm arms when it fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlarmSleep {
    pub minutes: u16,
    pub mode: ritornello_proto::SleepMode,
}

/// Bounds of the menu's sleep timer, in minutes (`Command::SetSleepTimer`;
/// `Command::ExtendSleepTimer` reads the top). Zero is a timer: due at once,
/// which is how "end of track" is asked for with less than a minute of the
/// song left. Ten hours at the top: past that it is no longer a timer to
/// fall asleep with.
pub const SLEEP_TIMER_MINUTES: std::ops::RangeInclusive<u16> = 0..=600;

/// Bounds of an alarm's `sleep_after`, in minutes: the menu's, without zero
/// (an alarm that turns itself off the instant it rings is a mistake).
pub const ALARM_SLEEP_MINUTES: std::ops::RangeInclusive<u16> = 1..=600;

/// What is wrong with an alarm list. One list of rules for both readers: a
/// `PUT /api/settings` refuses the first problem (`validate_alarms`), and
/// `load` drops the alarm that has it (`lenient_alarms`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmProblem {
    Hour,
    Minute,
    NoDays,
    Volume,
    DuplicateId,
    SleepMinutes,
    EmptySourceName,
    /// An element of the `alarms` array that does not read as an alarm at all
    /// (a number out of range for its type, a missing field, an unknown
    /// target kind), or an `alarms` that is not an array. Only the PUT
    /// refuses it; `load` drops it instead.
    Malformed,
}

impl Alarm {
    /// The rules one alarm obeys on its own — every rule but the uniqueness
    /// of its id, which only a list can judge (`alarm_list_problems`). Each
    /// refuses something that would make an alarm never ring, ring at a time
    /// that does not exist, or be ambiguous.
    pub fn problem(&self) -> Option<AlarmProblem> {
        if self.hour > 23 {
            return Some(AlarmProblem::Hour);
        }
        if self.minute > 59 {
            return Some(AlarmProblem::Minute);
        }
        if self.days.is_empty() {
            return Some(AlarmProblem::NoDays);
        }
        if self.volume > 100 {
            return Some(AlarmProblem::Volume);
        }
        if let Some(sleep) = &self.sleep_after
            && !ALARM_SLEEP_MINUTES.contains(&sleep.minutes)
        {
            return Some(AlarmProblem::SleepMinutes);
        }
        if let AlarmTarget::Source { name } = &self.target
            && name.trim().is_empty()
        {
            return Some(AlarmProblem::EmptySourceName);
        }
        None
    }
}

/// What is wrong with each alarm of `alarms`, in order: its own problem
/// (`Alarm::problem`), else `DuplicateId` when an earlier **valid** alarm
/// already holds its id — so dropping every problem keeps the first of two
/// duplicates, and a broken alarm never shadows a good one's id.
pub fn alarm_list_problems(alarms: &[Alarm]) -> Vec<Option<AlarmProblem>> {
    let mut seen = std::collections::HashSet::new();
    alarms
        .iter()
        .map(|a| match a.problem() {
            Some(p) => Some(p),
            None if !seen.insert(a.id) => Some(AlarmProblem::DuplicateId),
            None => None,
        })
        .collect()
}

/// Keeps every array element that reads as an `Alarm` and obeys the alarm
/// rules (`alarm_list_problems`), and drops the rest with a warning; anything
/// but an array reads as no alarm. One malformed alarm (hand-edited, or
/// written by a future version) must never take `load`'s all-or-nothing
/// path, which would reset every other setting — and one that parses but
/// breaks a rule must not be kept to ring at a time that does not exist.
///
/// `PUT /api/settings` reads through here too, which is why it checks the
/// raw array strictly first (`check_alarms_parse`): there a dropped alarm
/// would be silent data loss answered with a success.
fn lenient_alarms<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Alarm>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    let parsed: Vec<Alarm> = match v {
        serde_json::Value::Array(items) => items
            .into_iter()
            .filter_map(|i| match serde_json::from_value::<Alarm>(i.clone()) {
                Ok(a) => Some(a),
                Err(e) => {
                    tracing::warn!(error = %e, alarm = %i, "dropping an unreadable alarm from the settings");
                    None
                }
            })
            .collect(),
        _ => Vec::new(),
    };
    let problems = alarm_list_problems(&parsed);
    Ok(parsed
        .into_iter()
        .zip(problems)
        .filter_map(|(a, problem)| match problem {
            None => Some(a),
            Some(problem) => {
                tracing::warn!(?problem, alarm = ?a, "dropping an invalid alarm from the settings");
                None
            }
        })
        .collect())
}

/// A sleep-timer mode this core cannot read is `Fade`, the default: only the
/// menu's preselection is lost (`Settings::sleep_timer_mode`).
fn lenient_sleep_mode<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ritornello_proto::SleepMode, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or(ritornello_proto::SleepMode::Fade))
}

/// A lock sound this core cannot read is `A`, the default: only the chime is
/// lost (`Settings::lock_sound`).
fn lenient_lock_sound<'de, D: serde::Deserializer<'de>>(d: D) -> Result<crate::lock_sound::LockSound, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

/// A lock sound level this core cannot read is 2, the reference: only the
/// chime's loudness is lost (`Settings::lock_sound_volume`).
fn lenient_lock_sound_volume<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<crate::lock_sound::LockVolume, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume_repeat_initial_ms: 800,
            volume_repeat_interval_ms: 200,
            startup_power: StartupPower::On,
            overlay_ms: 5000,
            tens_window_ms: 5000,
            seek_step_s: 10,
            // The defaults of the device's country, not neutral defaults: there
            // is no "neutral" date shape, and this one is its owner's.
            date_format: DateFormat::DayMonthYear,
            clock_24h: true,
            // 50 MiB: a floor of about twenty covers even in the worst case
            // (each at the 2 MiB download cap below plus its thumbnail), and
            // closer to a hundred for a NAS library where every cover is
            // local and therefore free — a local cover only ever costs its
            // thumbnail, never the source bytes.
            cover_cache_budget_mio: 50,
            // Rules out the bare `front` of the Cover Art Archive (measured
            // at 2,670,705 bytes) while letting `front-500` (75,249 bytes)
            // through — see the field's doc for the full measurement.
            cover_download_max_mio: 2,
            // The protocol's own cap: by default the core adds no restriction
            // to what the plugins already know how to take.
            cover_source_max_mio: ritornello_proto::COVER_MAX_BYTES as u32 / (1024 * 1024),
            // Enabled by default: on a Pi 2 with 1 GiB shared between mpv, the
            // core, the UI and ten plugins, pushing 20 MiB of raw image is the
            // wrong default even if the device survives it.
            cover_rendition: true,
            // 640 px: beyond what the largest display in the fleet can show,
            // and the web UI only displays the cover at 224 px on its largest
            // breakpoint.
            cover_max_edge_px: 640,
            // 85: the threshold beyond which a JPEG grows without the eye
            // gaining anything, on an image of this size.
            cover_jpeg_quality: 85,
            // 150 KiB, twice a measured 72-73 KiB. Two figures that landed on
            // the same value: what our own encoder produces at 640 px q85
            // (p50 over 78 covers of a real library), and what Cover Art
            // Archive's `front-500` weighs. A supplied thumbnail therefore
            // passes untouched with a factor of two to spare, and the heavy
            // tail — p90 at 316 KiB, which re-encoding divides by 2.4 — is
            // still caught. See `cover.rs`'s measurement benches.
            cover_passthrough_max_ko: 150,
            // 16 Mpx = 64 MiB of decoded buffer. Covers a cover scanned at
            // 4000 × 4000 with margin, and refuses the bomb.
            cover_max_pixels_mpx: 16,
            // Off: a device that starts phoning home because it was updated
            // is not a behaviour to inherit silently.
            update_policy: crate::update::schedule::UpdatePolicy::Off,
            update_hour: 3,
            update_cadence: crate::update::schedule::UpdateCadence::Daily,
            // Finished releases only, for the same reason `update_policy` is
            // `Off`: this is an appetite an owner declares.
            update_prereleases: false,
            // A fade: the gentlest ending, and the proto's own default.
            sleep_timer_mode: ritornello_proto::SleepMode::Fade,
            lock_sound: crate::lock_sound::LockSound::A,
            lock_sound_volume: crate::lock_sound::LockVolume::Two,
            alarms: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedState {
    pub active_source: String,
    pub volume: u8,
    /// Whether the device was in standby when this state was last written.
    /// Only `StartupPower::Previous` reads it; every path that toggles
    /// standby writes it (see `Core::persist` callers), so it describes the
    /// last observed reality rather than an intention.
    #[serde(default)]
    pub standby: bool,
    #[serde(default)]
    pub audio_device: Option<String>,
    #[serde(default)]
    pub locale: Option<String>,
    /// The device's fallback language, chosen among the core's own installed
    /// languages (`Registry::core_languages`) — the second level of the
    /// chosen → fallback → English → key resolution order, offered by the
    /// settings page only while the chosen language is incomplete.
    ///
    /// **Permissive at load, deliberately**: this repo measured that a value
    /// `serde_json` cannot even parse into the field's own type resets
    /// *every* persisted setting to its default (`state::load`'s
    /// `.ok().unwrap_or_default()`), while a field merely absent is ignored.
    /// A plain `Option<String>` is what keeps a stray or hand-edited value —
    /// wrong shape, unknown language, even a path-traversal-looking string —
    /// from ever taking that path: it always parses, and is validated only
    /// where it is used, at the `PUT /api/locale` route (`valid_locale`) and
    /// nowhere in this module. `skip_serializing_if`, like
    /// `update_last_run_day`: an absent fallback should read back absent,
    /// not `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<String>,
    /// Chosen theme preset (opaque name for the core: the preset list lives in
    /// the SPA). Absent = `theme::DEFAULT_THEME`.
    #[serde(default)]
    pub theme: Option<String>,
    /// `"light"` or `"dark"`. Absent = `theme::DEFAULT_MODE`.
    #[serde(default)]
    pub mode: Option<String>,
    /// Behavior settings (hold-to-repeat timings, startup power state).
    #[serde(default)]
    pub settings: Settings,
    /// Random play: a setting, not a session state, exactly like the volume —
    /// it must read back the same after a restart, not fall back to "off".
    #[serde(default)]
    pub random: bool,
    /// The repeat setting, persisted like `random`. Replaces the former
    /// `repeat_all` boolean outright: no compatibility kept before the first
    /// final release, so a state file from before simply loses this one
    /// setting (an unknown field is ignored, and this one then defaults).
    #[serde(default)]
    pub repeat: ritornello_proto::Repeat,
    /// Identity of the last local day an automatic run happened on. See
    /// `schedule::day_key`: an identity, never compared for order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_last_run_day: Option<i64>,
    /// Repositories the operator added as extra places to look for plugins and
    /// language packs, lowercased `owner/repo`. Only the operator's own entries
    /// are stored; the union with what installed plugins announce is computed at
    /// read time (`update::sources`). Lenient at load: see `lenient_sources`.
    #[serde(default, deserialize_with = "lenient_sources", skip_serializing_if = "Vec::is_empty")]
    pub update_sources: Vec<String>,
    /// Which pack speaks for one module in one language when several installed
    /// packs carry it (`i18n::Registry::ordered_packs`). At most one entry per
    /// `(language, module)` (`with_pack_preference`). Lenient at load, element
    /// by element: see `lenient_preferences`.
    #[serde(default, deserialize_with = "lenient_preferences", skip_serializing_if = "Vec::is_empty")]
    pub pack_preferences: Vec<PackPreference>,
    /// The last minute an alarm fired in (`core::alarms::minute_index`): what
    /// keeps an alarm from ringing twice in one minute, across a restart too.
    /// Lenient at load: see `lenient_option`.
    #[serde(default, deserialize_with = "lenient_option", skip_serializing_if = "Option::is_none")]
    pub last_alarm_minute: Option<i64>,
    /// The same firing, as the local clock named it: what keeps an alarm in
    /// the hour repeated by the autumn change from ringing twice. Lenient at
    /// load: see `lenient_option`.
    #[serde(default, deserialize_with = "lenient_option", skip_serializing_if = "Option::is_none")]
    pub last_alarm_local: Option<LocalMinute>,
    /// The running sleep timer, written on every arm, extend, cancel and
    /// expiry. Read back only by the restart an update provokes
    /// (`Core::startup` with `StartupOverride::Previous`); every other start
    /// drops it. Lenient at load: see `lenient_option`.
    #[serde(default, deserialize_with = "lenient_option", skip_serializing_if = "Option::is_none")]
    pub sleep_timer: Option<PersistedSleep>,
    /// The remote lock, written on every change and only while on. Read back
    /// only by the restart an update provokes (`Core::startup` with
    /// `StartupOverride::Previous`), like the sleep timer; every other start
    /// drops it. Lenient at load: anything but `true` reads as unlocked. An
    /// older core, which does not know the field, ignores it (no
    /// `deny_unknown_fields` here).
    #[serde(default, deserialize_with = "lenient_bool", skip_serializing_if = "std::ops::Not::not")]
    pub input_locked: bool,
    /// The equalizer. Always written, so the file shows the setting. Lenient
    /// at load, as a whole: see `lenient_equalizer`.
    #[serde(default, deserialize_with = "lenient_equalizer")]
    pub equalizer: EqualizerSettings,
}

/// A value that is not a boolean reads as `false`, never as a reason to take
/// `load`'s all-or-nothing path (`PersistedState.fallback`'s doc measured why).
fn lenient_bool<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(false))
}

/// A block that does not read as `EqualizerSettings`, or reads but does not
/// pass `validate`, is the default equalizer and nothing else: it must never
/// take `load`'s all-or-nothing path, which would reset every other setting
/// (`PersistedState.fallback`'s doc measured why).
fn lenient_equalizer<'de, D: serde::Deserializer<'de>>(d: D) -> Result<EqualizerSettings, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    let parsed = serde_json::from_value::<EqualizerSettings>(v).map_err(|e| e.to_string()).and_then(|s| {
        crate::equalizer::validate(&s).map_err(|e| e.to_string())?;
        Ok(s)
    });
    Ok(parsed.unwrap_or_else(|reason| {
        tracing::warn!(%reason, "unreadable equalizer settings in state.json, using the defaults");
        EqualizerSettings::default()
    }))
}

/// A sleep timer as `state.json` keeps it: its deadline on the wall clock and
/// how it ends. A timer already past its deadline -- waiting for the end of
/// the track, or fading -- is written with a deadline no later than the
/// moment it was written (`Core::persisted_sleep`), so the restore reads it
/// as expired: the spec treats both phases as a deadline already passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedSleep {
    pub ends_at_unix_s: u64,
    pub mode: ritornello_proto::SleepMode,
}

/// A value that does not read as its type is no value at all, never a reason
/// to take `load`'s all-or-nothing path (`PersistedState.fallback`'s doc
/// measured why): a timer that does not read as one is no timer, and an
/// alarm memory that does not is no memory (at worst one more ring).
fn lenient_option<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}

/// The operator's choice of `pack` (a pack id) for `module` in `language`.
///
/// Only a wish: it is honoured while it names an installed pack that carries
/// that module in that language, and otherwise ignored — never an error, and
/// never deleted on that account, so a pack removed and put back finds its
/// preference again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackPreference {
    pub language: String,
    pub module: String,
    pub pack: String,
}

/// How many pack preferences may be stored. Far above any real device (a
/// handful of modules times the languages with two packs); it exists so an
/// unauthenticated client cannot grow `state.json` without bound through
/// `PUT /api/languages/{language}/preference`, which refuses a list that
/// would grow past it.
pub const PACK_PREFERENCES_MAX: usize = 256;

/// `prefs` with the entry for `(language, module)` replaced by `pack`, or
/// removed when `pack` is `None`. The language is compared without case, as
/// everywhere a language is one language whatever a source spells it in.
pub fn with_pack_preference(
    prefs: &[PackPreference],
    language: &str,
    module: &str,
    pack: Option<&str>,
) -> Vec<PackPreference> {
    let mut out: Vec<PackPreference> = prefs
        .iter()
        .filter(|p| !(p.language.eq_ignore_ascii_case(language) && p.module == module))
        .cloned()
        .collect();
    if let Some(pack) = pack {
        out.push(PackPreference { language: language.to_string(), module: module.to_string(), pack: pack.to_string() });
    }
    out
}

/// Keeps every array element that reads as a `PackPreference` and drops the
/// rest; anything but an array reads as no preference at all. A hand-edited
/// or future value must never take `load`'s all-or-nothing path, which would
/// reset every other setting (`PersistedState.fallback`'s doc measured why).
fn lenient_preferences<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<PackPreference>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::Array(items) => items.into_iter().filter_map(|i| serde_json::from_value(i).ok()).collect(),
        _ => Vec::new(),
    })
}

/// Anything at all, keeping only the strings: a hand-edited or future value
/// must never take `load`'s all-or-nothing path (`PersistedState.fallback`'s
/// doc measured why). Validated where it is used, at the route.
fn lenient_sources<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::Array(items) => items.into_iter().filter_map(|i| i.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    })
}

impl Default for PersistedState {
    fn default() -> Self {
        Self {
            active_source: "radio".into(),
            volume: 60,
            standby: false,
            audio_device: None,
            locale: None,
            fallback: None,
            theme: None,
            mode: None,
            settings: Settings::default(),
            random: false,
            repeat: Default::default(),
            update_last_run_day: None,
            update_sources: Vec::new(),
            pack_preferences: Vec::new(),
            last_alarm_minute: None,
            last_alarm_local: None,
            sleep_timer: None,
            input_locked: false,
            equalizer: EqualizerSettings::default(),
        }
    }
}

pub fn load(path: &Path) -> PersistedState {
    let Ok(text) = std::fs::read_to_string(path) else { return PersistedState::default() };
    if let Ok(state) = serde_json::from_str(&text) {
        return state;
    }
    // One known shape of "a newer core wrote this": an `update_policy` this
    // core does not know. Rewritten to `off` and parsed again; anything else
    // still takes the all-or-nothing path, deliberately (see the test
    // `a_file_broken_elsewhere_still_resets_to_defaults`).
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return PersistedState::default();
    };
    replace_unknown_update_policy(&mut value);
    serde_json::from_value(value).unwrap_or_default()
}

/// Rewrites a `settings.update_policy` that is a string this core cannot read
/// to `off`. A value that is not a string is damage, not a newer core's name,
/// and a known name is left exactly as it is.
fn replace_unknown_update_policy(value: &mut serde_json::Value) {
    if let Some(policy) = value.pointer_mut("/settings/update_policy")
        && policy.is_string()
        && serde_json::from_value::<crate::update::schedule::UpdatePolicy>(policy.clone()).is_err()
    {
        *policy = serde_json::Value::String("off".into());
    }
}

pub fn save(path: &Path, state: &PersistedState) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(state)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes `st`, swaps the serialized `update_policy` for `wire` (a JSON
    /// value as text) and reads the file back through `load`.
    fn load_with_policy_on_disk(st: &PersistedState, wire: &str) -> PersistedState {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        save(&path, st).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let marker = "\"update_policy\": \"off\"";
        assert!(text.contains(marker), "the fixture must serialize the policy as expected");
        let text = text.replace(marker, &format!("\"update_policy\": {wire}"));
        assert!(text.contains(wire), "the fixture must actually carry the replaced value");
        std::fs::write(&path, text).unwrap();
        load(&path)
    }

    #[test]
    fn one_bad_alarm_is_dropped_and_other_settings_survive() {
        let text = r#"{
            "active_source": "radio",
            "volume": 20,
            "settings": {
                "overlay_ms": 3000,
                "alarms": [
                    {"id": 1, "enabled": true, "hour": "seven", "minute": 0, "days": ["monday"],
                     "target": {"kind": "resume"}, "volume": 30},
                    {"id": 2, "enabled": true, "hour": 6, "minute": 45, "days": ["tuesday"],
                     "target": {"kind": "resume"}, "volume": 30},
                    {"id": 3, "enabled": true, "hour": 6, "minute": 45, "days": ["tuesday"],
                     "target": {"kind": "teleport"}, "volume": 30}
                ]
            }
        }"#;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(&path, text).unwrap();
        let st = load(&path);
        assert_eq!(st.settings.overlay_ms, 3000, "another setting must survive the bad alarm");
        assert_eq!(st.settings.alarms.len(), 1);
        assert_eq!(st.settings.alarms[0].id, 2);
    }

    #[test]
    fn lock_sound_defaults_to_a() {
        assert_eq!(Settings::default().lock_sound, crate::lock_sound::LockSound::A);
        let st = load_text(r#"{"active_source":"cd","volume":33,"settings":{"overlay_ms":3000}}"#);
        assert_eq!(st.settings.lock_sound, crate::lock_sound::LockSound::A);
    }

    #[test]
    fn an_unknown_lock_sound_falls_back_to_a_and_keeps_every_other_setting() {
        let st = load_text(r#"{"active_source":"cd","volume":33,"settings":{"lock_sound":"z","seek_step_s":30}}"#);
        assert_eq!(st.settings.lock_sound, crate::lock_sound::LockSound::A);
        assert_eq!(st.settings.seek_step_s, 30);
    }

    #[test]
    fn lock_sound_volume_defaults_to_two_and_round_trips_as_its_number() {
        use crate::lock_sound::LockVolume;
        assert_eq!(Settings::default().lock_sound_volume, LockVolume::Two);
        for level in 1u8..=4 {
            let st = load_text(&format!(r#"{{"active_source":"cd","volume":33,"settings":{{"lock_sound_volume":{level}}}}}"#));
            assert_eq!(u8::from(st.settings.lock_sound_volume), level);
            assert_eq!(serde_json::to_string(&st.settings.lock_sound_volume).unwrap(), level.to_string());
        }
    }

    #[test]
    fn an_unknown_lock_sound_volume_falls_back_to_two_and_keeps_every_other_setting() {
        use crate::lock_sound::LockVolume;
        for wire in ["0", "5", "\"x\""] {
            let st = load_text(&format!(r#"{{"active_source":"cd","volume":33,"settings":{{"lock_sound_volume":{wire},"seek_step_s":30}}}}"#));
            assert_eq!(st.settings.lock_sound_volume, LockVolume::Two, "{wire}");
            assert_eq!(st.settings.seek_step_s, 30, "{wire}");
        }
    }

    #[test]
    fn lock_sound_round_trips_as_snake_case() {
        use crate::lock_sound::LockSound;
        for (wire, sound) in [
            ("none", LockSound::None),
            ("a", LockSound::A),
            ("b", LockSound::B),
            ("c", LockSound::C),
            ("d", LockSound::D),
            ("e", LockSound::E),
        ] {
            let st = load_text(&format!(r#"{{"active_source":"cd","volume":33,"settings":{{"lock_sound":"{wire}"}}}}"#));
            assert_eq!(st.settings.lock_sound, sound, "{wire}");
            assert_eq!(serde_json::to_string(&sound).unwrap(), format!("\"{wire}\""));
        }
    }

    fn load_text(text: &str) -> PersistedState {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(&path, text).unwrap();
        load(&path)
    }

    #[test]
    fn equalizer_round_trips() {
        use crate::equalizer::{EqualizerSettings, UserPreset};
        let st = PersistedState {
            equalizer: EqualizerSettings {
                enabled: true,
                auto_preamp: false,
                gains: [3, -2, 0, 5, -12, 12, 1, 0, -1, 2],
                preset: Some("user:Night".into()),
                user_presets: vec![
                    UserPreset { name: "Night".into(), gains: [1; 10] },
                    UserPreset { name: "Day".into(), gains: [-1; 10] },
                ],
            },
            ..PersistedState::default()
        };
        let text = serde_json::to_string(&st).unwrap();
        assert_eq!(load_text(&text).equalizer, st.equalizer);
    }

    /// A malformed equalizer block resets the equalizer alone: `load` is
    /// all-or-nothing on the outer parse, so a block that failed it would take
    /// the volume and every other setting with it.
    #[test]
    fn malformed_equalizer_resets_only_itself() {
        use crate::equalizer::EqualizerSettings;
        let ok = r#""enabled":true,"auto_preamp":true,"preset":null,"user_presets":[]"#;
        let blocks = [
            format!(r#"{{{ok},"gains":[1,1,1,1,1,1,1,1,1,1,1]}}"#),
            format!(r#"{{{ok},"gains":[0,0,0,0,0,0,0,0,0,99]}}"#),
            r#"{"enabled":true,"auto_preamp":true,"gains":[0,0,0,0,0,0,0,0,0,0],"preset":null,"user_presets":[{"name":"","gains":[0,0,0,0,0,0,0,0,0,0]}]}"#
                .to_string(),
            format!(r#"{{{ok},"gains":"loud"}}"#),
            "null".to_string(),
            r#""loud""#.to_string(),
            "[1,2,3]".to_string(),
            format!(r#"{{{ok},"gains":[0,0,0,0,0,0,0,0,0]}}"#),
            format!(r#"{{{ok},"gains":[0,0,0,0,0,0,0,0,0,1.5]}}"#),
            format!(r#"{{{ok},"gains":[0,0,0,0,0,0,0,0,0,300]}}"#),
            format!(r#"{{{ok},"gains":[0,0,0,0,0,0,0,0,0,-128]}}"#),
            r#"{"enabled":true,"auto_preamp":true,"gains":[0,0,0,0,0,0,0,0,0,0],"preset":null,"user_presets":{}}"#
                .to_string(),
        ];
        for block in blocks {
            let text = format!(r#"{{"active_source":"cd","volume":37,"random":true,"equalizer":{block}}}"#);
            let st = load_text(&text);
            assert_eq!(st.equalizer, EqualizerSettings::default(), "{block}");
            assert_eq!(st.volume, 37, "{block}");
            assert!(st.random, "{block}");
            assert_eq!(st.active_source, "cd", "{block}");
        }
    }

    #[test]
    fn absent_equalizer_is_default() {
        use crate::equalizer::EqualizerSettings;
        let st = load_text(r#"{"active_source":"cd","volume":37}"#);
        assert_eq!(st.equalizer, EqualizerSettings::default());
        assert_eq!(st.volume, 37);
    }

    /// A block written without `user_presets` (hand-edited, or by a core that
    /// had not got them yet) keeps what it did say.
    #[test]
    fn a_partial_equalizer_block_keeps_what_it_says() {
        let st = load_text(r#"{"active_source":"cd","volume":37,"equalizer":{"enabled":true,"gains":[1,0,0,0,0,0,0,0,0,0]}}"#);
        assert!(st.equalizer.enabled);
        assert_eq!(st.equalizer.gains[0], 1);
        assert!(st.equalizer.user_presets.is_empty());
        assert_eq!(st.volume, 37);
    }

    #[test]
    fn the_equalizer_block_is_always_written() {
        let v: serde_json::Value = serde_json::to_value(PersistedState::default()).unwrap();
        assert!(v.get("equalizer").is_some());
    }

    /// A rollback under a core that knew one more way to end a timer: only
    /// the menu's preselection goes back to `Fade`, never every setting.
    #[test]
    fn a_sleep_timer_mode_this_core_does_not_know_reads_as_fade_and_keeps_every_other_setting() {
        for wire in [r#""lullaby""#, "7", "null", r#"{"kind":"fade"}"#] {
            let text = format!(
                r#"{{"active_source":"cd","volume":33,"settings":{{"overlay_ms":3000,"sleep_timer_mode":{wire}}}}}"#
            );
            let st = load_text(&text);
            assert_eq!((st.volume, st.active_source.as_str()), (33, "cd"), "{wire}");
            assert_eq!(st.settings.overlay_ms, 3000, "{wire}");
            assert_eq!(st.settings.sleep_timer_mode, ritornello_proto::SleepMode::Fade, "{wire}");
        }
        // A known mode still reads as itself.
        let st = load_text(r#"{"active_source":"cd","volume":33,"settings":{"sleep_timer_mode":"end_of_track"}}"#);
        assert_eq!(st.settings.sleep_timer_mode, ritornello_proto::SleepMode::EndOfTrack);
    }

    /// The alarms' memory of their last firing is no reason to reset the
    /// state: a value of the wrong shape is no memory at all.
    #[test]
    fn a_malformed_alarm_memory_is_dropped_alone() {
        let base = r#""active_source":"cd","volume":33,"settings":{"overlay_ms":3000}"#;
        for field in [
            r#""last_alarm_minute":"yesterday""#,
            r#""last_alarm_minute":1.5"#,
            r#""last_alarm_local":"07:30""#,
            r#""last_alarm_local":{"day_key":1,"hour":300,"minute":0}"#,
        ] {
            let st = load_text(&format!("{{{base},{field}}}"));
            assert_eq!((st.volume, st.active_source.as_str()), (33, "cd"), "{field}");
            assert_eq!(st.settings.overlay_ms, 3000, "{field}");
            assert_eq!((st.last_alarm_minute, st.last_alarm_local), (None, None), "{field}");
        }
        // Well-formed values still read back.
        let st = load_text(&format!(
            r#"{{{base},"last_alarm_minute":42,"last_alarm_local":{{"day_key":1,"hour":7,"minute":30}}}}"#
        ));
        assert_eq!(st.last_alarm_minute, Some(42));
        assert_eq!(st.last_alarm_local, Some(LocalMinute { day_key: 1, hour: 7, minute: 30 }));
    }

    /// An alarm that parses but breaks one of the PUT's rules is dropped at
    /// load, alone: the same rules (`Alarm::problem`), one case per rule.
    #[test]
    fn an_alarm_that_breaks_a_rule_is_dropped_at_load() {
        let alarm = |id: u32, extra: &str| {
            let mut v = serde_json::json!({
                "id": id, "enabled": true, "hour": 7, "minute": 0, "days": ["monday"],
                "target": {"kind": "resume"}, "volume": 30
            });
            let extra: serde_json::Value = serde_json::from_str(extra).unwrap();
            for (k, x) in extra.as_object().unwrap() {
                v[k] = x.clone();
            }
            v
        };
        let alarms = serde_json::json!([
            alarm(1, "{}"),
            alarm(2, r#"{"hour": 24}"#),
            alarm(3, r#"{"minute": 60}"#),
            alarm(4, r#"{"days": []}"#),
            alarm(5, r#"{"volume": 101}"#),
            alarm(6, r#"{"sleep_after": {"minutes": 0, "mode": "fade"}}"#),
            alarm(7, r#"{"sleep_after": {"minutes": 601, "mode": "fade"}}"#),
            alarm(8, r#"{"target": {"kind": "source", "name": " "}}"#),
            // A duplicate: the later one goes.
            alarm(1, r#"{"hour": 9}"#),
            // A broken alarm does not shadow a good one's id.
            alarm(10, r#"{"hour": 99}"#),
            alarm(10, r#"{"hour": 8, "sleep_after": {"minutes": 600, "mode": "fade"}}"#),
        ]);
        let st = load_text(&format!(r#"{{"active_source":"cd","volume":33,"settings":{{"overlay_ms":3000,"alarms":{alarms}}}}}"#));
        assert_eq!(st.volume, 33);
        assert_eq!(st.settings.overlay_ms, 3000);
        let kept: Vec<(u32, u8)> = st.settings.alarms.iter().map(|a| (a.id, a.hour)).collect();
        assert_eq!(kept, vec![(1, 7), (10, 8)]);
    }

    /// The menu's timer may be zero minutes; an alarm's "turn off after" may
    /// not (an alarm that stops the instant it starts is a mistake).
    #[test]
    fn an_alarm_turns_off_after_at_least_one_minute() {
        let alarm = |minutes| Alarm {
            id: 1,
            enabled: true,
            hour: 7,
            minute: 0,
            days: vec![ritornello_proto::Weekday::Monday],
            target: AlarmTarget::Resume,
            volume: 30,
            sleep_after: Some(AlarmSleep { minutes, mode: ritornello_proto::SleepMode::Fade }),
        };
        assert_eq!(alarm(0).problem(), Some(AlarmProblem::SleepMinutes));
        assert_eq!(alarm(1).problem(), None);
        assert_eq!(alarm(600).problem(), None);
        assert_eq!(alarm(601).problem(), Some(AlarmProblem::SleepMinutes));
        assert!(SLEEP_TIMER_MINUTES.contains(&0), "the menu's timer may be zero");
    }

    fn customised() -> PersistedState {
        let mut st = PersistedState { volume: 37, locale: Some("fr".into()), ..PersistedState::default() };
        st.settings.update_hour = 5;
        st
    }

    #[test]
    fn a_policy_this_core_does_not_know_falls_back_to_off_and_keeps_every_other_setting() {
        // What a core rolled back under a newer one reads: the newer core wrote
        // a value this one has never heard of.
        let back = load_with_policy_on_disk(&customised(), "\"check_and_install_everything\"");
        assert_eq!(back.volume, 37);
        assert_eq!(back.locale.as_deref(), Some("fr"));
        assert_eq!(back.settings.update_hour, 5);
        assert_eq!(back.settings.update_policy, crate::update::schedule::UpdatePolicy::Off);
    }

    #[test]
    fn the_repair_rewrites_an_unknown_policy_name_and_nothing_else() {
        // Called directly: through `load` a known policy never reaches the
        // repair (the first parse succeeds), so the "is it really unknown"
        // operand can only be seen here.
        let repaired = |wire: serde_json::Value| {
            let mut v = serde_json::json!({ "settings": { "update_policy": wire } });
            replace_unknown_update_policy(&mut v);
            v["settings"]["update_policy"].clone()
        };
        assert_eq!(repaired(serde_json::json!("check")), serde_json::json!("check"));
        assert_eq!(
            repaired(serde_json::json!("check_and_install_all")),
            serde_json::json!("check_and_install_all")
        );
        assert_eq!(repaired(serde_json::json!("whatever_comes_next")), serde_json::json!("off"));
        assert_eq!(repaired(serde_json::json!(3)), serde_json::json!(3));
    }

    #[test]
    fn a_known_policy_beside_damage_elsewhere_is_not_repaired_into_amnesty() {
        // Damage elsewhere takes the all-or-nothing path even when the policy
        // is known; the repair rewrites nothing in that case.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(&path, r#"{"volume":"loud","settings":{"update_policy":"check"}}"#).unwrap();
        assert_eq!(load(&path), PersistedState::default());
    }

    #[test]
    fn a_policy_that_is_not_even_a_string_is_not_a_newer_cores_value() {
        // The repair is for an unknown *name*. A number is damage, and damage
        // takes the all-or-nothing path.
        let back = load_with_policy_on_disk(&customised(), "3");
        assert_eq!(back, PersistedState::default());
    }

    #[test]
    fn a_file_broken_elsewhere_still_resets_to_defaults() {
        // The repair is for one field's value, not a general amnesty.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(&path, r#"{"active_source":"cd","volume":"loud"}"#).unwrap();
        assert_eq!(load(&path), PersistedState::default());
    }

    #[test]
    fn an_unknown_policy_and_damage_elsewhere_together_still_reset_to_defaults() {
        // The repair rewrites one field; it must not make the rest lenient.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(
            &path,
            r#"{"volume":"loud","settings":{"update_policy":"check_and_install_everything"}}"#,
        )
        .unwrap();
        assert_eq!(load(&path), PersistedState::default());
    }

    #[test]
    fn default_if_file_missing_or_corrupted() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("absent.json");
        assert_eq!(load(&missing), PersistedState::default());
        let bad = dir.path().join("bad.json");
        std::fs::write(&bad, "{not json").unwrap();
        assert_eq!(load(&bad), PersistedState::default());
    }

    #[test]
    fn roundtrip_save_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let st = PersistedState {
            active_source: "cd".into(),
            volume: 35,
            standby: false,
            audio_device: Some("bluealsa:DEV=XX".into()),
            locale: None,
            fallback: None,
            theme: None,
            mode: None,
            settings: Settings::default(),
            random: false,
            repeat: Default::default(),
            update_last_run_day: None,
            update_sources: Vec::new(),
            pack_preferences: Vec::new(),
            last_alarm_minute: Some(28_333_333),
            last_alarm_local: Some(LocalMinute { day_key: 123_317, hour: 7, minute: 30 }),
            sleep_timer: Some(PersistedSleep { ends_at_unix_s: 1_700_000_000, mode: ritornello_proto::SleepMode::EndOfTrack }),
            input_locked: false,
            equalizer: Default::default(),
        };
        save(&path, &st).unwrap();
        assert_eq!(load(&path), st);
    }

    #[test]
    fn default_is_radio_vol60_without_chosen_output() {
        let d = PersistedState::default();
        assert_eq!(d.active_source, "radio");
        assert_eq!(d.volume, 60);
        assert_eq!(d.audio_device, None);
    }

    #[test]
    fn locale_absent_by_default_and_roundtrip() {
        assert_eq!(PersistedState::default().locale, None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let st = PersistedState {
            active_source: "radio".into(),
            volume: 50,
            standby: false,
            audio_device: None,
            locale: Some("fr".into()),
            fallback: None,
            theme: None,
            mode: None,
            settings: Settings::default(),
            random: false,
            repeat: Default::default(),
            update_last_run_day: None,
            update_sources: Vec::new(),
            pack_preferences: Vec::new(),
            last_alarm_minute: None,
            last_alarm_local: None,
            sleep_timer: None,
            input_locked: false,
            equalizer: Default::default(),
        };
        save(&path, &st).unwrap();
        assert_eq!(load(&path), st);
    }

    #[test]
    fn theme_and_mode_absent_by_default_and_roundtrip() {
        assert_eq!(PersistedState::default().theme, None);
        assert_eq!(PersistedState::default().mode, None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let st = PersistedState {
            active_source: "radio".into(),
            volume: 50,
            standby: false,
            audio_device: None,
            locale: None,
            fallback: None,
            theme: Some("cyberpunk".into()),
            mode: Some("dark".into()),
            settings: Settings::default(),
            random: false,
            repeat: Default::default(),
            update_last_run_day: None,
            update_sources: Vec::new(),
            pack_preferences: Vec::new(),
            last_alarm_minute: None,
            last_alarm_local: None,
            sleep_timer: None,
            input_locked: false,
            equalizer: Default::default(),
        };
        save(&path, &st).unwrap();
        assert_eq!(load(&path), st);
    }

    #[test]
    fn fallback_absent_by_default_and_roundtrip() {
        assert_eq!(PersistedState::default().fallback, None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let st = PersistedState { fallback: Some("nl".into()), ..PersistedState::default() };
        save(&path, &st).unwrap();
        assert_eq!(load(&path), st);
    }

    #[test]
    fn an_unparseable_fallback_in_state_json_does_not_reset_the_other_settings() {
        // The tall-or-nothing failure this repo measured (`state::load`'s
        // `.ok().unwrap_or_default()`): a value `serde_json` cannot parse
        // into the field's own type fails the *whole* struct, resetting
        // every setting to its default. `fallback` stays a plain
        // `Option<String>`, never a stricter type, precisely so that any
        // string — including one `valid_locale` would refuse — still
        // parses and leaves every other field alone. Validation happens
        // only where the value is used (`locales.rs`'s `locale_put`), never
        // here.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(
            &path,
            r#"{"active_source":"radio","volume":42,"audio_device":null,"locale":"fr","fallback":"../../not a language code!!"}"#,
        )
        .unwrap();
        let st = load(&path);
        assert_eq!(st.volume, 42, "a doubtful fallback string must not reset the other settings");
        assert_eq!(st.active_source, "radio");
        assert_eq!(st.locale.as_deref(), Some("fr"));
        assert_eq!(
            st.fallback.as_deref(),
            Some("../../not a language code!!"),
            "loaded verbatim: only its *use* validates it, never the load"
        );
    }

    #[test]
    fn a_fallback_of_the_wrong_json_type_does_reset_every_setting() {
        // The mirror case, proving the two failure modes really are
        // different: a value `serde_json` cannot even coerce into
        // `Option<String>` (a number, here) fails to deserialize the whole
        // struct, and `load` falls back to `PersistedState::default()` —
        // exactly the tall-or-nothing behavior `fallback`'s permissive
        // `Option<String>` shape is chosen to avoid for any ordinary
        // string, however invalid its content.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(&path, r#"{"active_source":"cd","volume":7,"fallback":42}"#).unwrap();
        let st = load(&path);
        assert_eq!(st, PersistedState::default(), "an unparseable field resets everything, not just itself");
    }

    #[test]
    fn an_earlier_state_json_remains_readable() {
        // Backward compatibility: a file written before this version has
        // neither `theme` nor `mode`; it must load without error.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(
            &path,
            r#"{"active_source":"radio","volume":42,"audio_device":null,"locale":"fr"}"#,
        )
        .unwrap();
        let st = load(&path);
        assert_eq!(st.volume, 42);
        assert_eq!(st.locale.as_deref(), Some("fr"));
        assert_eq!(st.theme, None);
        assert_eq!(st.mode, None);
    }

    #[test]
    fn default_settings() {
        let s = Settings::default();
        assert_eq!(s.volume_repeat_initial_ms, 800);
        assert_eq!(s.volume_repeat_interval_ms, 200);
        assert_eq!(s.startup_power, StartupPower::On);
        assert_eq!(s.overlay_ms, 5000);
        assert_eq!(s.tens_window_ms, 5000);
        assert_eq!(s.seek_step_s, 10);
        assert_eq!(PersistedState::default().settings, Settings::default());
    }

    #[test]
    fn a_state_json_without_settings_remains_readable() {
        // Backward compatibility: a state.json written before this version has
        // no `settings` block; it must load with the defaults.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(
            &path,
            r#"{"active_source":"radio","volume":42,"audio_device":null,"locale":"fr"}"#,
        )
        .unwrap();
        let st = load(&path);
        assert_eq!(st.settings, Settings::default());
        assert_eq!(st.volume, 42);
    }

    #[test]
    fn settings_roundtrip_and_partial_block() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        // Non-default values throughout, overlay_ms/tens_window_ms included:
        // a fixture carrying 5000 would no longer distinguish "the default
        // applied" from "the written value survived" — exactly the defect a
        // review flagged on the volume fixture above.
        let st = PersistedState {
            settings: Settings {
                volume_repeat_initial_ms: 900,
                volume_repeat_interval_ms: 250,
                startup_power: StartupPower::Previous,
                overlay_ms: 6000,
                tens_window_ms: 7000,
                seek_step_s: 45,
                cover_cache_budget_mio: 64,
                cover_download_max_mio: 5,
                // Both non-default, same reason: the default is
                // `DayMonthYear` and `true`.
                date_format: DateFormat::YearMonthDay,
                clock_24h: false,
                // Six more non-default values, for the reason written above: a
                // fixture that reused the defaults would not distinguish "the
                // written value survived" from "the default applied".
                // `cover_rendition` at `false` is the case that matters most
                // here — it is the only boolean of the lot, and its default is
                // `true`.
                cover_source_max_mio: 12,
                cover_rendition: false,
                cover_max_edge_px: 800,
                cover_jpeg_quality: 70,
                cover_passthrough_max_ko: 256,
                cover_max_pixels_mpx: 24,
                // Same reason as every field above: the defaults are `Off`,
                // `3` and `Daily`.
                update_policy: crate::update::schedule::UpdatePolicy::CheckAndInstall,
                update_hour: 4,
                update_cadence: crate::update::schedule::UpdateCadence::Weekly(
                    crate::update::schedule::Weekday::Monday,
                ),
                // `true`, because the default is `false`: a fixture carrying
                // the default would not tell a stored `false` from a field
                // that was never written at all — and this one governs
                // whether a device is offered unfinished software, so
                // "survived the round trip" is exactly what must be proven.
                update_prereleases: true,
                // Not the default (`Fade`), for the same reason.
                sleep_timer_mode: ritornello_proto::SleepMode::Immediate,
                // Not the default (`A`), for the same reason.
                lock_sound: crate::lock_sound::LockSound::B,
                // Not the default (`Two`), for the same reason.
                lock_sound_volume: crate::lock_sound::LockVolume::Four,
                alarms: vec![Alarm {
                    id: 3,
                    enabled: true,
                    hour: 7,
                    minute: 30,
                    days: vec![ritornello_proto::Weekday::Monday, ritornello_proto::Weekday::Friday],
                    target: AlarmTarget::Source { name: "radio".into() },
                    volume: 40,
                    sleep_after: Some(AlarmSleep { minutes: 45, mode: ritornello_proto::SleepMode::Fade }),
                }],
            },
            ..Default::default()
        };
        save(&path, &st).unwrap();
        assert_eq!(load(&path), st);
        // A hand-edited partial block falls back to defaults for what's missing.
        std::fs::write(&path, r#"{"active_source":"radio","volume":42,"settings":{"startup_power":"standby"}}"#).unwrap();
        let st = load(&path);
        assert_eq!(st.settings.startup_power, StartupPower::Standby);
        assert_eq!(st.settings.volume_repeat_initial_ms, 800);
        assert_eq!(st.settings.overlay_ms, 5000);
        assert_eq!(st.settings.tens_window_ms, 5000);
        assert_eq!(st.settings.seek_step_s, 10);
    }

    #[test]
    fn persisted_standby_is_false_without_the_key_and_survives_the_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(&path, r#"{"active_source":"radio","volume":42}"#).unwrap();
        assert!(!load(&path).standby, "without the key, we start awake");

        let st = PersistedState { standby: true, ..Default::default() };
        save(&path, &st).unwrap();
        assert!(load(&path).standby);
    }

    #[test]
    fn a_malformed_source_list_never_resets_the_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        for bad in ["42", "\"z/zed\"", "[1, \"a/b\", null, \"c/d\"]", "{\"x\":1}"] {
            std::fs::write(&path, format!(r#"{{"active_source":"cd","volume":41,"update_sources":{bad}}}"#)).unwrap();
            let st = load(&path);
            assert_eq!((st.active_source.as_str(), st.volume), ("cd", 41), "{bad}");
        }
        std::fs::write(&path, r#"{"active_source":"cd","volume":41,"update_sources":[1,"a/b",null,"c/d"]}"#).unwrap();
        assert_eq!(load(&path).update_sources, vec!["a/b".to_string(), "c/d".to_string()]);
    }

    /// A remote lock that does not read as a boolean is unlocked, never a
    /// reset of the other settings. **[MUTATION]** drop the `deserialize_with`:
    /// every shape below resets the volume, red.
    #[test]
    fn a_malformed_input_lock_reads_as_unlocked_and_never_resets_the_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        for bad in ["\"yes\"", "1", "null", "{}", "[true]"] {
            std::fs::write(&path, format!(r#"{{"active_source":"cd","volume":41,"input_locked":{bad}}}"#)).unwrap();
            let st = load(&path);
            assert_eq!((st.active_source.as_str(), st.volume, st.input_locked), ("cd", 41, false), "{bad}");
        }
        std::fs::write(&path, r#"{"active_source":"cd","volume":41,"input_locked":true}"#).unwrap();
        assert!(load(&path).input_locked);
    }

    /// A sleep timer that does not read as one is no timer, never a reset of
    /// the other settings. **[MUTATION]** drop the `deserialize_with`: every
    /// shape below resets the volume, red.
    #[test]
    fn a_malformed_sleep_timer_never_resets_the_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        for bad in ["42", "\"x\"", "{\"ends_at_unix_s\":-1,\"mode\":\"fade\"}", "{\"ends_at_unix_s\":5,\"mode\":\"never\"}"] {
            std::fs::write(&path, format!(r#"{{"active_source":"cd","volume":41,"sleep_timer":{bad}}}"#)).unwrap();
            let st = load(&path);
            assert_eq!((st.active_source.as_str(), st.volume, st.sleep_timer), ("cd", 41, None), "{bad}");
        }
    }

    /// A malformed preference list must cost the preferences only, never the
    /// other settings, and a malformed element only itself.
    /// **[MUTATION]** read the field as a plain `Vec<PackPreference>` (no
    /// `deserialize_with`): every shape below resets the volume, red.
    #[test]
    fn a_malformed_preference_list_never_resets_the_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let good = r#"{"language":"fr","module":"radio","pack":"p"}"#;
        let mixed = format!(r#"[{{"language":"fr"}}, {good}, 3, null]"#);
        for bad in ["\"x\"", "42", "{\"language\":\"fr\"}", mixed.as_str()] {
            std::fs::write(&path, format!(r#"{{"active_source":"cd","volume":41,"pack_preferences":{bad}}}"#)).unwrap();
            let st = load(&path);
            assert_eq!((st.active_source.as_str(), st.volume), ("cd", 41), "{bad}");
        }
        std::fs::write(&path, format!(r#"{{"active_source":"cd","volume":41,"pack_preferences":{mixed}}}"#)).unwrap();
        assert_eq!(
            load(&path).pack_preferences,
            vec![PackPreference { language: "fr".into(), module: "radio".into(), pack: "p".into() }],
            "only the well-formed element is kept"
        );
    }

    #[test]
    fn the_preference_list_survives_a_round_trip_and_is_absent_when_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let prefs = vec![PackPreference { language: "fr".into(), module: "radio".into(), pack: "p".into() }];
        save(&path, &PersistedState { pack_preferences: prefs.clone(), ..Default::default() }).unwrap();
        assert_eq!(load(&path).pack_preferences, prefs);
        save(&path, &PersistedState::default()).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("pack_preferences"));
    }

    /// One entry per `(language, module)`: a new choice replaces the old one
    /// (the language compared without case), `None` removes it, and the other
    /// entries are untouched.
    #[test]
    fn a_preference_replaces_or_removes_only_its_own_language_and_module() {
        let pref = |l: &str, m: &str, p: &str| PackPreference { language: l.into(), module: m.into(), pack: p.into() };
        let start = vec![pref("pt-BR", "radio", "a"), pref("pt-BR", "core", "b"), pref("de", "radio", "c")];
        assert_eq!(
            with_pack_preference(&start, "pt-br", "radio", Some("z")),
            vec![pref("pt-BR", "core", "b"), pref("de", "radio", "c"), pref("pt-br", "radio", "z")]
        );
        assert_eq!(
            with_pack_preference(&start, "pt-BR", "radio", None),
            vec![pref("pt-BR", "core", "b"), pref("de", "radio", "c")]
        );
    }

    #[test]
    fn the_source_list_survives_a_round_trip_and_is_absent_when_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let st = PersistedState { update_sources: vec!["a/b".into()], ..Default::default() };
        save(&path, &st).unwrap();
        assert_eq!(load(&path).update_sources, vec!["a/b".to_string()]);
        save(&path, &PersistedState::default()).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("update_sources"));
    }
}
