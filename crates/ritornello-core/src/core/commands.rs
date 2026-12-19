//! Remote and UI commands: playback/standby state machine, volume, tens, seeking within the track, held input, startup.

use super::*;

impl<P: Player> Core<P> {
    pub async fn handle_command(&mut self, cmd: Command) -> Result<()> {
        // In standby only the commands that wake the device act: the Power
        // key, and choosing a source — the owner's decision, so that picking
        // a source on the page, the remote or an MPD client turns the device
        // on there instead of doing nothing. The remote lock is the other
        // exception: it must be lockable and unlockable while the device
        // sleeps, or a locked remote could never be freed in standby — and a
        // key it refuses still says LOCKED on the console.
        // Everything else, presets and volume included, is still ignored.
        if self.standby
            && !matches!(
                cmd,
                Command::Power
                    | Command::SourceCycle
                    | Command::SelectSource(_)
                    | Command::ToggleInputLock
                    | Command::SetInputLock(_)
                    | Command::InputLockRefused
            )
        {
            return Ok(());
        }
        // The user's intent wins over a lock chime sounding over the paused
        // file: it is ended first (mpv paused again, the file put back), so
        // that the command applies to the paused file the user saw — a
        // play/pause toggled on mpv unpaused for the chime would pause it
        // for good. Only the commands that never touch the transport let it
        // sound on: the volume, the mute, `+10`, the lock itself, whose
        // chime replaces it (`lock_sound.rs`), and a key refused by the lock,
        // which only says so on screen.
        if !matches!(
            cmd,
            Command::VolumeUp
                | Command::VolumeDown
                | Command::SetVolume(_)
                | Command::Mute
                | Command::Plus10
                | Command::ToggleInputLock
                | Command::SetInputLock(_)
                | Command::InputLockRefused
        ) {
            self.finish_paused_chime().await;
        }
        // Pause and Stop during a sleep fade, or while it waits for the end
        // of the track, end it at once: the device goes to standby at the
        // volume to restore (see `ends_sleep_wind_down`).
        let outcome = if self.ends_sleep_wind_down(&cmd) {
            self.enter_standby().await
        } else {
            self.apply_command(cmd).await
        };
        // Publication on the way out of **every** command, rather than a call
        // in each one: volume, mute, standby and active source all change
        // here, and a forgotten branch would leave the UI showing a stale
        // state without anything flagging it. The channel deduplicates, so
        // publishing for nothing costs no frame. Published even on error: the
        // partial state reached is what the UI must show.
        self.publish_state();
        outcome
    }

    /// Sets the remote lock and says so on screen.
    ///
    /// Absolute, so that a `Toggle` and a `Set` meet in one place and a `Set`
    /// repeated is harmless. The lock is only state and feedback here: the
    /// input plugins that opted in read it from the published state and
    /// refuse their own keys; the core keeps applying every command it
    /// receives. Persisted on every change, read back only after an update
    /// restart — see the field. The overlay is shown even
    /// when the value did not change, so that pressing the unlock key on an
    /// unlocked device still answers — and so is the lock sound, for the
    /// same reason: a device asleep has no screen, and the chime is then the
    /// key's only answer (`lock_sound.rs`; it never fails the lock).
    pub(super) async fn set_input_lock(&mut self, locked: bool) {
        self.input_locked = locked;
        self.persist();
        tracing::info!("remote lock: {}", if locked { "on" } else { "off" });
        let key = if locked { "overlay_input_locked" } else { "overlay_input_unlocked" };
        let text = self.catalog.read().await.get(key).to_string();
        self.show_message(text);
        let motif = if locked { crate::lock_sound::Motif::Lock } else { crate::lock_sound::Motif::Unlock };
        self.play_lock_sound(self.settings.lock_sound, motif, self.settings.lock_sound_volume).await;
    }

    /// A key refused by a locked remote: the LOCKED message again, so the key
    /// gets an answer — and nothing else. No chime (it belongs to a lock
    /// change, and a remote pressed in a child's hands would ring on every
    /// key), no write, no change of the lock. Only while locked: a refusal
    /// sent just before an unlock reached the plugin must not claim LOCKED
    /// over the UNLOCKED just shown. The plugin throttles what it sends.
    pub(super) async fn say_input_locked(&mut self) {
        if !self.input_locked {
            return;
        }
        let text = self.catalog.read().await.get("overlay_input_locked").to_string();
        self.show_message(text);
    }

    /// Absolute volume, the only way in for a setting that comes from no key:
    /// MPD's `setvol`. Same side effects as the relative step — mpv, disk,
    /// overlay — because a volume changed from the network must announce
    /// itself on screen like one changed from the remote.
    ///
    /// During a sleep fade, the new value is the volume to restore once in
    /// standby, and mpv is left to the fade (`retarget_fade`): it is still
    /// persisted at once, so a restart mid-fade never wakes the device low.
    pub(super) async fn set_volume(&mut self, v: u8) -> Result<()> {
        self.volume = v.min(100);
        if !self.retarget_fade(self.volume) {
            self.player.set_volume(self.volume).await?;
        }
        self.persist();
        self.show_overlay().await;
        Ok(())
    }

    /// One volume step (±5), applied to mpv, persisted, shown as an overlay.
    /// Shared by fresh presses and held repeats; only the caller decides how
    /// to re-arm `volume_deadline`.
    pub(super) async fn step_volume(&mut self, up: bool) -> Result<()> {
        let v = self.volume as i16 + if up { 5 } else { -5 };
        self.set_volume(v.clamp(0, 100) as u8).await
    }

    /// Entry point for everything that used to call `handle_command`: fresh
    /// commands pass through unchanged; held (autorepeat) volume commands are
    /// paced by `volume_deadline`. Held on any other command is a no-op — the
    /// remote's autorepeat only means something for the volume.
    pub async fn handle_input(&mut self, msg: InputMessage) -> Result<()> {
        if !msg.held {
            return self.handle_command(msg.cmd).await;
        }
        if self.standby {
            return Ok(());
        }
        let up = match msg.cmd {
            Command::VolumeUp => true,
            Command::VolumeDown => false,
            _ => return Ok(()),
        };
        let Some(deadline) = self.volume_deadline else { return Ok(()) };
        if Instant::now() < deadline {
            return Ok(());
        }
        let outcome = self.step_volume(up).await;
        self.volume_deadline =
            Some(Instant::now() + Duration::from_millis(self.settings.volume_repeat_interval_ms.into()));
        // Same publication contract as `handle_command`: the UI must see the
        // new volume even if mpv errored mid-way.
        self.publish_state();
        outcome
    }

    /// New settings from `PUT /api/settings` (via the `select!` loop of main).
    /// No bounds check here: the HTTP layer validates, and tests rely on tiny
    /// timings. Publishes the state, which carries the next alarm.
    pub fn set_settings(&mut self, s: crate::state::Settings) {
        // Pushed into the cover cache, which is the only other holder of
        // these settings. Here and not in an arm of the `select!`:
        // `set_settings` is the **single** passage point of every settings
        // change — the HTTP route as well as loading at startup —, hence the
        // only place where propagation cannot be forgotten by a future
        // caller. Synchronous because `CoverCache` keeps these settings under
        // a `std::sync` lock precisely for this.
        self.covers.set_cover_settings(crate::cover::CoverSettings::from(&s));
        // The sleep timer's remembered mode belongs to its menu, not to the
        // config page: the page PUTs back a copy it read earlier, which may
        // predate the last timer armed.
        let sleep_timer_mode = self.settings.sleep_timer_mode;
        self.settings = s;
        self.settings.sleep_timer_mode = sleep_timer_mode;
        self.persist();
        // An alarm added, moved or switched off changes the next one at once,
        // not at the next minute check.
        self.refresh_next_alarm(crate::update::now_unix_s() as i64);
        self.publish_state();
    }

    /// Startup: what the process does with the active source when it
    /// launches, per `settings.startup_power`. Called once by `main`, which
    /// treats a failure as best-effort — startup must never put systemd in a
    /// restart loop.
    ///
    /// The `On` branch persists before waking: `start_in_standby` writes
    /// `standby: true` on the other side, and without this the file would
    /// keep saying "in standby" after a boot that woke everything up — a
    /// later switch to `Previous` would then resurrect a standby the device
    /// left behind long ago.
    ///
    /// `over` is the instruction a restart provoked by an install carries:
    /// `Previous` then behaves exactly as `StartupPower::Previous` would,
    /// **without writing the setting**, so the next ordinary boot obeys what
    /// the operator chose. It arrives as a parameter and is never read from
    /// disk here: the marker lives in `/var/lib/ritornello-update`, a
    /// directory this file has no business knowing about — `main` reads it
    /// once and hands the answer over.
    ///
    /// That restart also keeps the sleep timer, after the device is put back
    /// as it was: still running, armed for what is left; expired meanwhile,
    /// or already winding down, standby at once without waking first — the
    /// spec's "direct standby". Every other start drops it. The alarms it
    /// made the device miss come next, from `main`, with a clock read once
    /// this has returned (`catch_up_after`): waking the source here can take
    /// seconds, and they may hold a minute boundary.
    pub async fn startup(&mut self, over: crate::update::StartupOverride, now_unix_s: u64) -> Result<()> {
        let sleep = self.persisted_sleep.take();
        let (in_standby, sleep) = match over {
            crate::update::StartupOverride::Previous { .. } => {
                let expired = sleep.is_some_and(|t| t.ends_at_unix_s <= now_unix_s);
                (self.persisted_standby || expired, sleep.filter(|_| !expired))
            }
            crate::update::StartupOverride::AsConfigured => {
                let in_standby = match self.settings.startup_power {
                    StartupPower::On => false,
                    StartupPower::Standby => true,
                    StartupPower::Previous => self.persisted_standby,
                };
                (in_standby, None)
            }
        };
        // The remote lock follows the same rule as the timer: kept by the
        // restart an update provokes, dropped by every other. Restored
        // silently (nothing was toggled: no overlay, no chime) and published,
        // so that the relay writes it to the input plugins at connection.
        // Set before the writes below, which is also what drops a lock left
        // on disk by a start that does not keep it.
        let locked = std::mem::take(&mut self.persisted_input_locked);
        self.input_locked = locked && matches!(over, crate::update::StartupOverride::Previous { .. });
        self.publish_state();
        // Both branches persist, which is also what drops a timer left on
        // disk by a start that does not keep it.
        let outcome = if in_standby {
            self.start_in_standby().await
        } else {
            // Lowered and written here too, so that the file describes an
            // awake device.
            self.leave_standby();
            self.resume().await
        };
        if let Some(sleep) = sleep {
            self.restore_sleep(sleep, now_unix_s);
        }
        outcome
    }

    /// The flag half of every wake: lowered, then written to disk **before**
    /// anything that can wait on a plugin. An unreachable Source makes the
    /// caller wait up to 5 s, and `StartupPower::Previous` must find the
    /// intended state even if the power is cut during that wait.
    ///
    /// Shared by the four ways out of standby — the Power key, startup, a
    /// source asking to be played (`handle_play_request`) and a source chosen
    /// in standby (`wake_on`) — which differ only in what they ask the
    /// sources afterwards. Leaving the standby view
    /// needs nothing more: `player_state` derives it from this flag, and each
    /// caller publishes on its way out.
    pub(super) fn leave_standby(&mut self) {
        self.standby = false;
        self.persist();
    }

    /// A source chosen while in standby (`SelectSource`, `SourceCycle`):
    /// the device wakes on it. The active source is woken where it was, as
    /// the Power key wakes it (`resume`, `Wake`); another one is switched to
    /// without waking the old one first — the rule `handle_play_request`
    /// already applies to a disc that wakes the device, since waking the old
    /// source would start it for an instant only to cut it off. `None` (no
    /// source at all) leaves the device asleep: there is nothing to wake on.
    pub(super) async fn wake_on(&mut self, target: Option<String>) -> Result<()> {
        let Some(name) = target else { return Ok(()) };
        // The flag first, then the wake: see `leave_standby`.
        self.leave_standby();
        if name == self.active_source {
            return self.resume().await;
        }
        self.prepare_player().await?;
        self.cycle_source(Some(name), SourceReq::Activate).await
    }

    /// Startup in standby (`settings.startup_power`): mpv is configured
    /// (volume, audio device) so a later wake starts right, but the active
    /// source is not woken and the display shows the standby status.
    ///
    /// `standby_status` is not resolved here: it already is, since
    /// construction (see its doc) — no sources_catalog read on this path.
    pub async fn start_in_standby(&mut self) -> Result<()> {
        self.standby = true;
        // Written before touching mpv, like the standby half of
        // `Command::Power`: what is on disk must describe the device even if
        // the calls below fail.
        self.persist();
        self.player.set_volume(self.volume).await?;
        if let Some(device) = self.audio_device.clone() {
            self.player.set_audio_device(&device).await?;
        }
        self.publish_state();
        // A held key must re-press after standby: stale deadlines don't survive it.
        self.volume_deadline = None;
        Ok(())
    }

    /// Enters standby: the half of `Command::Power` that puts the device to
    /// sleep, shared with the sleep timer's deadline.
    ///
    /// Always clears the sleep timer. If it was fading, mpv is set back to
    /// the volume to restore once the player is stopped — whether or not the
    /// stop succeeded — so the next listening never starts at the bottom of
    /// the fade.
    pub(super) async fn enter_standby(&mut self) -> Result<()> {
        let restore = self.take_sleep_timer();
        let outcome = self.enter_standby_flags_and_player().await;
        match restore {
            Some(v) => outcome.and(self.player.set_volume(v).await),
            None => outcome,
        }
    }

    /// What entering standby does to the flags, the Source and the player —
    /// `Command::Power`'s own sequence, moved here unchanged.
    async fn enter_standby_flags_and_player(&mut self) -> Result<()> {
        // The sleep timer's standby comes from no command: a paused chime
        // ends here before the stop (`lock_sound.rs`).
        self.finish_paused_chime().await;
        self.standby = true;
        // Persist **before** notifying the Source, for the same
        // reason as `leave_standby`'s: an unreachable Source
        // makes us wait up to 5 s, and `StartupPower::Previous`
        // must find the intended standby even if the power is cut
        // during that wait.
        self.persist();
        let _ = self.active_request(SourceReq::Deactivate).await;
        self.player.stop().await?;
        self.expecting_stream = false;
        self.playback = false;
        // Same reason as above: the Source's answer to
        // `Deactivate` is ignored, and the standby view that
        // follows would bypass the guard of `handle_source_update`.
        self.set_identity(None);
        // The preset count and the status only make sense for the
        // active Source: standby forgets both, and the next Source
        // (activate/wake) will redeclare them if it has any.
        // Without this clearing, the old source's status
        // ("NO DISC") survived standby in memory, ready to
        // reappear on wake before the Source had spoken again.
        self.preset_count = None;
        self.source_status = None;
        // Same fate for the eject capability: in standby only the
        // commands that wake the device get through
        // (`handle_command`), and the Source will redeclare it on
        // wake.
        self.can_eject = false;
        // Same fate again for the finite-list capability, for the
        // same reason.
        self.has_finite_list = false;
        // The volume/mute overlay does not survive entering
        // standby: it keeps priority in `player_state`, and
        // "VOLUME 65 %" stayed on screen for up to 2 s after
        // power-off before the standby word appeared.
        self.overlay = None;
        // A pending `+10` goes with its overlay. `apply_command`'s abandon
        // guard already drops it on the Power key, but a sleep timer's
        // standby does not pass through `apply_command`.
        self.pending_tens = 0;
        // `standby_status` is not resolved here: it already is,
        // since construction and every `set_locale` (see its
        // doc) — never again at the moment standby is entered.
        // A held key must re-press after standby: stale deadlines don't survive it.
        self.volume_deadline = None;
        Ok(())
    }

    /// Pauses what plays, or resumes what is paused.
    async fn toggle_pause(&mut self) -> Result<()> {
        // Flip the belief **after** mpv has accepted, never
        // before. The `?` propagates a `toggle_pause` failure and
        // leaves `paused` intact: that is the very value
        // `PlayerState.playback` publishes, and the one the MPD
        // plugin compares its `pause 0`/`pause 1` against — a core
        // that believes itself paused in front of an mpv that
        // plays answers "paused" to a client whose music goes on,
        // and the following `pause 0` is then judged a no-op and
        // ignored.
        //
        // An alarm's Play comes here from no command: a paused chime has
        // mpv unpaused, and the toggle would pause it (`lock_sound.rs`).
        self.finish_paused_chime().await;
        // Resuming over an unknown `af` — a paused chime's end that mpv did
        // not confirm may have left the chime's chain, the music held at
        // gain 0 — writes the setting's chain whole first, while the file
        // is still paused: no click, and never music resumed silent.
        if self.paused
            && self.eq_chain_written.is_none()
            && let Err(e) = self.write_chain().await
        {
            tracing::warn!("chain rewrite before resuming: {e}");
        }
        self.player.toggle_pause().await?;
        self.paused = !self.paused;
        Ok(())
    }

    /// Play, and never pause: resumes a pause, does nothing to what already
    /// plays, and asks the active source to play when nothing is loaded. The
    /// Play half of `Command::PlayPause`, shared with an alarm, which must
    /// never pause the device nor go through `Command::Power`.
    pub(super) async fn play(&mut self) -> Result<()> {
        if self.playback {
            if self.paused {
                self.toggle_pause().await?;
            }
            return Ok(());
        }
        // Nothing is loaded: `stop` **clears mpv's playlist**, so
        // "toggle pause" has nothing left to resume. The Play key
        // therefore did nothing at all after a Stop, on every
        // source — measured on the radio as well as on files. We
        // ask the active source to play, which is exactly what
        // the key promises.
        //
        // **`Play` and not `Activate`**, and the difference is
        // one the core is the only one able to make: "the user
        // pressed Play" and "this source has just become the
        // active one" are two intentions that used to share a
        // signal. A source may answer the second by playing
        // nothing — the cd, whose arrival is configurable, does
        // so by default — and the key went inert with it. The
        // SDK's default keeps `Play` behaving as `Activate`, so
        // no other source changes.
        //
        // `playback` and not `expecting_stream`: the first says
        // "something plays, of whatever nature", the second only
        // holds for restartable streams. A pause touches neither —
        // so resuming stays a simple toggle, without reloading.
        if let Some(action) = self.active_request(SourceReq::Play).await? {
            self.apply(action).await?;
        }
        Ok(())
    }

    pub(super) async fn apply_command(&mut self, cmd: Command) -> Result<()> {
        // Any command other than Plus10/Select abandons a pending tens
        // sequence: pressing volume mid-sequence is a change of mind, not a
        // step of it. When an offset was actually armed, its `+NN` overlay
        // must go with it: `player_state` gives the overlay absolute
        // priority, and none of the arms below (PlayPause, Stop, Next, Prev,
        // Eject) rewrite it on their own, so without clearing it here the
        // display would keep showing an offset that no longer applies until
        // the deadline expires on its own. `handle_command`'s trailing
        // `publish_state` picks up the clear — no need to publish here too.
        // The `!= 0` guard on `mem::take` keeps VolumeUp/Mute/Power
        // unaffected: they already overwrite or clear `self.overlay` right
        // after this.
        if !matches!(cmd, Command::Plus10 | Command::Select(_))
            && std::mem::take(&mut self.pending_tens) != 0
        {
            self.overlay = None;
        }
        match cmd {
            Command::Select(n) => {
                let tens = std::mem::take(&mut self.pending_tens);
                if tens != 0 {
                    // The consumed offset's overlay has said what it had to
                    // say; the source's own status takes over.
                    self.overlay = None;
                }
                // **Key 0 is worth ten, so each decade covers 1..10, 11..20,
                // 21..30 — never 1..9 then 10..19.** The owner asked for pages
                // of ten starting at 1, and the physical remote has to name the
                // very same groups as the web grid (see `PresetGrid.vue`),
                // so the change belongs here and not only in the page.
                //
                // What it buys beyond the pages: preset 10 used to need `+10`
                // then `0`, while `0` alone did nothing at all — a key that is
                // inert until you have pressed another one first. Now `0` picks
                // 10, `+10` `0` picks 20, and the last decade is no longer half
                // empty.
                //
                // Selections that are **not** a remote digit — the web grid, the
                // MPD server — carry an absolute preset number and reach this
                // arm with `pending_tens` at zero, so they pass through
                // untouched. Zero is not a preset number, so no caller can mean
                // "preset 0" here.
                //
                // A source may expose up to 255 numbers, so an offset can push
                // the sum past what a preset number holds. Saturating would
                // land on preset 255 — a wrong one; the selection is dropped
                // instead (the offset and its overlay are already consumed).
                let Some(n) = tens.checked_add(if n == 0 { 10 } else { n }) else {
                    return Ok(());
                };
                self.retry_count = 0;
                if let Some(action) = self.active_request(SourceReq::Select(n)).await? {
                    self.apply(action).await?;
                }
            }
            // `Next`/`Prev` now carry both semantics: the active source
            // decides (preset for the radio, track for the cd — see
            // `SourcePlugin::next`/`prev` of each plugin). Resetting
            // `retry_count` to 0 here is correct for a preset change (new
            // radio stream, a retry on the old one would make no sense) and
            // harmless for a cd track change (`retry_count` only concerns the
            // restart of an expected network stream, not cd playback):
            // nothing to distinguish between the two sources on this point.
            Command::Next => {
                self.retry_count = 0;
                if let Some(action) = self.active_request(SourceReq::Next).await? {
                    self.apply(action).await?;
                }
            }
            Command::Prev => {
                self.retry_count = 0;
                if let Some(action) = self.active_request(SourceReq::Prev).await? {
                    self.apply(action).await?;
                }
            }
            Command::Eject => {
                if let Some(action) = self.active_request(SourceReq::Eject).await? {
                    self.apply(action).await?;
                }
            }
            Command::VolumeUp | Command::VolumeDown => {
                self.step_volume(cmd == Command::VolumeUp).await?;
                self.volume_deadline = Some(
                    Instant::now() + Duration::from_millis(self.settings.volume_repeat_initial_ms.into()),
                );
            }
            Command::SetVolume(v) => {
                // No `volume_deadline` to re-arm: this is not a key, nothing
                // can be held.
                self.set_volume(v).await?;
            }
            Command::Mute => {
                self.muted = !self.muted;
                self.player.set_mute(self.muted).await?;
                self.show_overlay().await;
            }
            Command::PlayPause => {
                if self.playback {
                    self.toggle_pause().await?;
                } else {
                    self.play().await?;
                }
            }
            Command::Stop => {
                // Read before it falls: only a stream drops its song below.
                let was_stream = self.expecting_stream;
                self.expecting_stream = false;
                self.playback = false;
                self.player.stop().await?;
                // The stopped track stays on screen, **armed**, until the
                // Source answers — done before notifying it, so the published
                // flag already says "nothing sounds" during that wait. A
                // Source that arms the same identity then changes nothing on
                // screen; one that answers `Nothing` without `armed` clears
                // it (the default SDK `stop()`, hence every third-party
                // source). This used to forget the identity here, so that an
                // unreachable Source (up to 5 s, the timeout of
                // `SourceClient::request`) would not leave the stopped title
                // up; that title is now exactly the one we want kept during
                // the wait — and cleared once the request has failed, below.
                //
                // The position goes, though: it measured a playback that
                // ended, and only an identity change drops the anchor — which
                // a same-identity arming is not. Left in place, a stream's
                // anchor would resume under the next Play of this same track,
                // advanced by the whole time spent stopped.
                self.forget_position();
                // A stopped stream keeps its station, not the song that was
                // on air (see `forget_the_moment`). The moment goes first and
                // the arming follows, so that no published frame ever says
                // "armed" while still carrying the `known` of the song that
                // was on air.
                if was_stream {
                    self.forget_the_moment();
                }
                match self.metadata.identity().cloned() {
                    Some(id) => self.set_identity_state(Some(id), true),
                    None => self.set_identity(None),
                }
                // The Source was not consulted for this stop: tell it,
                // otherwise one that keeps its own playback state (the cd)
                // would keep it wrong and later announce metadata for a
                // stopped track. Best effort: a silent Source prevents
                // nothing.
                //
                // Any action the reply carries is deliberately ignored, not
                // merely uncollected: the user asked to stop, and a Source
                // answering with something to play would contradict that —
                // applying it here would be the defect, not an improvement.
                // Same doctrine as `cycle_source`'s `Deactivate` and standby
                // entry's `Deactivate` just below: a discarded reply that is
                // actually the right call, spelled out so it reads the same
                // as those two rather than like the two drop-by-omission
                // bugs found on the event paths in `playback.rs`
                // (`TrackChanged`, `PlaybackIdle`'s `EndOfContent`/`Stop`) —
                // neither of which ever lived in this file.
                if let Err(e) = self.active_request(SourceReq::Stop).await {
                    tracing::debug!("stop notification to source: {e}");
                    // Nobody will confirm the arm: an unreachable Source
                    // (timed out, dead) cannot say what Play would start, so
                    // the screen must not keep promising it.
                    self.set_identity(None);
                }
            }
            Command::Power => {
                if self.standby {
                    // The flag first, then the wake: see `leave_standby`.
                    self.leave_standby();
                    self.resume().await?;
                } else {
                    // By hand, in any phase of a sleep timer: the timer goes
                    // with it (`enter_standby` clears it).
                    self.enter_standby().await?;
                }
            }
            Command::SourceCycle => {
                // The active source may no longer be in the order: that is
                // the state `forget_dead_source` leaves — the plugin is gone,
                // the music goes on, and its name stays displayed. In that
                // case the Source key must start again from the **first**
                // available source. A `position().unwrap_or(0)` followed by
                // the `+ 1` skipped the first to go to the second, which made
                // one source unreachable from the keyboard until a full
                // round had been made.
                let next = match self.source_order.iter().position(|n| n == &self.active_source) {
                    Some(idx) => self.source_order.get((idx + 1) % self.source_order.len()).cloned(),
                    None => self.source_order.first().cloned(),
                };
                if self.standby {
                    return self.wake_on(next).await;
                }
                self.cycle_source(next, SourceReq::Activate).await?;
            }
            Command::SelectSource(name) => {
                // Unknown: silently ignored, like an unbound key. The MPD
                // plugin has already answered `ACK 50` on its side — it only
                // offers names received from the sources_catalog, so getting
                // here means the source disappeared in the meantime (a plugin
                // just switched off from the UI, for instance).
                if !self.source_order.iter().any(|n| n == &name) {
                    tracing::debug!("unknown source {name} ignored");
                    return Ok(());
                }
                if self.standby {
                    return self.wake_on(Some(name)).await;
                }
                // Awake, choosing the already active source does nothing, so a
                // redundant `load` never cuts what plays. In standby it is a
                // source choice and wakes the device (handled above, `wake_on`).
                if name != self.active_source {
                    // `Some(name)`: `cycle_source` accepts `None` — "no
                    // source at all" — but this path always designates a
                    // name, the guard above having checked it in the order.
                    self.cycle_source(Some(name), SourceReq::Activate).await?;
                }
            }
            Command::Plus10 => {
                let next = self.pending_tens.saturating_add(10);
                self.pending_tens = match self.preset_count {
                    // Wrap past the last useful decade. A decade now covers
                    // `offset + 1 ..= offset + 10` (key 0 is worth ten, see
                    // `Select`), so the last one that holds anything starts at
                    // `((count - 1) / 10) * 10`: for 20 stations that is 10,
                    // whose decade is 11..20 — offset 20 would name 21..30 and
                    // hold nothing. Under the previous reading, where a decade
                    // was 10..19, offset 20 *was* needed to reach station 20;
                    // it no longer is, and allowing it would cost one dead
                    // press per cycle.
                    //
                    // `saturating_sub` guards the empty source: with no preset
                    // at all the only useful offset is zero.
                    Some(count) if next > (count.saturating_sub(1) / 10) * 10 => 0,
                    // No known count: saturate, don't wrap — we can't know
                    // where the end is.
                    None => next.min(240),
                    _ => next,
                };
                if self.pending_tens == 0 {
                    self.overlay = None;
                } else {
                    self.show_tens_overlay().await;
                }
            }
            Command::SeekForward | Command::SeekBackward => {
                // Silently ignored on non-seekable content: the key behaves
                // like an unbound key, which the remote already knows how to
                // do. A message would teach nothing to whoever just pressed.
                if self.playback && !self.expecting_stream {
                    let step = i64::from(self.settings.seek_step_s);
                    let delta = if cmd == Command::SeekForward { step } else { -step };
                    self.player.seek_relative(delta).await?;
                    self.refresh_position().await;
                }
            }
            Command::SeekTo(position_s) => {
                if self.playback && !self.expecting_stream {
                    self.player.seek_absolute(position_s).await?;
                    self.refresh_position().await;
                }
            }
            // The remote only has room for one physical key per mode, so it
            // toggles (see `Command::ToggleRandom`'s doc); the SPA and MPD
            // send the absolute value instead, like `SetVolume` beside
            // `VolumeUp`. Both persist and broadcast, exactly like the
            // volume: a setting, not a session state, and every wired
            // source must learn the new value at once, whether or not it is
            // the active one (see `push_play_mode`, in `sources.rs`).
            //
            // **Both modes are inert on a source with no finite list, and
            // the refusal belongs here rather than in each client.** The
            // core is the only party that knows `has_finite_list` — the
            // active source declares it, frame by frame — and there are four
            // ways in: web remote, physical key, MPD client, display. The
            // web greys its two keys on that same capability; without this
            // arm the three other surfaces could still arm a mode the radio
            // will never honour, which is precisely what an MPD client was
            // found doing.
            //
            // Silently, like `SeekForward` on non-seekable content just
            // above: the key behaves as an unbound one, and a message would
            // teach nothing to whoever pressed it.
            //
            // It refuses rather than quietly remembering, and that is the
            // point. Storing the value would let a key the user can only
            // read as inert arm shuffle for their next files session, and
            // would leave the web remote — which cannot send here at all —
            // disagreeing with the physical remote about what the device
            // remembers.
            Command::ToggleRandom | Command::SetRandom(_) | Command::CycleRepeat | Command::SetRepeat(_)
                if !self.has_finite_list => {}
            Command::ToggleRandom => {
                self.random = !self.random;
                self.persist();
                self.push_play_mode().await;
            }
            Command::CycleRepeat => {
                self.repeat = self.repeat.next();
                self.persist();
                self.push_play_mode().await;
                self.sync_loop_track().await?;
            }
            Command::SetRandom(v) => {
                self.random = v;
                self.persist();
                self.push_play_mode().await;
            }
            Command::SetRepeat(r) => {
                self.repeat = r;
                self.persist();
                self.push_play_mode().await;
                self.sync_loop_track().await?;
            }
            // Only reached awake: `handle_command`'s standby gate drops all
            // three, so a timer is never armed on a sleeping device.
            // Outside `SLEEP_TIMER_MINUTES` (more than ten hours) it is
            // not a timer the menu can send: ignored, not even remembered.
            Command::SetSleepTimer { minutes, mode } => {
                if crate::state::SLEEP_TIMER_MINUTES.contains(&minutes) {
                    // The menu's choice, remembered for the next timer: set
                    // before arming, whose own write then carries it.
                    self.settings.sleep_timer_mode = mode;
                    self.arm_sleep_timer(minutes, mode).await;
                }
            }
            Command::ExtendSleepTimer(minutes) => self.extend_sleep_timer(minutes).await,
            Command::CancelSleepTimer => self.cancel_sleep_timer().await,
            Command::ToggleInputLock => self.set_input_lock(!self.input_locked).await,
            Command::SetInputLock(locked) => self.set_input_lock(locked).await,
            Command::InputLockRefused => self.say_input_locked().await,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::core::*;
    use crate::core::test_support::*;
    use ritornello_proto::Repeat;
    use std::sync::Mutex;

    #[tokio::test]
    async fn standby_blocks_everything_but_power() {
        let (mut core, player_calls, _sc, _rx, _d) = setup();
        core.resume().await.unwrap();
        core.handle_command(Command::Power).await.unwrap();
        assert!(player_calls.lock().unwrap().contains(&"stop".to_string()));
        core.handle_command(Command::Select(3)).await.unwrap();
        // no new "play" call after standby until Power is pressed again
        assert_eq!(player_calls.lock().unwrap().iter().filter(|c| c.starts_with("play")).count(), 1);
        core.handle_command(Command::Power).await.unwrap();
        assert_eq!(player_calls.lock().unwrap().iter().filter(|c| c.starts_with("play")).count(), 2);
    }

    /// The source requests recorded, play-mode broadcasts left out (every
    /// wake hands the mode out, and that asks no source to play).
    fn source_requests(log: &Mutex<Vec<String>>) -> Vec<String> {
        log.lock().unwrap().iter().filter(|c| !c.contains(":SetPlayMode")).cloned().collect()
    }

    #[tokio::test]
    async fn in_standby_choosing_another_source_wakes_on_it_without_waking_the_old_one() {
        let (mut core, player_calls, source_calls, mut state_rx, dir) = setup();
        core.resume().await.unwrap();
        core.handle_command(Command::Power).await.unwrap();
        source_calls.lock().unwrap().clear();
        player_calls.lock().unwrap().clear();
        core.handle_command(Command::SelectSource("cd".into())).await.unwrap();
        let log = source_requests(&source_calls);
        assert!(log.contains(&"cd:Activate".to_string()), "{log:?}");
        assert!(!log.iter().any(|c| c.contains("Wake")), "no source woken: {log:?}");
        assert!(!log.contains(&"radio:Activate".to_string()) && !log.contains(&"radio:Play".to_string()), "{log:?}");
        // mpv prepared as every wake prepares it.
        assert!(player_calls.lock().unwrap().iter().any(|c| c.starts_with("vol ")));
        let state = state_rx.borrow_and_update().clone();
        assert!(!state.standby);
        assert_eq!(state.source, "cd");
        let disk = crate::state::load(&dir.path().join("state.json"));
        assert!(!disk.standby, "the wake is persisted");
        assert_eq!(disk.active_source, "cd");
    }

    #[tokio::test]
    async fn in_standby_choosing_the_active_source_wakes_it() {
        // Awake, choosing the active source does nothing (a redundant MPD
        // `load`); in standby it must not fall into that and stay asleep.
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.resume().await.unwrap();
        core.handle_command(Command::Power).await.unwrap();
        source_calls.lock().unwrap().clear();
        core.handle_command(Command::SelectSource("radio".into())).await.unwrap();
        assert_eq!(source_requests(&source_calls), vec!["radio:Wake".to_string()]);
        assert!(!core.player_state().standby);
    }

    #[tokio::test]
    async fn in_standby_an_unknown_source_leaves_the_device_asleep() {
        let (mut core, _pc, source_calls, _rx, dir) = setup();
        core.resume().await.unwrap();
        core.handle_command(Command::Power).await.unwrap();
        source_calls.lock().unwrap().clear();
        core.handle_command(Command::SelectSource("ghost".into())).await.unwrap();
        assert!(core.player_state().standby);
        assert!(source_requests(&source_calls).is_empty());
        assert!(crate::state::load(&dir.path().join("state.json")).standby);
    }

    #[tokio::test]
    async fn in_standby_the_source_key_wakes_on_the_next_source() {
        let (mut core, _pc, source_calls, _rx, dir) = setup();
        core.resume().await.unwrap();
        core.handle_command(Command::Power).await.unwrap();
        source_calls.lock().unwrap().clear();
        core.handle_command(Command::SourceCycle).await.unwrap();
        let log = source_requests(&source_calls);
        assert_eq!(core.active_source(), "cd");
        assert!(log.contains(&"cd:Activate".to_string()), "{log:?}");
        assert!(!log.iter().any(|c| c.contains("Wake")), "{log:?}");
        assert!(!core.player_state().standby);
        assert!(!crate::state::load(&dir.path().join("state.json")).standby, "the wake is persisted");
    }

    #[tokio::test]
    async fn in_standby_the_source_key_with_one_source_wakes_it() {
        // The cycle comes back to the active source: it is woken where it
        // was, not activated again.
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.resume().await.unwrap();
        assert!(core.remove_source("cd").await.unwrap());
        core.handle_command(Command::Power).await.unwrap();
        source_calls.lock().unwrap().clear();
        core.handle_command(Command::SourceCycle).await.unwrap();
        assert_eq!(source_requests(&source_calls), vec!["radio:Wake".to_string()]);
        assert!(!core.player_state().standby);
    }

    #[tokio::test]
    async fn in_standby_the_source_key_with_no_source_stays_asleep() {
        let (mut core, _rx, dir) = setup_without_source();
        core.handle_command(Command::Power).await.unwrap();
        core.handle_command(Command::SourceCycle).await.unwrap();
        assert!(core.player_state().standby);
        assert!(crate::state::load(&dir.path().join("state.json")).standby);
    }

    #[tokio::test]
    async fn in_standby_everything_else_stays_ignored() {
        let (mut core, player_calls, source_calls, _rx, _d) = setup();
        core.resume().await.unwrap();
        core.handle_command(Command::Power).await.unwrap();
        source_calls.lock().unwrap().clear();
        player_calls.lock().unwrap().clear();
        for cmd in [Command::VolumeUp, Command::SetVolume(10), Command::Select(2), Command::Next, Command::PlayPause, Command::Stop] {
            core.handle_command(cmd).await.unwrap();
        }
        assert!(core.player_state().standby);
        assert!(source_requests(&source_calls).is_empty(), "{:?}", source_requests(&source_calls));
        assert!(player_calls.lock().unwrap().is_empty(), "{:?}", player_calls.lock().unwrap());
    }

    #[tokio::test]
    async fn commands_without_any_source_do_nothing_and_do_not_panic() {
        // The thirteen requests to the active source went through the same
        // `panic!`: the slightest remote key on a device without a source
        // stopped the core. Without a source, a command **does nothing**, and
        // the log says so at `debug` — this is not an anomaly.
        let (mut core, _rx, dir) = setup_without_source();
        for cmd in [
            Command::Select(1),
            Command::Next,
            Command::Prev,
            Command::Eject,
            Command::Stop,
            Command::PlayPause,
            Command::SourceCycle,
            // Standby, then wake: the second goes through `resume` again.
            Command::Power,
            Command::Power,
        ] {
            let label = format!("{cmd:?}");
            core.handle_command(cmd).await.unwrap_or_else(|e| panic!("{label}: {e}"));
        }
        // The two player events that notify the source, and the stream
        // restart: same calls, same cleared table.
        core.handle_event(Event::TrackChanged(2)).await;
        core.handle_event(Event::PlaybackIdle).await;
        core.retry_stream().await.unwrap();
        assert_eq!(core.active_source(), "", "no command could have designated a source");
        drop(dir);
    }

    #[tokio::test]
    async fn the_play_key_restarts_when_nothing_plays() {
        // Reported defect, and it affected **all** sources: `stop` clears
        // mpv's playlist, so "toggle pause" had nothing left to resume and
        // the Play key did nothing at all. Measured on the radio as well as
        // on files before the fix.
        let (mut core, player_calls, _sc, _rx, _d) = setup();
        core.apply(SourceAction::play("http://fip")).await.unwrap();
        core.handle_command(Command::Stop).await.unwrap();
        player_calls.lock().unwrap().clear();

        core.handle_command(Command::PlayPause).await.unwrap();
        assert_eq!(
            *player_calls.lock().unwrap(),
            vec!["ytdl off".to_string(), "play http://fip".to_string()],
            "the active source must be asked again, not a pause into the void"
        );
    }

    #[tokio::test]
    async fn the_play_key_toggles_pause_when_playing() {
        // Guard of the previous test: a pause must stay a pause, and not
        // become a reload that would start again from the beginning of the
        // track.
        let (mut core, player_calls, _sc, _rx, _d) = setup();
        core.apply(SourceAction::play("http://fip")).await.unwrap();
        player_calls.lock().unwrap().clear();

        core.handle_command(Command::PlayPause).await.unwrap();
        assert_eq!(*player_calls.lock().unwrap(), vec!["pause".to_string()]);
        // And a second time: pausing does not "stop playing", so resuming
        // stays a simple toggle.
        core.handle_command(Command::PlayPause).await.unwrap();
        assert_eq!(*player_calls.lock().unwrap(), vec!["pause".to_string(), "pause".to_string()]);
    }

    #[tokio::test]
    async fn pause_and_resume_are_readable_in_the_published_state() {
        // The most read field of MPD's `status` command: without it, no
        // client can show the right button.
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.handle_command(Command::PlayPause).await.unwrap(); // starts playback
        assert_eq!(core.player_state().playback, Playback::Playing);
        core.handle_command(Command::PlayPause).await.unwrap();
        assert_eq!(core.player_state().playback, Playback::Paused);
        core.handle_command(Command::PlayPause).await.unwrap();
        assert_eq!(core.player_state().playback, Playback::Playing);
        core.handle_command(Command::Stop).await.unwrap();
        assert_eq!(core.player_state().playback, Playback::Stopped);
    }

    #[tokio::test]
    async fn an_mpv_failure_does_not_change_the_core_belief_about_pause() {
        // `paused` was flipped **before** `toggle_pause`, so an mpv failure
        // left the core believing the opposite of the truth. This is not
        // cosmetic: it is the value `PlayerState.playback` publishes, and the
        // one the MPD plugin compares its `pause 0`/`pause 1` against. A core
        // that believes itself paused in front of an mpv that plays answers
        // "paused" to a client whose music goes on, then judges the following
        // `pause 0` a no-op.
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.handle_command(Command::PlayPause).await.unwrap(); // starts playback
        assert_eq!(core.player_state().playback, Playback::Playing);

        core.player.pause_fails.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(
            core.handle_command(Command::PlayPause).await.is_err(),
            "the mpv failure must propagate, it must not be swallowed"
        );
        assert_eq!(
            core.player_state().playback,
            Playback::Playing,
            "mpv refused: the core must keep saying what is true"
        );

        // And resuming the dialogue puts the toggle back to work: the flag
        // was not damaged, it simply did not move.
        core.player.pause_fails.store(false, std::sync::atomic::Ordering::SeqCst);
        core.handle_command(Command::PlayPause).await.unwrap();
        assert_eq!(core.player_state().playback, Playback::Paused);
    }

    #[tokio::test]
    async fn the_play_key_asks_the_source_to_play_not_to_activate() {
        // Two intentions that used to share one signal. A source is entitled
        // to answer "this source is now the active one" by playing nothing —
        // the cd, whose arrival is configurable, does so by default — and
        // the Play key went inert with it. Only the core can tell the two
        // apart, so it is the core that must say which.
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.handle_command(Command::PlayPause).await.unwrap();
        assert_eq!(*source_calls.lock().unwrap(), vec!["radio:Play".to_string()]);
        // And a real pause stays a plain toggle: nothing is asked of the
        // source once something is playing.
        source_calls.lock().unwrap().clear();
        core.handle_command(Command::PlayPause).await.unwrap();
        assert!(source_calls.lock().unwrap().is_empty(), "a pause must not reload anything");
    }

    #[tokio::test]
    async fn a_pause_does_not_survive_a_new_play() {
        // The only clearing of `paused` is the one of the applied `Play`: if
        // it were forgotten, yesterday's pause would make a fresh playback
        // "paused".
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.handle_command(Command::PlayPause).await.unwrap(); // starts playback (radio, http://fip)
        core.handle_command(Command::PlayPause).await.unwrap(); // pauses
        assert_eq!(core.player_state().playback, Playback::Paused);
        // Selects another radio preset (`http://inter`): a new `Play` is
        // applied, and `paused` must fall back through this path alone.
        core.handle_command(Command::Select(3)).await.unwrap();
        assert_eq!(core.player_state().playback, Playback::Playing);
    }

    #[tokio::test]
    async fn standby_says_stopped_even_if_pause_was_set() {
        // This test isolates only the forgetting of the `paused` flag:
        // `Command::Power` sets `standby = true` and `playback = false` in the
        // same step, so it cannot tell which of the two conditions does the
        // work. What it proves: a `paused` set earlier must not leak into the
        // state reported during standby.
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.handle_command(Command::PlayPause).await.unwrap(); // starts playback
        core.handle_command(Command::PlayPause).await.unwrap(); // pauses
        assert_eq!(core.player_state().playback, Playback::Paused);
        core.handle_command(Command::Power).await.unwrap();
        assert_eq!(core.player_state().playback, Playback::Stopped);
    }

    #[tokio::test]
    async fn absolute_volume_replaces_the_volume_and_bounds_it() {
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.handle_command(Command::SetVolume(40)).await.unwrap();
        assert_eq!(core.player_state().volume, 40);
        core.handle_command(Command::SetVolume(200)).await.unwrap();
        assert_eq!(core.player_state().volume, 100, "upper bound");
        core.handle_command(Command::SetVolume(0)).await.unwrap();
        assert_eq!(core.player_state().volume, 0);
    }

    #[tokio::test]
    async fn absolute_volume_writes_an_overlay_like_the_relative_step() {
        // A volume changed from the network must announce itself on screen
        // like one changed from the remote.
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.handle_command(Command::SetVolume(40)).await.unwrap();
        assert!(core.player_state().overlay.is_some());
    }

    #[tokio::test]
    async fn held_volume_is_ignored_before_the_initial_delay() {
        // **Driven** deadline, never waited on. The previous version relied
        // on two consecutive lines executing in less than the 30 ms of the
        // initial timeout: under load -- a `cargo test --workspace` still
        // compiling while it tests -- scheduling exceeded that margin and the
        // test fell, once every few dozen runs. What it verifies no longer
        // depends on the machine's speed.
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.set_settings(quick_settings());
        core.resume().await.unwrap();
        core.handle_command(Command::VolumeUp).await.unwrap(); // 60 -> 65, arms the deadline
        // Pushed far away: the repeat has no reason to happen, however slow
        // what precedes may be.
        core.volume_deadline = Some(Instant::now() + Duration::from_secs(60));
        core.handle_input(InputMessage { cmd: Command::VolumeUp, held: true }).await.unwrap();
        assert_eq!(core.player_state().volume, 65, "a repeat before the initial timeout does nothing");
    }

    #[tokio::test]
    async fn held_volume_repeats_after_the_delay_then_at_the_interval() {
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.set_settings(quick_settings());
        core.resume().await.unwrap();
        core.handle_command(Command::VolumeUp).await.unwrap(); // 65

        // Deadline reached: the first repeat goes through. `Instant::now()`
        // is already in the past when `handle_input` reads it again -- time
        // does not go backwards, so this trigger is certain.
        let set = Instant::now();
        core.volume_deadline = Some(set);
        core.handle_input(InputMessage { cmd: Command::VolumeUp, held: true }).await.unwrap();
        assert_eq!(core.player_state().volume, 70, "first repeat after the initial timeout");

        // It re-armed the deadline for the next interval. Compared to the one
        // we **set**, and not to `Instant::now()`: the new one is "instant of
        // the repeat + interval", so it is later than `set` whatever happens.
        // Comparing it to the present would reintroduce the race this test
        // exists to remove.
        let rearmed = core.volume_deadline.expect("the interval must be re-armed");
        assert!(rearmed > set, "the deadline was not re-armed after the repeat");

        // A deadline in the future blocks the next repeat.
        core.volume_deadline = Some(Instant::now() + Duration::from_secs(60));
        core.handle_input(InputMessage { cmd: Command::VolumeUp, held: true }).await.unwrap();
        assert_eq!(core.player_state().volume, 70);

        // Interval elapsed: one more repeat, and only one.
        core.volume_deadline = Some(Instant::now());
        core.handle_input(InputMessage { cmd: Command::VolumeUp, held: true }).await.unwrap();
        assert_eq!(core.player_state().volume, 75, "then one per interval");
    }

    #[tokio::test]
    async fn held_volume_without_an_initial_press_does_nothing() {
        // A held event with no prior press (core restarted mid-hold): no
        // deadline is armed, nothing moves.
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.set_settings(quick_settings());
        core.resume().await.unwrap();
        core.handle_input(InputMessage { cmd: Command::VolumeDown, held: true }).await.unwrap();
        assert_eq!(core.player_state().volume, 60);
    }

    #[tokio::test]
    async fn held_on_a_non_volume_command_is_ignored() {
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.resume().await.unwrap();
        source_calls.lock().unwrap().clear();
        core.handle_input(InputMessage { cmd: Command::Next, held: true }).await.unwrap();
        assert!(source_calls.lock().unwrap().is_empty(), "a held Next must not reach the source");
    }

    #[tokio::test]
    async fn held_volume_is_blocked_in_standby() {
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.set_settings(quick_settings());
        core.resume().await.unwrap();
        core.handle_command(Command::VolumeUp).await.unwrap(); // 65, arms the deadline
        core.handle_command(Command::Power).await.unwrap();    // standby
        // No sleep: standby short-circuits `handle_input` **before** looking
        // at the deadline, so waiting for it to expire proved nothing. The
        // deadline is set in the past so the test fails if that
        // short-circuit disappeared.
        core.volume_deadline = Some(Instant::now());
        core.handle_input(InputMessage { cmd: Command::VolumeUp, held: true }).await.unwrap();
        assert_eq!(core.player_state().volume, 65);
    }

    #[tokio::test]
    async fn non_held_handle_input_is_equivalent_to_handle_command() {
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.resume().await.unwrap();
        core.handle_input(InputMessage::from(Command::Select(3))).await.unwrap();
        assert!(source_calls.lock().unwrap().iter().any(|c| c.contains("Select(3)")));
    }

    #[tokio::test]
    async fn plus10_is_shown_and_pushes_its_deadline_back() {
        // Each press shows the total (+10, +20) in the overlay, with the same
        // deadline as the volume.
        let (mut core, _pc, _sc, mut state_rx, _d) = setup();
        core.handle_command(Command::Plus10).await.unwrap();
        assert!(core.overlay_deadline().is_some());
        match state_rx.borrow_and_update().overlay.clone() {
            Some(Overlay::Tens { offset, text, .. }) => {
                assert_eq!(offset, 10);
                assert_eq!(text, "PRESET +10");
            }
            other => panic!("expected a Tens overlay, got {other:?}"),
        };
        core.handle_command(Command::Plus10).await.unwrap();
        match state_rx.borrow_and_update().overlay.clone() {
            Some(Overlay::Tens { offset, text, .. }) => {
                assert_eq!(offset, 20);
                assert_eq!(text, "PRESET +20");
            }
            other => panic!("expected a Tens overlay, got {other:?}"),
        };
    }

    #[tokio::test]
    async fn the_offset_is_consumed_by_the_digit_key() {
        // +10 then 4 = preset 14; the offset does not survive its
        // consumption.
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.handle_source_update("radio", update_with_count(Some(23)));
        core.handle_command(Command::Plus10).await.unwrap();
        core.handle_command(Command::Select(4)).await.unwrap();
        assert!(source_calls.lock().unwrap().iter().any(|c| c.contains("Select(14)")));
        core.handle_command(Command::Select(4)).await.unwrap();
        assert!(source_calls.lock().unwrap().iter().any(|c| c.contains("Select(4)")));
    }

    #[tokio::test]
    async fn the_zero_key_alone_is_worth_ten() {
        // **The change asked for by the owner**: decades cover 1..10, 11..20,
        // 21..30. The 0 key therefore names the tenth of its decade, and
        // alone it is worth 10. Previously it did *nothing* — an inert key
        // until `+10` had been pressed first.
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.handle_source_update("radio", update_with_count(Some(23)));
        core.handle_command(Command::Select(0)).await.unwrap();
        assert!(source_calls.lock().unwrap().iter().any(|c| c.contains("Select(10)")));
    }

    #[tokio::test]
    async fn zero_reaches_the_top_of_its_decade() {
        // 20 stations: `+10` then 0 = 20, the current decade being 11..20.
        // One more `+10` would wrap — see the next test.
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.handle_source_update("radio", update_with_count(Some(20)));
        core.handle_command(Command::Plus10).await.unwrap();
        core.handle_command(Command::Select(0)).await.unwrap();
        assert!(source_calls.lock().unwrap().iter().any(|c| c.contains("Select(20)")));
    }

    #[tokio::test]
    async fn plus10_wraps_after_the_last_decade() {
        // 23 stations: decades 1..10, 11..20, 21..23 — useful offsets 10 and
        // 20. The third press goes back to zero and turns the overlay off,
        // like the web window.
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.handle_source_update("radio", update_with_count(Some(23)));
        for _ in 0..3 {
            core.handle_command(Command::Plus10).await.unwrap();
        }
        assert!(core.overlay_deadline().is_none());
        core.handle_command(Command::Select(3)).await.unwrap();
        assert!(source_calls.lock().unwrap().iter().any(|c| c.contains("Select(3)")));
    }

    #[tokio::test]
    async fn tens_past_255_select_nothing() {
        // With 255 presets the last decade's offset is 250. 250 + 6 used to
        // saturate onto preset 255 — a wrong station, silently. It must
        // select nothing; the offset is consumed either way.
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.handle_source_update("radio", update_with_count(Some(255)));
        let selects = || {
            source_calls
                .lock()
                .unwrap()
                .iter()
                .filter(|c| c.contains("Select("))
                .cloned()
                .collect::<Vec<_>>()
        };
        for _ in 0..25 {
            core.handle_command(Command::Plus10).await.unwrap();
        }
        core.handle_command(Command::Select(6)).await.unwrap();
        assert!(selects().is_empty(), "250 + 6 must select nothing: {:?}", selects());
        assert!(core.overlay_deadline().is_none(), "the offset's overlay is consumed");

        // Re-armed, 250 + 5 is exactly the last preset.
        for _ in 0..25 {
            core.handle_command(Command::Plus10).await.unwrap();
        }
        core.handle_command(Command::Select(5)).await.unwrap();
        assert_eq!(selects().len(), 1);
        assert!(selects()[0].contains("Select(255)"), "{:?}", selects());

        // Key 0 is worth ten: 250 + 10 = 260, also nothing.
        for _ in 0..25 {
            core.handle_command(Command::Plus10).await.unwrap();
        }
        core.handle_command(Command::Select(0)).await.unwrap();
        assert_eq!(selects().len(), 1, "250 + 10 must select nothing: {:?}", selects());
    }

    #[tokio::test]
    async fn the_last_useful_decade_does_not_exceed_the_count() {
        // The counterpart of the bound: for a count exactly on a decade (20),
        // offset 20 would name 21..30, where there is nothing. It must wrap,
        // and that is what the old bound `(count / 10) * 10` let through —
        // it needed that offset when a decade was worth 10..19.
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.handle_source_update("radio", update_with_count(Some(20)));
        core.handle_command(Command::Plus10).await.unwrap();
        core.handle_command(Command::Plus10).await.unwrap();
        assert!(
            core.overlay_deadline().is_none(),
            "the second +10 must wrap to zero on 20 stations"
        );
    }

    #[tokio::test]
    async fn another_command_abandons_the_offset() {
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.handle_command(Command::Plus10).await.unwrap();
        core.handle_command(Command::VolumeUp).await.unwrap();
        core.handle_command(Command::Select(3)).await.unwrap();
        assert!(source_calls.lock().unwrap().iter().any(|c| c.contains("Select(3)")));
    }

    #[tokio::test]
    async fn abandoning_the_offset_also_clears_its_overlay() {
        // `VolumeUp` hides the defect (it writes its own overlay right
        // after): `PlayPause` writes no overlay, so nothing must clear the
        // `+NN` in its place other than the abandon guard itself. Without
        // the fix, the overlay stayed on screen until its deadline while the
        // offset was already abandoned.
        let (mut core, _pc, _sc, _rx, _d) = setup();
        core.handle_command(Command::Plus10).await.unwrap();
        assert!(core.overlay_deadline().is_some(), "the +10 overlay must be displayed");
        core.handle_command(Command::PlayPause).await.unwrap();
        assert!(
            core.overlay_deadline().is_none(),
            "the +NN overlay must disappear with the abandoned offset"
        );
    }

    #[tokio::test]
    async fn the_overlay_deadline_forgets_the_offset() {
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.handle_command(Command::Plus10).await.unwrap();
        core.expire_overlay();
        core.handle_command(Command::Select(3)).await.unwrap();
        assert!(source_calls.lock().unwrap().iter().any(|c| c.contains("Select(3)")));
    }

    #[tokio::test]
    async fn without_a_known_count_the_offset_saturates_without_wrapping() {
        // No declared count: we do not know where the end is, so no wrap —
        // saturation at 240.
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        for _ in 0..30 {
            core.handle_command(Command::Plus10).await.unwrap();
        }
        core.handle_command(Command::Select(3)).await.unwrap();
        assert!(source_calls.lock().unwrap().iter().any(|c| c.contains("Select(243)")));
    }

    #[tokio::test]
    async fn set_settings_persists() {
        let (mut core, _pc, _sc, _rx, dir) = setup();
        core.set_settings(crate::state::Settings {
            volume_repeat_initial_ms: 800,
            volume_repeat_interval_ms: 250,
            startup_power: StartupPower::Previous,
            ..Default::default()
        });
        let st = crate::state::load(&dir.path().join("state.json"));
        assert_eq!(st.settings.volume_repeat_initial_ms, 800);
        assert_eq!(st.settings.startup_power, StartupPower::Previous);
    }

    /// `update_last_run_day` is threaded through `Core` for exactly this:
    /// an **unrelated** settings write must not reset it, because
    /// `set_settings` is the single passage point every settings change
    /// goes through — the same `persist()` any of them ends in. Regressing
    /// this would make the scheduler forget it already ran today the next
    /// time the owner touches any other setting, and under either policy
    /// that installs — `UpdatePolicy::CheckAndInstall` or
    /// `UpdatePolicy::CheckAndInstallAll` — that means firing, and
    /// installing, a second time the same evening.
    #[tokio::test]
    async fn an_unrelated_settings_write_does_not_reset_the_last_run_day() {
        let (mut core, _pc, _sc, _rx, dir) =
            setup_persisted(PersistedState { update_last_run_day: Some(126250), ..Default::default() });
        core.set_settings(crate::state::Settings { seek_step_s: 45, ..Default::default() });
        let st = crate::state::load(&dir.path().join("state.json"));
        assert_eq!(st.update_last_run_day, Some(126250));
    }

    #[tokio::test]
    async fn the_seek_keys_act_on_finite_content() {
        let (mut core, calls, _, _, _dir) = setup();
        // Finite content: switch from `radio` (default active source) to `cd`.
        core.handle_command(Command::SourceCycle).await.unwrap();
        core.handle_command(Command::SeekForward).await.unwrap();
        core.handle_command(Command::SeekBackward).await.unwrap();
        core.handle_command(Command::SeekTo(198)).await.unwrap();
        let log = calls.lock().unwrap().clone();
        assert!(log.contains(&"seek_relative 10".to_string()), "{log:?}");
        assert!(log.contains(&"seek_relative -10".to_string()), "{log:?}");
        assert!(log.contains(&"seek_absolute 198".to_string()), "{log:?}");
    }

    /// On a live stream, the key does nothing — like an unbound key. No
    /// message, no frame: the content is not seekable, and saying so would
    /// teach nothing to whoever just pressed.
    #[tokio::test]
    async fn the_seek_keys_are_ignored_on_a_stream() {
        let (mut core, calls, _, _, _dir) = setup();
        // Stream: `radio` is already the active source, `PlayPause` makes it play.
        core.handle_command(Command::PlayPause).await.unwrap();
        calls.lock().unwrap().clear();
        core.handle_command(Command::SeekForward).await.unwrap();
        core.handle_command(Command::SeekTo(198)).await.unwrap();
        assert!(
            calls.lock().unwrap().iter().all(|c| !c.starts_with("seek_")),
            "{:?}",
            calls.lock().unwrap()
        );
    }

    #[tokio::test]
    async fn the_seek_step_follows_the_setting() {
        let (mut core, calls, _, _, _dir) = setup();
        // `set_settings` already exists (it serves the `PUT /api/settings` route).
        core.set_settings(crate::state::Settings { seek_step_s: 30, ..Default::default() });
        // Finite content: switch from `radio` to `cd`.
        core.handle_command(Command::SourceCycle).await.unwrap();
        core.handle_command(Command::SeekForward).await.unwrap();
        assert!(calls.lock().unwrap().contains(&"seek_relative 30".to_string()));
    }

    #[tokio::test]
    async fn an_ephemeral_message_disarms_a_pending_offset() {
        // A source's ephemeral message ("empty preset") borrows the same
        // overlay slot as the +NN total and steals it: without disarming the
        // offset here, the next digit press would still compose the old
        // offset while the screen no longer shows +NN but the source's
        // message.
        let (mut core, _pc, source_calls, mut state_rx, _d) = setup();
        core.handle_command(Command::Plus10).await.unwrap();
        assert!(matches!(state_rx.borrow_and_update().overlay, Some(Overlay::Tens { .. })));

        let mut ephemeral = bare_update();
        ephemeral.transient = true;
        ephemeral.status_text = Some(Text::Verbatim("empty preset".into()));
        core.handle_source_update("radio", ephemeral);

        core.handle_command(Command::Select(3)).await.unwrap();
        assert!(
            source_calls.lock().unwrap().iter().any(|c| c.contains("Select(3)")),
            "with no armed offset, Select(3) must ask for preset 3"
        );
        assert!(
            !source_calls.lock().unwrap().iter().any(|c| c.contains("Select(13)")),
            "the offset abandoned by the ephemeral message must not be applied"
        );
    }

    #[tokio::test]
    async fn startup_in_standby_applies_the_volume_without_waking_the_source() {
        let (mut core, player_calls, source_calls, mut state_rx, _d) = setup();
        core.start_in_standby().await.unwrap();
        // mpv is configured (volume applied) so waking later starts right...
        // (FakePlayer::set_volume records "vol {v}", see FakePlayer above.)
        assert!(player_calls.lock().unwrap().iter().any(|c| c.starts_with("vol ")));
        // ...but the source was NOT woken, and the display shows standby.
        assert!(!source_calls.lock().unwrap().iter().any(|c| c.contains("Wake")), "no Wake in standby");
        assert_eq!(state_rx.borrow_and_update().status.as_deref(), Some("STANDBY"));
        assert!(core.player_state().standby);
        // Power then wakes normally.
        core.handle_command(Command::Power).await.unwrap();
        assert!(!core.player_state().standby);
        assert!(source_calls.lock().unwrap().iter().any(|c| c.contains("Wake")));
    }

    /// Drives a whole startup and answers the only observable criterion: was
    /// the source woken?
    ///
    /// Takes the override too, because that is the real signature of the
    /// startup path — the two tests below differ only in what they hold
    /// fixed.
    async fn wakes_with_override(
        startup_power: StartupPower,
        persisted_standby: bool,
        over: crate::update::StartupOverride,
    ) -> bool {
        let persisted = PersistedState {
            standby: persisted_standby,
            settings: crate::state::Settings { startup_power, ..Default::default() },
            ..Default::default()
        };
        let (mut core, _pc, source_calls, _rx, _d) = setup_persisted(persisted);
        core.startup(over, crate::update::now_unix_s()).await.unwrap();
        // The guard is a temporary of the tail expression, so edition
        // 2024 drops it *before* the block's locals and it cannot
        // outlive `source_calls`. Up to edition 2021 the reverse held,
        // and this needed a binding of its own to release the lock.
        source_calls.lock().unwrap().iter().any(|c| c.contains("Wake"))
    }

    /// The three values of `startup_power`, on the only observable criterion:
    /// is the source woken? `Previous` is tested in both directions,
    /// otherwise a `Previous` treated as `On` would pass half the test.
    #[tokio::test]
    async fn startup_follows_the_power_on_setting() {
        async fn wakes(startup_power: StartupPower, persisted_standby: bool) -> bool {
            wakes_with_override(
                startup_power,
                persisted_standby,
                crate::update::StartupOverride::AsConfigured,
            )
            .await
        }

        assert!(wakes(StartupPower::On, true).await, "\"on\" ignores the standby on disk");
        assert!(!wakes(StartupPower::Standby, false).await, "\"standby\" never wakes");
        assert!(wakes(StartupPower::Previous, false).await, "was on: we relaunch");
        assert!(!wakes(StartupPower::Previous, true).await, "was in standby: we stay there");
    }

    /// The 3 a.m. case, driven through the startup path rather than through
    /// the setting: an install-induced restart must not wake a device that was
    /// in standby, whatever the setting says.
    #[tokio::test]
    async fn an_install_induced_restart_does_not_wake_a_device_in_standby() {
        use crate::update::StartupOverride;
        // StartupPower::On is the default, and is what would start playing.
        let woke = wakes_with_override(StartupPower::On, true, StartupOverride::Previous { since_unix_s: 0 }).await;
        assert!(!woke, "a restart after an install woke a device in standby");
        // And the same start, outside the marker's window, obeys the setting.
        let woke = wakes_with_override(StartupPower::On, true, StartupOverride::AsConfigured).await;
        assert!(woke);
    }

    /// The other half, and it is what stops the override from being a
    /// disguised "always stay asleep": a device that was PLAYING when the
    /// install restarted it starts playing again.
    #[tokio::test]
    async fn an_install_induced_restart_resumes_a_device_that_was_playing() {
        use crate::update::StartupOverride;
        // The setting says "standby", so obeying it would prove nothing here:
        // only reading the persisted state can produce a wake.
        let woke =
            wakes_with_override(StartupPower::Standby, false, StartupOverride::Previous { since_unix_s: 0 }).await;
        assert!(woke, "a restart after an install left a playing device asleep");
    }

    #[tokio::test]
    async fn the_two_modes_travel_in_the_published_state() {
        let (mut core, _pc, _sc, state_rx, _d) = setup();
        // Without this the four commands below are refused: the modes only
        // exist on a source that declares a finite list.
        declare_finite_list(&mut core, "radio");
        assert!(!state_rx.borrow().random);
        core.handle_command(Command::SetRandom(true)).await.unwrap();
        assert!(state_rx.borrow().random);
        core.handle_command(Command::ToggleRandom).await.unwrap();
        assert!(!state_rx.borrow().random, "the toggle serves the physical key");
        core.handle_command(Command::SetRepeat(Repeat::All)).await.unwrap();
        assert_eq!(state_rx.borrow().repeat, Repeat::All);
        core.handle_command(Command::CycleRepeat).await.unwrap();
        assert_eq!(state_rx.borrow().repeat, Repeat::One, "the cycle serves the physical key here too");
        core.handle_command(Command::CycleRepeat).await.unwrap();
        assert_eq!(state_rx.borrow().repeat, Repeat::Off, "the cycle comes back to off after one");
    }

    #[tokio::test]
    async fn the_repeat_key_cycles_off_all_one_and_back() {
        let (mut core, _pc, _sc, state_rx, _d) = setup();
        declare_finite_list(&mut core, "radio");
        for expected in [Repeat::All, Repeat::One, Repeat::Off] {
            core.handle_command(Command::CycleRepeat).await.unwrap();
            assert_eq!(state_rx.borrow().repeat, expected);
        }
    }

    #[tokio::test]
    async fn the_modes_survive_a_restart() {
        // Same treatment as the volume: a setting, not a session state.
        let (mut core, _pc, _sc, _rx, dir) = setup();
        declare_finite_list(&mut core, "radio");
        core.handle_command(Command::SetRandom(true)).await.unwrap();
        core.handle_command(Command::SetRepeat(Repeat::All)).await.unwrap();

        let persisted = crate::state::load(&dir.path().join("state.json"));
        let (mut reloaded, _pc2, _sc2, _rx2, _d2) = setup_persisted(persisted);
        // The reloaded core has heard from no source yet, so it publishes
        // both modes masked — which is correct and is not what this test is
        // about. The source speaking is what makes the remembered setting
        // observable again, and that round trip is the real proof it
        // survived.
        declare_finite_list(&mut reloaded, "radio");
        assert!(reloaded.player_state().random, "random must survive a restart");
        assert_eq!(reloaded.player_state().repeat, Repeat::All, "repeat must survive a restart");
    }

    #[tokio::test]
    async fn standby_lets_no_mode_change_through() {
        // `handle_command` returns at once on anything but Power or a source
        // choice while asleep: an MPD `random 1` is acknowledged without effect, and that
        // is consistent with every other command in standby.
        let (mut core, _pc, _sc, state_rx, _d) = setup();
        declare_finite_list(&mut core, "radio");
        core.handle_command(Command::Power).await.unwrap();
        core.handle_command(Command::SetRandom(true)).await.unwrap();
        assert!(!state_rx.borrow().random, "standby swallows the command like every other one");
    }

    #[tokio::test]
    async fn a_source_with_no_finite_list_refuses_both_modes() {
        // The radio: nothing to shuffle, nothing to stop repeating. All four
        // commands must leave the setting where it was rather than arm a
        // mode the source will never honour.
        //
        // This arm is the **only** guard the physical key and the MPD
        // clients pass through — the web greys its own two keys on the same
        // capability, which is why the defect showed up on MPD first.
        //
        // **The published state cannot answer this on its own**, and a first
        // version of this test proved nothing because of it: publication is
        // masked by the very same capability, so a command that was honoured
        // and a command that was refused look identical from there. Removing
        // the guard left it green. What tells them apart is asking the source
        // to declare its list again, which unmasks whatever the command left
        // behind — then taking it away for the next one.
        let (mut core, _pc, _sc, state_rx, _d) = setup();
        for cmd in [
            Command::SetRandom(true),
            Command::ToggleRandom,
            Command::SetRepeat(Repeat::One),
            Command::CycleRepeat,
        ] {
            let label = format!("{cmd:?}");
            core.handle_command(cmd).await.unwrap();
            assert!(!state_rx.borrow().random, "{label}: nothing may show through on a mute source");
            assert_eq!(state_rx.borrow().repeat, Repeat::Off, "{label}: same for repeat");

            declare_finite_list(&mut core, "radio");
            assert!(!state_rx.borrow().random, "{label} armed random on a source with no list");
            assert_eq!(state_rx.borrow().repeat, Repeat::Off, "{label} armed repeat on a source with no list");
            core.handle_source_update("radio", update_with_capabilities(None, Some(false)));
        }
    }

    #[tokio::test]
    async fn a_refused_mode_command_leaves_the_remembered_setting_alone() {
        // Refusing is not forgetting. The setting is persisted like the
        // volume, so a spell on the radio — during which every mode command
        // is refused — must give it back untouched, not silently off.
        //
        // The refused `SetRandom(false)` in the middle is the point of the
        // test: an arm that wrote the value before deciding whether to
        // honour it would pass every assertion but this one.
        let (mut core, _pc, _sc, state_rx, _d) = setup();
        declare_finite_list(&mut core, "radio");
        core.handle_command(Command::SetRandom(true)).await.unwrap();
        assert!(state_rx.borrow().random);

        // The same source now says it has no finite list, the shape a real
        // frame takes when what plays becomes a stream.
        core.handle_source_update("radio", update_with_capabilities(None, Some(false)));
        assert!(!state_rx.borrow().random, "masked while the source cannot honour it");
        core.handle_command(Command::SetRandom(false)).await.unwrap();

        declare_finite_list(&mut core, "radio");
        assert!(state_rx.borrow().random, "the setting was masked, never erased nor overwritten");
    }

    #[tokio::test]
    async fn the_published_modes_never_outlive_the_finite_list() {
        // The invariant every client leans on: `random`/`repeat` are
        // never true while `has_finite_list` is false. The owner reported
        // the shuffle icon lit on the radio, next to a key that refused to
        // be pressed, because this mask did not exist.
        //
        // Standby asserted in the same test, and deliberately so: it is the
        // second way to reach a state where the commands are refused, and
        // the rule that made the radio lie would have made the sleeping
        // device lie in exactly the same way.
        let (mut core, _pc, _sc, state_rx, _d) = setup();
        declare_finite_list(&mut core, "radio");
        core.handle_command(Command::SetRandom(true)).await.unwrap();
        core.handle_command(Command::SetRepeat(Repeat::All)).await.unwrap();
        assert!(state_rx.borrow().random);
        assert_eq!(state_rx.borrow().repeat, Repeat::All);

        core.handle_source_update("radio", update_with_capabilities(None, Some(false)));
        {
            let s = state_rx.borrow();
            assert!(!s.has_finite_list);
            assert!(!s.random, "a mode the source cannot honour is not a mode the device is in");
            assert_eq!(s.repeat, Repeat::Off, "and the same for repeat");
        }

        declare_finite_list(&mut core, "radio");
        core.handle_command(Command::Power).await.unwrap(); // standby
        {
            let s = state_rx.borrow();
            assert!(!s.random, "standby masks the modes as it already masked has_finite_list");
            assert_eq!(s.repeat, Repeat::Off, "and the same for repeat");
        }
        core.handle_command(Command::Power).await.unwrap(); // wake
        // Still masked right after the wake, and that is not this rule's
        // doing: standby clears the capability itself alongside `can_eject`
        // (see the `Power` arm), and the active source redeclares it on its
        // next frame. The two modes therefore have exactly the window the
        // Eject key already had.
        assert!(!state_rx.borrow().random, "the capability is unknown again until the source speaks");
        declare_finite_list(&mut core, "radio");
        assert!(state_rx.borrow().random, "and the setting itself was never touched by any of it");
    }

    #[tokio::test]
    async fn stop_is_notified_to_the_active_source() {
        // `Command::Stop` is the only command that changes the playback state
        // without consulting the Source: without this notification, a Source
        // that keeps its own playback state (the cd) would keep it wrong.
        let (mut core, _pc, source_calls, _rx, _d) = setup();
        core.resume().await.unwrap();
        core.handle_command(Command::Stop).await.unwrap();
        assert!(source_calls.lock().unwrap().iter().any(|c| c == "radio:Stop"));
    }

    /// The `loop_track` calls the fake player received, in order.
    fn loop_calls(player: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
        player.lock().unwrap().iter().filter(|c| c.starts_with("loop_track")).cloned().collect()
    }

    /// Lands on the cd fake with its finite list declared, as a real cd
    /// plugin would on arrival, so the repeat commands are not refused.
    async fn on_the_cd(core: &mut Core<FakePlayer>) {
        core.handle_command(Command::SelectSource("cd".into())).await.unwrap();
        declare_finite_list(core, "cd");
    }

    #[tokio::test]
    async fn repeat_one_arms_the_loop_on_a_loopable_play() {
        let (mut core, player, _src, _state, _dir) = setup();
        on_the_cd(&mut core).await;
        core.handle_command(Command::SetRepeat(Repeat::One)).await.unwrap();
        assert!(loop_calls(&player).is_empty(), "the disc's own Play is not loopable");
        core.handle_command(Command::Select(9)).await.unwrap();
        assert_eq!(loop_calls(&player), vec!["loop_track true"]);
    }

    #[tokio::test]
    async fn leaving_repeat_one_disarms_the_loop_mid_track() {
        let (mut core, player, _src, _state, _dir) = setup();
        on_the_cd(&mut core).await;
        core.handle_command(Command::SetRepeat(Repeat::One)).await.unwrap();
        core.handle_command(Command::Select(9)).await.unwrap();
        core.handle_command(Command::SetRepeat(Repeat::All)).await.unwrap();
        assert_eq!(loop_calls(&player), vec!["loop_track true", "loop_track false"]);
    }

    #[tokio::test]
    async fn entering_repeat_one_arms_the_loop_mid_track() {
        // From the command, not from a Play: the track already playing must
        // loop, without waiting for the next load.
        let (mut core, player, _src, _state, _dir) = setup();
        on_the_cd(&mut core).await;
        core.handle_command(Command::Select(9)).await.unwrap();
        assert!(loop_calls(&player).is_empty());
        core.handle_command(Command::CycleRepeat).await.unwrap(); // off -> all
        assert!(loop_calls(&player).is_empty(), "repeat-all never loops a track");
        core.handle_command(Command::CycleRepeat).await.unwrap(); // all -> one
        assert_eq!(loop_calls(&player), vec!["loop_track true"]);
    }

    #[tokio::test]
    async fn switching_to_a_source_whose_play_is_not_loopable_disarms_the_loop() {
        // A live stream left under `loop-file` would replay its buffer at a
        // cut instead of being restarted.
        let (mut core, player, _src, _state, _dir) = setup();
        on_the_cd(&mut core).await;
        core.handle_command(Command::SetRepeat(Repeat::One)).await.unwrap();
        core.handle_command(Command::Select(9)).await.unwrap();
        core.handle_command(Command::SelectSource("radio".into())).await.unwrap();
        assert_eq!(loop_calls(&player), vec!["loop_track true", "loop_track false"]);
        // Armed before the load, as `apply` promises: the disarm must reach
        // the player before the radio's load does.
        let calls = player.lock().unwrap().clone();
        let disarm = calls.iter().position(|c| c == "loop_track false").expect("disarm sent");
        let load = calls.iter().position(|c| c == "play http://fip").expect("radio loaded");
        assert!(disarm < load, "the loop must be disarmed before the load: {calls:?}");
    }

    #[tokio::test]
    async fn a_remembered_repeat_one_arms_the_loop_on_the_first_loopable_play() {
        // No command after a reboot, only the persisted value.
        let (mut core, player, _src, _state, _dir) =
            setup_persisted(PersistedState { repeat: Repeat::One, ..PersistedState::default() });
        on_the_cd(&mut core).await;
        core.handle_command(Command::Select(9)).await.unwrap();
        assert_eq!(loop_calls(&player), vec!["loop_track true"]);
    }

    #[tokio::test]
    async fn the_loop_is_only_sent_when_it_changes() {
        // Dozens of tests pin the exact sequence of player calls: a loop
        // command on every Play would break them all, and say nothing.
        let (mut core, player, _src, _state, _dir) = setup();
        on_the_cd(&mut core).await;
        core.handle_command(Command::SetRepeat(Repeat::One)).await.unwrap();
        core.handle_command(Command::Select(9)).await.unwrap();
        core.handle_command(Command::Select(9)).await.unwrap();
        assert_eq!(loop_calls(&player), vec!["loop_track true"]);
    }

    #[tokio::test]
    async fn an_unanswered_loop_command_leaves_the_state_unknown() {
        // The IPC times out after 5 s although the command was written, and
        // mpv may apply it anyway. Caching the old value would then let the
        // next live stream play under `loop-file=inf`.
        let (mut core, player, _src, _state, _dir) = setup();
        on_the_cd(&mut core).await;
        core.handle_command(Command::SetRepeat(Repeat::One)).await.unwrap();
        core.player.loop_fails.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(core.handle_command(Command::Select(9)).await.is_err());
        core.player.loop_fails.store(false, std::sync::atomic::Ordering::SeqCst);
        core.handle_command(Command::SelectSource("radio".into())).await.unwrap();
        assert_eq!(loop_calls(&player), vec!["loop_track true", "loop_track false"]);
    }

    /// Stop no longer blanks the screen: the stopped track stays, **armed**,
    /// until the Source says what it keeps. A Source that never answers (5 s
    /// of timeout) leaves up exactly the title we want kept.
    ///
    /// **[MUTATION]** the Stop arm back to `self.set_identity(None)` → the
    /// title assertion fires. Its `Some` arm passing `false` → the `armed`
    /// assertion fires. `forget_position()` removed from the arm → the anchor
    /// assertion fires (the anchor is otherwise only dropped by an identity
    /// change, which a same-identity arming is not).
    #[tokio::test]
    async fn stop_keeps_the_title_armed_until_the_source_answers() {
        let id = serde_json::json!({"url": "one"});
        let (core, np_rx, _d) = stopped_after_a_titled_track(&id).await;
        let state = core.player_state();
        assert_eq!(state.track.title.as_deref(), Some("T"), "the stopped track must stay on screen");
        assert_eq!(state.playback, Playback::Stopped);
        assert_eq!(state.position_s, None);
        assert!(core.position_anchor.is_none(), "a position of the stopped playback must not resume under a new one");
        let np = np_rx.borrow().clone();
        assert_eq!(np.identity, Some(id));
        assert!(np.armed, "the plugins must learn the track is armed, not playing");
    }

    /// The default SDK `stop()` (`plays_nothing()`) — every third-party
    /// source, and any of ours that keeps nothing: the screen clears exactly
    /// as it did before the armed state existed.
    ///
    /// **[MUTATION]** the `None` arm of `handle_source_update`'s match calling
    /// `arm` with the current identity → the title assertion fires.
    #[tokio::test]
    async fn stop_with_a_source_that_does_not_arm_clears_the_screen() {
        let id = serde_json::json!({"url": "one"});
        let (mut core, np_rx, _d) = stopped_after_a_titled_track(&id).await;
        assert_eq!(core.player_state().preset, Some(2), "armed, the selection still designates the track");
        core.handle_source_update(
            "radio",
            SourceUpdate { identity: Some(IdentityUpdate::Nothing), ..Default::default() },
        );
        let state = core.player_state();
        assert_eq!(state.track.title, None, "a source that keeps nothing must clear the screen");
        assert_eq!(state.preset, None);
        let np = np_rx.borrow().clone();
        assert_eq!(np.identity, None);
        assert!(!np.armed);
    }

    /// A Source that cannot be reached on Stop (timed out, dead) will never
    /// confirm the arm: the screen clears instead of promising a track Play
    /// may not start. A Source that answers keeps it — that half is
    /// `stop_keeps_the_title_armed_until_the_source_answers`.
    ///
    /// **[MUTATION]** the `set_identity(None)` removed from the `Err` branch
    /// of the Stop arm → the title assertion fires.
    #[tokio::test]
    async fn stop_with_an_unreachable_source_clears_the_screen() {
        let id = serde_json::json!({"path": "/music/a.flac"});
        let (mut core, np_rx, _state_rx, _d) = setup_metadata(vec!["p".into()]);
        // "broken" is the fake's reserved name for a source whose every
        // request fails, as `SourceClient::request` does after its timeout.
        core.sources.insert(
            "broken".into(),
            Arc::new(FakeSource { name: "broken", calls: Arc::new(Mutex::new(Vec::new())), ..Default::default() }),
        );
        core.active_source = "broken".into();
        core.apply(SourceAction::play("/music/a.flac").finite()).await.unwrap();
        core.handle_source_update("broken", plays(id.clone()));
        core.handle_enrichment("p", enrichment(id, "A", "T"));
        assert_eq!(core.player_state().track.title.as_deref(), Some("T"), "otherwise the clearing proves nothing");
        core.handle_command(Command::Stop).await.unwrap();
        assert_eq!(core.player_state().track.title, None, "nobody will confirm the arm");
        let np = np_rx.borrow().clone();
        assert_eq!(np.identity, None);
        assert!(!np.armed);
    }

    fn overlay_text(core: &Core<FakePlayer>) -> Option<String> {
        match core.player_state().overlay {
            Some(Overlay::Message { text, .. }) => Some(text),
            _ => None,
        }
    }

    #[tokio::test]
    async fn toggle_input_lock_flips_and_publishes() {
        let (mut core, _pc, _sc, rx, _d) = setup();
        core.handle_command(Command::ToggleInputLock).await.unwrap();
        assert!(rx.borrow().input_locked);
        assert!(core.player_state().input_locked);
        assert_eq!(overlay_text(&core).as_deref(), Some("LOCKED"));

        core.handle_command(Command::ToggleInputLock).await.unwrap();
        assert!(!rx.borrow().input_locked);
        assert_eq!(overlay_text(&core).as_deref(), Some("UNLOCKED"));
    }

    #[tokio::test]
    async fn set_input_lock_is_absolute() {
        let (mut core, _pc, _sc, rx, _d) = setup();
        core.handle_command(Command::SetInputLock(true)).await.unwrap();
        core.handle_command(Command::SetInputLock(true)).await.unwrap();
        assert!(rx.borrow().input_locked, "a second Set(true) must not flip it back, as a toggle would");
        core.handle_command(Command::SetInputLock(false)).await.unwrap();
        assert!(!rx.borrow().input_locked);
    }

    #[tokio::test]
    async fn the_lock_toggles_in_standby() {
        let (mut core, _pc, _sc, rx, _d) = setup();
        core.start_in_standby().await.unwrap();
        assert!(core.player_state().standby, "otherwise the test proves nothing");
        core.handle_command(Command::ToggleInputLock).await.unwrap();
        assert!(rx.borrow().input_locked, "a remote must be lockable while the device sleeps");
        assert!(core.player_state().standby, "locking must not wake the device");
        core.handle_command(Command::SetInputLock(false)).await.unwrap();
        assert!(!rx.borrow().input_locked, "and unlockable too, or it could never be freed");
        core.handle_command(Command::SetInputLock(true)).await.unwrap();
        assert!(rx.borrow().input_locked, "Set(true) passes the standby gate as well as Set(false)");
    }

    #[tokio::test]
    async fn the_core_applies_commands_whatever_the_lock() {
        // The lock is honoured by the input plugins that opted in, never by
        // the core: mpd is not locked, and the page is never locked. What
        // reaches `handle_input` is applied, locked or not.
        let (mut core, _pc, _sc, _rx, _d) = setup_persisted(PersistedState { volume: 40, ..Default::default() });
        core.handle_command(Command::SetInputLock(true)).await.unwrap();
        core.handle_input(InputMessage::from(Command::VolumeUp)).await.unwrap();
        assert_eq!(core.player_state().volume, 45);
        assert!(core.player_state().input_locked, "and the lock is still on");
    }

    #[tokio::test]
    async fn the_lock_survives_the_restart_an_update_provokes() {
        let (mut core, _pc, _sc, _rx, d) = setup();
        core.handle_command(Command::SetInputLock(true)).await.unwrap();
        let path = d.path().join("state.json");
        assert!(crate::state::load(&path).input_locked, "written on the change itself");
        let now = crate::update::now_unix_s();
        let (mut reborn, _pc, _sc, rx, d2) = setup_persisted(crate::state::load(&path));
        reborn
            .startup(crate::update::StartupOverride::Previous { since_unix_s: now - 5 }, now)
            .await
            .unwrap();
        assert!(reborn.player_state().input_locked, "an update restart keeps the lock");
        assert!(rx.borrow().input_locked, "and publishes it, for the relay to tell the input plugins");
        assert_eq!(overlay_text(&reborn), None, "restored silently: nothing was toggled");
        assert!(crate::state::load(&d2.path().join("state.json")).input_locked, "and still on disk");
    }

    #[tokio::test]
    async fn the_lock_is_forgotten_by_any_other_restart_and_the_file_with_it() {
        let (mut core, _pc, _sc, _rx, d) = setup();
        core.handle_command(Command::SetInputLock(true)).await.unwrap();
        let path = d.path().join("state.json");
        let now = crate::update::now_unix_s();
        let (mut reborn, _pc, _sc, rx, d2) = setup_persisted(crate::state::load(&path));
        reborn.startup(crate::update::StartupOverride::AsConfigured, now).await.unwrap();
        assert!(!reborn.player_state().input_locked, "a power cut or a manual restart unlocks");
        assert!(!rx.borrow().input_locked);
        // A later update restart must not resurrect the old lock.
        let left = crate::state::load(&d2.path().join("state.json"));
        assert!(!left.input_locked, "the file no longer holds the lock");
        let (mut again, _pc, _sc, _rx, _d3) = setup_persisted(left);
        again
            .startup(crate::update::StartupOverride::Previous { since_unix_s: now - 5 }, now)
            .await
            .unwrap();
        assert!(!again.player_state().input_locked);
    }

    /// What a lock chime leaves in the player's calls (`lock_sound.rs`):
    /// played aside when idle, mixed into `af` while playing.
    fn chime_calls(calls: &Mutex<Vec<String>>) -> Vec<String> {
        calls.lock().unwrap().iter().filter(|c| c.starts_with("aside ") || c.starts_with("af")).cloned().collect()
    }

    #[tokio::test]
    async fn a_refused_key_says_locked_without_a_chime_or_a_change() {
        let (mut core, pc, _sc, rx, d) = setup();
        core.handle_command(Command::SetInputLock(true)).await.unwrap();
        assert!(!chime_calls(&pc).is_empty(), "otherwise the silence below proves nothing");
        core.overlay = None;
        pc.lock().unwrap().clear();
        let path = d.path().join("state.json");
        std::fs::remove_file(&path).unwrap();

        core.handle_command(Command::InputLockRefused).await.unwrap();

        assert_eq!(overlay_text(&core).as_deref(), Some("LOCKED"));
        assert_eq!(chime_calls(&pc), Vec::<String>::new(), "a refused key never chimes");
        assert!(core.lock_sound_deadline().is_none());
        assert!(rx.borrow().input_locked, "still locked");
        assert!(rx.borrow().overlay.is_some(), "and published");
        assert!(!path.exists(), "nothing changed, nothing written");
    }

    #[tokio::test]
    async fn a_refused_key_never_locks_an_unlocked_device() {
        // A refusal that crosses an unlock (sent by the plugin before the new
        // value reached it) must neither relock nor claim LOCKED.
        let (mut core, pc, _sc, rx, _d) = setup();
        core.handle_command(Command::InputLockRefused).await.unwrap();
        assert!(!rx.borrow().input_locked);
        assert_eq!(overlay_text(&core), None);
        assert_eq!(chime_calls(&pc), Vec::<String>::new());
    }

    #[tokio::test]
    async fn a_refused_key_answers_in_standby() {
        let (mut core, pc, _sc, rx, _d) = setup();
        core.start_in_standby().await.unwrap();
        core.handle_command(Command::SetInputLock(true)).await.unwrap();
        core.overlay = None;
        pc.lock().unwrap().clear();
        core.handle_command(Command::InputLockRefused).await.unwrap();
        assert_eq!(overlay_text(&core).as_deref(), Some("LOCKED"), "the console still answers in standby");
        assert!(rx.borrow().standby, "without waking the device");
        assert_eq!(chime_calls(&pc), Vec::<String>::new());
    }

    #[tokio::test]
    async fn the_lock_overlay_speaks_the_device_language() {
        let (mut core, _pc, _sc, _rx, _d) = setup();
        {
            let mut registry = core.registry.write().await;
            let mut layers = ritornello_i18n::ModuleLayers::new("core");
            layers.insert("en", ritornello_i18n::Layer::parse(crate::i18n::EN).unwrap());
            layers.insert("fr", ritornello_i18n::Layer::parse(&fr_pack()).unwrap());
            registry.insert_announced("core", layers);
        }
        core.set_locale("fr".into()).await.unwrap();
        core.handle_command(Command::SetInputLock(true)).await.unwrap();
        assert_eq!(overlay_text(&core).as_deref(), Some("VERROUILLÉ"));
        core.handle_command(Command::SetInputLock(false)).await.unwrap();
        assert_eq!(overlay_text(&core).as_deref(), Some("DÉVERROUILLÉ"));
    }
}
