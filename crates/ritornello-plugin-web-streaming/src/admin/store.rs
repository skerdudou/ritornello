//! The one place the table of presets changes.
//!
//! Every edit the page makes (remove, move, rename, and the ones that add) goes
//! through [`Store::change`]: it clones the table, lets the edit act on the
//! clone, renumbers by position, validates, writes, and only then swaps the
//! memory. A refused edit or a failed write changes nothing and tells nobody.
//!
//! The source half writes one thing, through the same lock, write and tick:
//! the count a refresh of a playlist read ([`Store::set_playlist_count`]).
//! There is no second writer of `entries.toml`.

use super::probe::ProbeState;
use super::{keyed, keyed_with, SAVE_DEADLINE};
use ritornello_plugin_web_streaming::entries::{Entries, Entry, ListCache, ValidationError};
use ritornello_plugin_web_streaming::link::parse_link;
use ritornello_plugin_web_streaming::targets;
use ritornello_plugin_web_streaming::ytdlp::{Kind, Video};
use ritornello_proto::Text;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{OwnedMutexGuard, RwLock as AsyncRwLock};

pub(crate) struct Store {
    data: PathBuf,
    entries: Arc<AsyncRwLock<Entries>>,
    /// Ticks after each successful change: the source half announces the new
    /// table to the core.
    saved: tokio::sync::watch::Sender<()>,
    /// Serialises the changes. The write lock of `entries` is NOT held while
    /// an edit runs and the files are written (the source half and `get_data`
    /// read it): it is taken for the swap only. Owned, so a write that
    /// outlived its deadline keeps it until it really ends (see [`Store::change`]).
    pub(super) edit: Arc<tokio::sync::Mutex<()>>,
    /// What one change may take, the wait for the lock included:
    /// [`SAVE_DEADLINE`], shorter in the tests.
    pub(super) deadline: Duration,
    /// Runs on the blocking thread before the files are written: a test holds
    /// a write there so that it outlives its deadline. Always `None` outside
    /// the tests. Not gated by `#[cfg(test)]`: the core's data-directory guard
    /// cannot delimit a gated struct field or struct-literal field (they end
    /// with a comma), and refuses what it cannot delimit.
    pub(super) before_write: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Store {
    pub fn new(data: PathBuf, entries: Arc<AsyncRwLock<Entries>>, saved: tokio::sync::watch::Sender<()>) -> Self {
        Self {
            data,
            entries,
            saved,
            edit: Arc::new(tokio::sync::Mutex::new(())),
            deadline: SAVE_DEADLINE,
            before_write: None,
        }
    }

    /// Applies `f` to a copy of the table, renumbers it by position (sorted by
    /// the current preset number first, then `preset = index + 1`), validates
    /// it, writes the cache of the playlists just probed and `entries.toml`,
    /// then swaps the table in memory, forgets the cached lists and ticks
    /// `saved`. `f` runs under the edit lock: what it judges (a stale preset)
    /// cannot move before it is applied.
    ///
    /// **One deadline covers the wait for the lock and the write**
    /// ([`SAVE_DEADLINE`]): a change queued behind a slow one (the probe
    /// worker's, in the background) fails with `save_failed` instead of adding
    /// its own wait to it. The lock goes into the blocking write and comes
    /// back out of it: a write that outlived the deadline keeps it until it
    /// really ends, so no later change writes before it and is then
    /// overwritten by it.
    ///
    /// A refused `f` or a failed write: nothing changes, nothing ticks.
    pub async fn change<F>(&self, probe: &Mutex<ProbeState>, f: F) -> Result<(), Text>
    where
        F: FnOnce(&mut Vec<Entry>) -> Result<(), Text> + Send,
    {
        let started = Instant::now();
        let editing = self.lock(started).await?;
        let mut rows = self.entries.read().await.entry.clone();
        rows.sort_by_key(|e| e.preset);
        f(&mut rows)?;
        for (index, row) in rows.iter_mut().enumerate() {
            row.preset = u8::try_from(index + 1).unwrap_or(u8::MAX);
        }
        let table = Entries { entry: rows };
        table.validate().map_err(|e| match e {
            // Positions only run past 255 (saturated): one preset too many.
            ValidationError::PresetOutOfRange { .. } => keyed("too_many_entries"),
            ValidationError::DuplicatePreset { preset } => keyed_with("duplicate_preset", "preset", preset),
        })?;
        for e in &table.entry {
            // A YouTube link must name what the preset says; another site's
            // link names whatever its probe found, so it fits either kind.
            let fits = parse_link(&e.url).ok().is_some_and(|l| match e.kind {
                Kind::Video => l.watch_url().is_some(),
                Kind::Playlist => l.cache_key().is_some(),
            });
            if !fits {
                return Err(keyed("bad_entry"));
            }
        }
        // The playlists the operator just probed are cached by this very
        // change: the first `select` of a new playlist never meets an empty
        // cache (which would refuse it, and refresh in the background).
        let probed = probe.lock().unwrap_or_else(|p| p.into_inner()).lists_for(&table);
        // Kept until the memory is swapped: a change that read the table
        // before the swap would write over this one.
        let _editing = self.write(editing, started, &table, probed).await?;
        // Stored now: their copy in memory is not needed any more.
        probe.lock().unwrap_or_else(|p| p.into_inner()).forget_lists_of(&table);
        self.swap(table).await;
        Ok(())
    }

    /// A refresh of the playlist cached under `key` read `count` playable
    /// videos: every playlist row of that list takes that many numbers, and
    /// the rows after it move (the ranges are live). The same lock, write and
    /// tick as [`Store::change`], but the ranks do not move and no probe is
    /// involved. Written and ticked **only when a count changed**: a refresh
    /// runs at each play of a list, and an unchanged one must not rewrite the
    /// file nor make the source announce the table again.
    ///
    /// `Ok(true)` when the table changed, `Ok(false)` when nothing did.
    pub async fn set_playlist_count(&self, key: &str, count: u32) -> Result<bool, Text> {
        let started = Instant::now();
        let editing = self.lock(started).await?;
        let mut table = self.entries.read().await.clone();
        let mut changed = false;
        for row in table.entry.iter_mut().filter(|e| e.kind == Kind::Playlist) {
            let same_list = parse_link(&row.url).ok().and_then(|l| l.cache_key()).is_some_and(|k| k == key);
            if same_list && row.count != Some(count) {
                row.count = Some(count);
                changed = true;
            }
        }
        if !changed {
            return Ok(false);
        }
        let _editing = self.write(editing, started, &table, HashMap::new()).await?;
        self.swap(table).await;
        Ok(true)
    }

    /// Ticks the table to the source without changing it: a refresh read
    /// other videos in the same count, so the names per number moved while
    /// nothing in `entries.toml` did.
    pub fn announce(&self) {
        self.saved.send_replace(());
    }
    /// Takes the edit lock within what is left of the deadline.
    async fn lock(&self, started: Instant) -> Result<OwnedMutexGuard<()>, Text> {
        let left = self.deadline.saturating_sub(started.elapsed());
        match tokio::time::timeout(left, self.edit.clone().lock_owned()).await {
            Ok(editing) => Ok(editing),
            Err(_) => {
                // An earlier write still runs (or is stuck): this one fails
                // cleanly rather than queueing past the route's ceiling.
                tracing::warn!("entries not saved: an earlier change still writes them");
                Err(keyed("save_failed"))
            }
        }
    }

    /// Writes the caches of `probed` and `table` as `entries.toml`, on a
    /// blocking thread, within what is left of the deadline. The lock goes
    /// into the write and comes back out of it: a write that outlived the
    /// deadline keeps it until it really ends.
    async fn write(
        &self,
        editing: OwnedMutexGuard<()>,
        started: Instant,
        table: &Entries,
        probed: HashMap<String, Vec<Video>>,
    ) -> Result<OwnedMutexGuard<()>, Text> {
        let (data, path) = (self.data.clone(), self.data.join("entries.toml"));
        let to_write = table.clone();
        let before_write = self.before_write.clone();
        let left = self.deadline.saturating_sub(started.elapsed());
        let written = targets::blocking(left, move || {
            // Held on the blocking thread: dropped when this write ends, even
            // one the deadline gave up on; handed back when it succeeds.
            let editing = editing;
            if let Some(hook) = before_write {
                hook();
            }
            let cache = ListCache::new(&data);
            for (key, videos) in &probed {
                if let Err(e) = cache.store(key, videos) {
                    // The select then refreshes the cache by itself.
                    tracing::warn!("playlist {key} not cached: {e:#}");
                }
            }
            to_write.save(&path).map_err(|e| std::io::Error::other(format!("{e:#}")))?;
            Ok(editing)
        })
        .await;
        written.map_err(|e| {
            // The path and the cause stay in the log, not on the page.
            tracing::warn!("entries not saved: {e}");
            keyed("save_failed")
        })
    }

    /// The memory takes the table just written, and the source half is told.
    async fn swap(&self, table: Entries) {
        *self.entries.write().await = table;
        // On every successful change, as the radio does: the core's own merge
        // drops what did not change.
        self.saved.send_replace(());
    }

    /// The addresses the table holds now.
    pub async fn urls(&self) -> HashSet<String> {
        self.entries.read().await.entry.iter().map(|e| e.url.clone()).collect()
    }
}

/// The row a page names by its number and its address, or `stale`: the table
/// changed since the page drew it.
pub(super) fn find(rows: &[Entry], preset: u8, url: &str) -> Result<usize, Text> {
    rows.iter().position(|e| e.preset == preset && e.url == url).ok_or_else(|| keyed("stale"))
}
