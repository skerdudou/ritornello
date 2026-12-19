//! The source half: numbered videos and playlists, played through mpv's ytdl
//! hook.
//!
//! Shape copied from the radio (an armed number, a `playing` state, a table
//! shared with the admin half), adapted to what a video and a playlist need.
//!
//! **The numbers the core sees are derived** (`numbering::layout`): a row's
//! `preset` is only its rank, a video row takes one number and a playlist
//! row a **range**, one number per playable video as last read. Every number
//! behaves as a track of its own: selected, it starts that very video; the
//! screen names the video and its number; next/prev move one number.
//!
//! - A **video** number plays its `watch` URL (YouTube) or its link (any
//!   other site); mpv asks the tool (the path is handed along in the `Play`)
//!   to resolve it.
//! - A **playlist** number writes the cached, *playable* videos (available,
//!   with an address: `ytdlp::Video::play_url`, a YouTube id rebuilt into its
//!   `watch` URL, another site's address judged like an operator's link) to
//!   `playlist.m3u`, one address per line, and plays that **starting at the
//!   number's video**. An entry without an address is left out before
//!   anything is written, so the m3u and the list kept in memory are the
//!   same. mpv walks its own list: next/prev inside the range are
//!   `PlayerNext` / `PlayerPrev`, at its first or last video they play the
//!   number before or after it (another row), and where mpv lands comes back
//!   through `player_track(i)`, which declares that video's number. `i` is
//!   an index into the m3u, which is why the playing list is kept in memory
//!   exactly as written: a refresh of the cache never moves it.
//! - A list longer than its range (cut at the ceiling of 255 so that every
//!   later row keeps a number) is written whole: a video past the cut plays,
//!   and declares the last number of the range.
//! - A playlist's cache is refreshed in a background task (one at a time per
//!   playlist); it never delays the select, and a failed refresh keeps the
//!   old cache. **The ranges are live**: a successful refresh writes the
//!   count of playable videos it read through the admin half's store (its
//!   lock, write and tick), only when it changed; the list's range then
//!   grows or shrinks, the rows after it move, and the tick makes
//!   `after_save` declare the new number of what plays, found by its
//!   identity in the list as last read. mpv's m3u does not change: a video
//!   it moves to is numbered by its place in the fresh list too.
//! - A number that cannot play (past the last one, not cached, past what the
//!   list now holds, bad link...) is refused without moving anything, and
//!   next/prev step over it.
//! - **The cover** of each video that starts (a preset, or mpv's move in its
//!   list) is the site's thumbnail, the one a download takes, fetched by the
//!   plugin through the download's own guard and handed to the core as a
//!   file (`playcover.rs` says why never as an address). It is looked for in
//!   the background and announced by a notification, only if that video still
//!   plays when it arrives.

use anyhow::Result;
use ritornello_plugin_sdk::{Notification, SourceOutcome, SourcePlugin};
use crate::admin::store::Store;
use ritornello_plugin_web_streaming::download::CoverFetch;
use ritornello_plugin_web_streaming::entries::{write_atomically, Entries, ListCache};
use ritornello_plugin_web_streaming::entries::Entry;
use ritornello_plugin_web_streaming::link::{parse_link, Link};
use ritornello_plugin_web_streaming::numbering::{self, Layout};
use ritornello_plugin_web_streaming::playcover::CoverCache;
use ritornello_plugin_web_streaming::playfail::PlaybackFailure;
use ritornello_plugin_web_streaming::state;
use ritornello_plugin_web_streaming::ytdlp::{playable_count, Kind, Video, Ytdlp};
use ritornello_proto::{CoverRef, Preset, SourceAction, Text};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, RwLock as AsyncRwLock};

/// How long a background refresh may take before the tool is killed: one
/// probe's, the JavaScript fallback included.
const REFRESH_DEADLINE: Duration = ritornello_plugin_web_streaming::ytdlp::PROBE_DEADLINE;

fn keyed(key: &str) -> Text {
    Text::Keyed { key: key.into(), params: HashMap::new() }
}

/// A video's title as the status line. A key with a parameter rather than
/// `Text::Verbatim`, which nothing outside the files plugin may produce: the
/// catalogue's `video_title` is just `{title}`.
fn video_title(title: &str) -> Text {
    Text::Keyed { key: "video_title".into(), params: HashMap::from([("title".to_string(), title.to_string())]) }
}

/// The status line of the video at index `i` of a list: its
/// `Video::display_title`, or "track {n}" when it has none to show.
fn list_title(v: &Video, i: usize) -> Text {
    match v.display_title() {
        Some(title) => video_title(&title),
        None => Text::Keyed {
            key: "untitled_track".into(),
            params: HashMap::from([("n".to_string(), (i + 1).to_string())]),
        },
    }
}

/// What mpv is handed for an address: always `ytdl://<address>`.
///
/// Measured on mpv 0.37 (task 13, fix round 1): a plain `http(s)://` address
/// is opened by mpv itself **before** its ytdl hook runs (a listener on
/// 127.0.0.1 saw mpv's GET), so a host name of the local network
/// (`router.lan`) would be reached outside the wrapper's guard; a
/// `ytdl://` one is handed to the hook (the wrapper received the full
/// address) and mpv opened nothing itself, as a line of an m3u read by
/// `loadlist` too. One rule for every site, YouTube included: its address
/// gains nothing from being opened by mpv first.
fn for_mpv(url: &str) -> String {
    format!("ytdl://{url}")
}

/// Now, on the clock the wrapper writes a failure's time with (`time.time()`).
fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// The identity of a video: opaque to the core, what a `metadata` plugin
/// recognises it by.
fn video_identity(id: &str) -> serde_json::Value {
    serde_json::json!({ "kind": "video", "id": id })
}

/// What a list can play (`Video::playable`, what `ytdlp::playable_count`
/// counts).
fn playable(videos: Vec<Video>) -> Vec<Video> {
    videos.into_iter().filter(Video::playable).collect()
}

/// A video preset's identity and address. YouTube's both come from the link;
/// another site's address is the link, and its identity what the probe said
/// (`extractor:id`), or the link itself for an entry saved without one.
fn single(entry: &Entry, link: &Link) -> Option<(String, String)> {
    let url = link.watch_url()?;
    let identity = match link {
        Link::Web { url } => entry.identity.clone().unwrap_or_else(|| url.clone()),
        _ => link.watch_id()?.to_string(),
    };
    Some((identity, url))
}

/// A playlist preset's cache key and address.
fn list_of(link: &Link) -> Option<(String, String)> {
    Some((link.cache_key()?, link.list_url()?))
}

/// The playable videos of a playlist row as cached, `None` when not cached.
fn cached_playable(data: &Path, entry: &Entry) -> Option<Vec<Video>> {
    let key = parse_link(&entry.url).ok()?.cache_key()?;
    Some(playable(ListCache::new(data).load(&key)?))
}

/// Where the video `identity` sits in the playable list of the playlist row
/// known by `key`, as last read: what its number is counted from once a
/// refresh moved it (the m3u mpv plays was written from an older read).
/// `None` when no list can be read; `Some(None)` when the list as last read
/// no longer holds that video: it has no number. A video listed twice takes
/// its first place.
fn offset_in_cache(data: &Path, key: &EntryKey, identity: &str) -> Option<Option<usize>> {
    let cache_key = parse_link(&key.0).ok()?.cache_key()?;
    Some(playable(ListCache::new(data).load(&cache_key)?).iter().position(|v| v.identity() == identity))
}

/// The name of the video at `offset` of the list titled `title`: its own
/// (`Video::display_title`), else the list's title and its position.
fn list_video_name(title: &str, video: Option<&Video>, offset: usize) -> String {
    video.and_then(Video::display_title).unwrap_or_else(|| format!("{title} {}", offset + 1))
}

/// The number the `offset`th video of a range starting at `first`, `len`
/// long, declares: its own, or the last of the range for a video past the
/// ceiling's cut.
fn declared(first: u8, len: u8, offset: usize) -> u8 {
    first + offset.min(len.saturating_sub(1) as usize) as u8
}

/// Number `n` as a row and, in a playlist, the video at its offset (when the
/// list is cached): what a save that reorders the table is followed by.
fn followed_at(data: &Path, entries: &Entries, layout: &Layout, n: u8) -> Option<Followed> {
    let (i, offset) = layout.locate(n)?;
    let entry = &entries.entry[i];
    let video = match entry.kind {
        Kind::Video => None,
        Kind::Playlist => cached_playable(data, entry).and_then(|v| v.get(offset).map(Video::identity)),
    };
    Some(Followed { key: key_of(entry), video })
}

/// What plays right now.
struct Playing {
    /// The videos written to the m3u, in order: mpv's index into them.
    /// `None` for a single video.
    list: Option<Vec<Video>>,
    /// When the address mpv is resolving now was handed over (the `Play`,
    /// then each move of mpv in its list): a failure the wrapper recorded
    /// after this is this playback's.
    since: f64,
    /// The row that plays.
    key: EntryKey,
    /// Its title, for a list video that has no name of its own.
    title: String,
    /// mpv's index in `list` (0 for a single video).
    at: usize,
    /// The row's range, as `numbering` laid it out: the number declared is
    /// `declared(first, len, at)`.
    first: u8,
    len: u8,
}

/// Why a preset cannot play, and whether looking again at its playlist could
/// change that.
struct Refused {
    key: &'static str,
    /// The playlist whose cache is worth refreshing: its key and address.
    refresh: Option<(String, String)>,
    /// Set when only this number is refused, being past the videos its list
    /// holds now (fewer than the count it was laid out with): how many it
    /// holds. Any other refusal holds for every number of the row.
    holds: Option<usize>,
}

impl Refused {
    fn plain(key: &'static str) -> Self {
        Self { key, refresh: None, holds: None }
    }
}

/// What a row is known by across a save of the table, which may give it
/// other numbers: its saved link and kind (the numbers are positions).
type EntryKey = (String, Kind);

fn key_of(entry: &Entry) -> EntryKey {
    (entry.url.clone(), entry.kind)
}

/// What the number played or armed stands for, followed across a save.
#[derive(Debug, Clone)]
struct Followed {
    key: EntryKey,
    /// In a list, the identity of the video (`Video::identity`).
    video: Option<String>,
}

/// A number that can play, with everything needed to start it.
enum Plan {
    Video {
        title: String,
        identity: String,
        url: String,
        bin: String,
        key: EntryKey,
    },
    List {
        title: String,
        list: (String, String),
        videos: Vec<Video>,
        /// The index in `videos` of the number's video.
        start: usize,
        first: u8,
        len: u8,
        m3u: String,
        bin: String,
        key: EntryKey,
    },
}

type InFlight = Arc<Mutex<HashSet<String>>>;

pub struct WebStreamingSource {
    data: PathBuf,
    entries: Arc<AsyncRwLock<Entries>>,
    tool: Ytdlp,
    /// The core number: armed while stopped, playing otherwise.
    preset: u8,
    /// What `preset` stood for when it was played or armed: what a save that
    /// reorders the table is followed by (`poll_notification`).
    followed: Option<Followed>,
    playing: Option<Playing>,
    /// The playlists being refreshed right now: a second refresh of the same
    /// one is not started.
    refreshing: InFlight,
    /// Where a refresh writes the count it read (`Store::set_playlist_count`:
    /// the admin half's lock, write and tick). `None` only in tests that have
    /// no admin half: the refresh then only replaces the cache.
    store: Option<Arc<Store>>,
    /// Ticks after the admin half saved the table. `None` only in tests that
    /// have no admin half: `poll_notification` then waits forever, since
    /// `None` returned from it is terminal for the SDK.
    saved_rx: Option<tokio::sync::watch::Receiver<()>>,
    /// The pictures of the videos played, on disk.
    covers: Arc<CoverCache>,
    /// How a picture is fetched: the download's own (`Limits::fetch_cover`),
    /// replaced in tests.
    fetch: CoverFetch,
    /// The identity of the video playing now: a cover found for another one
    /// (mpv moved on, or Stop) is not announced.
    current: Option<String>,
    /// The videos whose cover is being looked for: one search at a time each.
    covering: InFlight,
    /// The covers found, from their background search to `poll_notification`.
    cover_tx: mpsc::UnboundedSender<(String, PathBuf)>,
    cover_rx: mpsc::UnboundedReceiver<(String, PathBuf)>,
    /// The `plan` calls made, each a read of a list's cache: what a test
    /// bounds a walk over a refused range by. Counted outside the tests too
    /// (one relaxed increment): the core's data-directory guard cannot
    /// delimit a gated struct field or struct-literal field (they end with a
    /// comma), and refuses what it cannot delimit.
    plans: std::sync::atomic::AtomicUsize,
}

/// What `poll_notification` woke up for.
enum Wake {
    Cover(String, PathBuf),
    Saved,
    SaverGone,
}

impl WebStreamingSource {
    pub fn new(
        data: PathBuf,
        entries: Arc<AsyncRwLock<Entries>>,
        saved_rx: Option<tokio::sync::watch::Receiver<()>>,
    ) -> Self {
        let tool = Ytdlp::new(&data);
        let preset = state::load(&data).unwrap_or(1);
        // Built before anything else can hold the lock; a contended one only
        // leaves the armed preset unfollowed until it is played or armed.
        let followed = entries.try_read().ok().and_then(|e| followed_at(&data, &e, &numbering::layout(&e), preset));
        let covers = Arc::new(CoverCache::new(&data));
        let (cover_tx, cover_rx) = mpsc::unbounded_channel();
        // Under test, nothing reaches the network unless a test says what a
        // fetch answers: a fake tool answering a capture would otherwise
        // send its real thumbnail address out.
        #[cfg(not(test))]
        let fetch = ritornello_plugin_web_streaming::download::Limits::default().fetch_cover;
        #[cfg(test)]
        let fetch: CoverFetch = Arc::new(|_| Box::pin(async { None }));
        Self {
            data,
            entries,
            tool,
            preset,
            followed,
            playing: None,
            refreshing: InFlight::default(),
            store: None,
            saved_rx,
            covers,
            fetch,
            current: None,
            covering: InFlight::default(),
            cover_tx,
            cover_rx,
            plans: Default::default(),
        }
    }

    /// Wires the admin half's store: each refresh of a list then writes the
    /// count it read, and the ranges follow the list.
    pub(crate) fn with_store(mut self, store: Arc<Store>) -> Self {
        self.store = Some(store);
        self
    }

    /// The video `identity` starts playing: its cover is looked for in the
    /// background — on disk, else at `known` (its thumbnail in the cached
    /// list), else by probing its page `page` — and arrives through
    /// `poll_notification`. Never delays what plays.
    ///
    /// Only a single video is probed (`page`): a list's videos have their
    /// thumbnail in the cached list or none, since running the tool again at
    /// each track, beside mpv's own, would load a Pi for a picture.
    fn look_for_cover(&mut self, identity: String, known: Option<String>, page: Option<String>) {
        self.current = Some(identity.clone());
        let (covers, fetch, tx, data) = (self.covers.clone(), self.fetch.clone(), self.cover_tx.clone(), self.data.clone());
        spawn_single_flight(&self.covering, &identity.clone(), async move {
            let lookup = || async move {
                let page = page?;
                match Ytdlp::new(&data).probe(&page, REFRESH_DEADLINE).await {
                    Ok(p) => p.thumbnail_jpg,
                    Err(e) => {
                        tracing::info!("no cover for {page}: {e:?}");
                        None
                    }
                }
            };
            if let Some(path) = covers.fill(&identity, known, lookup, &fetch).await {
                let _ = tx.send((identity, path));
            }
        });
    }

    /// After the admin half saved the table: see `poll_notification`.
    async fn after_save(&mut self) -> Notification {
        let snapshot = self.entries.read().await.clone();
        let layout = numbering::layout(&snapshot);
        let mut notice =
            Notification::new().preset_count(layout.last_number()).presets(self.presets_of(&snapshot, &layout));
        let Some(followed) = self.followed.clone() else {
            // Nothing was played or armed from the table: nothing to set
            // straight.
            return notice;
        };
        match snapshot.entry.iter().position(|e| key_of(e) == followed.key) {
            Some(i) => {
                let entry = &snapshot.entry[i];
                let span = *layout.span(i).expect("every row is laid out");
                // Where in the row: the followed video's place in the list as
                // last read (a refresh may have moved it: the ranges are
                // live). A video that plays and that list no longer holds
                // has no number: it keeps playing and none is declared, as
                // for a row gone while playing, rather than one naming
                // another video; its own name is declared, since the core
                // keeps a name left undeclared, and it would be the previous
                // video's. With no list readable, mpv's place in the list
                // that plays; armed and not found, the row's first video.
                let here = self.playing.as_ref().filter(|p| p.key == followed.key);
                let mut dropped = None;
                let place = match entry.kind {
                    Kind::Video => Some((0, entry.title.clone())),
                    Kind::Playlist => {
                        let videos = cached_playable(&self.data, entry);
                        let found = videos.as_ref().map(|videos| {
                            followed.video.as_ref().and_then(|id| videos.iter().position(|v| &v.identity() == id))
                        });
                        let videos = videos.unwrap_or_default();
                        match (found, here) {
                            (Some(Some(o)), _) => Some((o, list_video_name(&entry.title, videos.get(o), o))),
                            (Some(None), Some(Playing { list, at, .. })) => {
                                let list = list.as_deref().unwrap_or_default();
                                dropped = Some(list_video_name(&entry.title, list.get(*at), *at));
                                None
                            }
                            (None, Some(Playing { list: Some(list), at, .. })) => {
                                Some((*at, list_video_name(&entry.title, list.get(*at), *at)))
                            }
                            (_, _) => Some((0, list_video_name(&entry.title, videos.first(), 0))),
                        }
                    }
                };
                if let Some(p) = self.playing.as_mut().filter(|p| p.key == followed.key) {
                    (p.first, p.len, p.title) = (span.first, span.len, entry.title.clone());
                }
                match (place, dropped) {
                    (Some((offset, name)), _) => {
                        let n = declared(span.first, span.len, offset);
                        self.set_preset(n);
                        notice = notice.preset(n).preset_name(name);
                    }
                    (None, Some(name)) => notice = notice.preset_name(name),
                    (None, None) => {}
                }
            }
            None if self.is_playing() => {}
            None => {
                self.followed = followed_at(&self.data, &snapshot, &layout, self.preset);
                notice = match (self.armed_identity(&snapshot, &layout), self.name_of(&snapshot, &layout, self.preset)) {
                    (Some(identity), Some(name)) => notice.armed(identity).preset(self.preset).preset_name(name),
                    _ => notice.plays_nothing(),
                };
            }
        }
        notice
    }

    /// A refusal: nothing was launched, so what plays carries on. Ephemeral,
    /// and no identity declaration (`plays_nothing()` would be false).
    fn refusal(key: &str, count: u8) -> SourceOutcome {
        SourceOutcome::new(SourceAction::Noop).transient().status_text(keyed(key)).preset_count(count)
    }

    /// Makes `n` the current number, and remembers it across restarts.
    fn set_preset(&mut self, n: u8) {
        if n != self.preset
            && let Err(e) = state::save(&self.data, n)
        {
            tracing::warn!("failed to persist preset: {e:#}");
        }
        self.preset = n;
    }

    fn start_refresh(&self, (key, url): &(String, String)) {
        start_refresh(&self.data, &self.refreshing, self.store.clone(), key, url);
    }

    /// One preset per number: a video row's title; for a list, each video's
    /// own name as cached, or the list's title and the position.
    fn presets_of(&self, entries: &Entries, layout: &Layout) -> Vec<Preset> {
        let mut presets = Vec::new();
        for span in layout.spans() {
            let entry = &entries.entry[span.entry];
            match entry.kind {
                Kind::Video => presets.push(Preset { index: span.first, name: entry.title.clone() }),
                Kind::Playlist => {
                    let videos = cached_playable(&self.data, entry).unwrap_or_default();
                    for k in 0..span.len {
                        let k_us = k as usize;
                        presets.push(Preset {
                            index: span.first + k,
                            name: list_video_name(&entry.title, videos.get(k_us), k_us),
                        });
                    }
                }
            }
        }
        presets
    }

    /// The name number `n` goes by (`presets_of`), `None` past the last one.
    fn name_of(&self, entries: &Entries, layout: &Layout, n: u8) -> Option<String> {
        let (i, offset) = layout.locate(n)?;
        let entry = &entries.entry[i];
        Some(match entry.kind {
            Kind::Video => entry.title.clone(),
            Kind::Playlist => {
                let videos = cached_playable(&self.data, entry).unwrap_or_default();
                list_video_name(&entry.title, videos.get(offset), offset)
            }
        })
    }

    /// Whether number `n` can play right now, without doing anything.
    fn plan(&self, entries: &Entries, layout: &Layout, n: u8) -> Result<Plan, Refused> {
        self.plans.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (i, offset) = layout.locate(n).ok_or(Refused::plain("empty_preset"))?;
        let entry = &entries.entry[i];
        if !self.tool.installed() {
            return Err(Refused::plain("tool_missing"));
        }
        let bin = self.tool.bin().to_str().ok_or(Refused::plain("tool_path_invalid"))?.to_string();
        let link = parse_link(&entry.url).map_err(|_| Refused::plain("bad_entry"))?;
        match entry.kind {
            Kind::Video => {
                let (identity, url) = single(entry, &link).ok_or(Refused::plain("bad_entry"))?;
                Ok(Plan::Video { title: entry.title.clone(), identity, url, bin, key: key_of(entry) })
            }
            Kind::Playlist => {
                let list = list_of(&link).ok_or(Refused::plain("bad_entry"))?;
                let refresh = Some(list.clone());
                let cached = ListCache::new(&self.data)
                    .load(&list.0)
                    .ok_or(Refused { key: "list_not_cached", refresh: refresh.clone(), holds: None })?;
                let videos = playable(cached);
                if videos.is_empty() {
                    return Err(Refused { key: "list_empty", refresh, holds: None });
                }
                // The range was laid out from the count as last read: the
                // list may hold fewer videos now.
                if offset >= videos.len() {
                    return Err(Refused { holds: Some(videos.len()), ..Refused::plain("empty_preset") });
                }
                let span = layout.span(i).expect("a located row is laid out");
                // Checked before anything is written.
                let m3u = self.data.join("playlist.m3u").to_str().ok_or(Refused::plain("tool_path_invalid"))?.to_string();
                Ok(Plan::List {
                    title: entry.title.clone(),
                    list,
                    videos,
                    start: offset,
                    first: span.first,
                    len: span.len,
                    m3u,
                    bin,
                    key: key_of(entry),
                })
            }
        }
    }

    /// What Play would start at the armed number, for the screen. A list's
    /// number is armed by its video, in the shape the playing identity has;
    /// one that is not cached arms nothing.
    fn armed_identity(&self, entries: &Entries, layout: &Layout) -> Option<serde_json::Value> {
        let (i, offset) = layout.locate(self.preset)?;
        let entry = &entries.entry[i];
        let link = parse_link(&entry.url).ok()?;
        match entry.kind {
            Kind::Video => Some(video_identity(&single(entry, &link)?.0)),
            Kind::Playlist => {
                let video = cached_playable(&self.data, entry)?.into_iter().nth(offset)?;
                Some(video_identity(&video.identity()))
            }
        }
    }

    /// What the source says while nothing plays: the number Play would start
    /// stays armed, with its number and name on screen.
    async fn armed_outcome(&mut self) -> SourceOutcome {
        let entries = self.entries.read().await.clone();
        let layout = numbering::layout(&entries);
        let count = layout.last_number();
        self.followed = followed_at(&self.data, &entries, &layout, self.preset);
        match (self.armed_identity(&entries, &layout), self.name_of(&entries, &layout, self.preset)) {
            (Some(identity), Some(name)) => SourceOutcome::new(SourceAction::Noop)
                .armed(identity)
                .preset(self.preset)
                .preset_name(name)
                .preset_count(count),
            _ => SourceOutcome::new(SourceAction::Noop).plays_nothing().preset_count(count),
        }
    }

    async fn arm_preset(&mut self, n: u8) -> SourceOutcome {
        self.set_preset(n);
        self.armed_outcome().await
    }

    async fn play_preset(&mut self, n: u8) -> SourceOutcome {
        let snapshot = self.entries.read().await.clone();
        let layout = numbering::layout(&snapshot);
        let count = layout.last_number();
        match self.plan(&snapshot, &layout, n) {
            Ok(plan) => self.commit(plan, n, count),
            Err(r) => {
                if let Some(list) = &r.refresh {
                    self.start_refresh(list);
                }
                Self::refusal(r.key, count)
            }
        }
    }

    /// Starts a plan that could play. Nothing about the source's state moves
    /// before this point, so a refusal leaves it exactly as it was.
    fn commit(&mut self, plan: Plan, n: u8, count: u8) -> SourceOutcome {
        match plan {
            Plan::Video { identity, url, bin, title: name, key } => {
                self.set_preset(n);
                self.followed = Some(Followed { key: key.clone(), video: None });
                self.playing =
                    Some(Playing { list: None, since: now(), key, title: name.clone(), at: 0, first: n, len: 1 });
                self.look_for_cover(identity.clone(), None, Some(url.clone()));
                SourceOutcome::new(SourceAction::play(for_mpv(&url)).finite().ytdl_path(bin))
                    .plays_at(video_identity(&identity), url)
                    .preset(n)
                    .preset_name(name.clone())
                    .preset_count(count)
                    .status_text(video_title(&name))
            }
            Plan::List { list, videos, start, first, len, m3u, bin, title, key } => {
                // `playable` kept only entries that have an address: one line
                // per video, so mpv's index is the list's.
                let urls: Vec<String> =
                    videos.iter().map(|v| v.play_url().expect("the list holds playable videos only")).collect();
                let body: String = urls.iter().map(|u| format!("{}\n", for_mpv(u))).collect();
                if let Err(e) = write_atomically(Path::new(&m3u), body.as_bytes()) {
                    tracing::warn!("cannot write the playlist file: {e:#}");
                    return Self::refusal("playlist_write_failed", count);
                }
                let video = videos[start].clone();
                let outcome =
                    SourceOutcome::new(SourceAction::play(m3u).playlist().starting_at(start as i64).finite().ytdl_path(bin))
                        .plays_at(video_identity(&video.identity()), urls[start].clone())
                        .preset(n)
                        .preset_name(list_video_name(&title, Some(&video), start))
                        .preset_count(count)
                        .status_text(list_title(&video, start));
                self.set_preset(n);
                self.followed = Some(Followed { key: key.clone(), video: Some(video.identity()) });
                self.playing = Some(Playing { list: Some(videos), since: now(), key, title, at: start, first, len });
                self.start_refresh(&list);
                self.look_for_cover(video.identity(), video.thumbnail_jpg.clone(), None);
                outcome
            }
        }
    }

    fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    #[cfg(test)]
    fn plays_a_list(&self) -> bool {
        matches!(&self.playing, Some(Playing { list: Some(_), .. }))
    }

    /// Next or previous number, as the radio does: one number means nothing
    /// to do (replaying would restart the same video, audibly); stopped
    /// moves the armed number without playing. Inside the range of the list
    /// that plays, mpv moves in its own list, past a capped range's last
    /// number too; at its first or last video the number before or after it
    /// plays. A number that cannot play is stepped
    /// over, in the same direction (wrapping over `1..=last`), with the rest
    /// of its row when the refusal is the row's; if none can play, nothing
    /// moves and the first refusal is said.
    async fn step(&mut self, forward: bool) -> SourceOutcome {
        if let Some(Playing { list: Some(list), at, .. }) = &self.playing {
            // The whole list that plays, not only its numbered videos: those
            // past a capped range are reached by Next and Prev (they declare
            // the range's last number), and the row is left only after the
            // list's last video.
            let inside = if forward { at + 1 < list.len() } else { *at > 0 };
            if inside {
                return SourceOutcome::new(if forward { SourceAction::PlayerNext } else { SourceAction::PlayerPrev });
            }
        }
        let snapshot = self.entries.read().await.clone();
        let layout = numbering::layout(&snapshot);
        let count = layout.last_number();
        let mut from = self.preset;
        let mut first_refusal: Option<&'static str> = None;
        // A refused row is jumped over whole (each attempt reads its list's
        // cache, and a range may hold 254 numbers), so a row costs at most two
        // attempts (a whole-row refusal, or past-the-end then its last
        // video). The bound is that, not "back at the current one": that
        // number may be past the last one (rows deleted on the admin page) or
        // jumped over inside a refused row, and a walk that waits to meet it
        // would circle forever without an `await`.
        let bound = (count as usize).min(2 * layout.spans().len() + 1);
        for _ in 0..bound {
            let n = match forward {
                true if from >= count => 1,
                true => from + 1,
                false if from <= 1 || from > count => count,
                false => from - 1,
            };
            // Back where we started: every other number was refused, or
            // there is only one.
            if n == self.preset {
                break;
            }
            match self.plan(&snapshot, &layout, n) {
                Ok(_) if !self.is_playing() => return self.arm_preset(n).await,
                Ok(plan) => return self.commit(plan, n, count),
                Err(r) => {
                    if let Some(list) = &r.refresh {
                        self.start_refresh(list);
                    }
                    first_refusal.get_or_insert(r.key);
                    from = match layout.locate(n).and_then(|(i, _)| layout.span(i)) {
                        // Forward: the row's last number, whatever the refusal.
                        Some(s) if forward => s.first + (s.len - 1),
                        // Backward past what a shrunk list holds: its last
                        // video is next.
                        Some(s) => match r.holds {
                            Some(holds) => s.first + holds as u8,
                            None => s.first,
                        },
                        None => n,
                    };
                }
            }
        }
        match first_refusal {
            Some(key) => Self::refusal(key, count),
            None => SourceOutcome::new(SourceAction::Noop),
        }
    }
}

/// What a refresh of a playlist read.
#[derive(Debug, PartialEq, Eq)]
pub struct Refreshed {
    /// How many of its videos can play (`ytdlp::playable_count`).
    pub count: usize,
    /// Whether the playable videos differ from the cache it replaced, in
    /// identity, order or title: the names per number moved, even when the
    /// count did not.
    pub renamed: bool,
}

/// Re-reads the playlist at `url` with the tool and replaces the cache under
/// `key`. Any failure leaves the old cache untouched.
pub async fn refresh_list(data: &Path, key: &str, url: &str, deadline: Duration) -> Result<Refreshed> {
    let probe = Ytdlp::new(data).probe(url, deadline).await.map_err(|e| anyhow::anyhow!("{e:?}"))?;
    anyhow::ensure!(probe.kind == Kind::Playlist, "{url} did not answer with a playlist");
    let cache = ListCache::new(data);
    let named = |videos: &[Video]| -> Vec<(String, String)> {
        videos.iter().filter(|v| v.playable()).map(|v| (v.identity(), v.title.clone())).collect()
    };
    let renamed = cache.load(key).is_none_or(|old| named(&old) != named(&probe.entries));
    cache.store(key, &probe.entries)?;
    Ok(Refreshed { count: playable_count(&probe.entries), renamed })
}

/// Starts a refresh unless one is already running for this playlist. It never
/// blocks the caller, and never touches what plays: mpv already has its m3u.
///
/// A successful one writes the count it read through `store` (live ranges:
/// the list's range grows or shrinks and the rows after it move), which
/// ticks the table to the source only when the count changed. Other videos
/// read in the same count tick it without writing anything: the names per
/// number moved, and the core would go on showing the old ones. A failed one
/// changes neither the cache nor the count.
fn start_refresh(data: &Path, in_flight: &InFlight, store: Option<Arc<Store>>, key: &str, url: &str) {
    let (data, key_owned, url) = (data.to_path_buf(), key.to_string(), url.to_string());
    spawn_single_flight(in_flight, key, async move {
        let Refreshed { count, renamed } = match refresh_list(&data, &key_owned, &url, REFRESH_DEADLINE).await {
            Ok(read) => read,
            Err(e) => {
                tracing::warn!("refreshing playlist {url} failed, keeping the cached list: {e:#}");
                return;
            }
        };
        if let Some(store) = store {
            let count = u32::try_from(count).unwrap_or(u32::MAX);
            match store.set_playlist_count(&key_owned, count).await {
                Ok(false) if renamed => store.announce(),
                Ok(_) => {}
                // The cache is fresh; the range follows at the next refresh.
                Err(e) => tracing::warn!("playlist {url}: count {count} not saved: {e:?}"),
            }
        }
    });
}

/// Frees a playlist's slot when dropped: on success, on a panic and when the
/// task is aborted alike, so one bad run never blocks that playlist's
/// refreshes until the next restart.
struct InFlightGuard {
    set: InFlight,
    id: String,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.set.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.id);
    }
}

/// Runs `work` in the background unless `id` already has one running.
fn spawn_single_flight<F>(in_flight: &InFlight, id: &str, work: F) -> Option<tokio::task::JoinHandle<()>>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    if !in_flight.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string()) {
        return None;
    }
    // Made before the task exists, so a task aborted before its first poll
    // still frees the slot when its future is dropped.
    let guard = InFlightGuard { set: in_flight.clone(), id: id.to_string() };
    Some(tokio::spawn(async move {
        let _guard = guard;
        work.await;
    }))
}

#[async_trait::async_trait]
impl SourcePlugin for WebStreamingSource {
    /// The icon the web UI shows this source under.
    fn icon(&self) -> Option<&'static str> {
        Some("headphones")
    }

    async fn activate(&mut self) -> SourceOutcome {
        // The armed number, or number 1 when it no longer exists (rows
        // deleted, or a range that shrank).
        let n = {
            let entries = self.entries.read().await;
            if numbering::layout(&entries).locate(self.preset).is_some() { self.preset } else { 1 }
        };
        self.play_preset(n).await
    }

    async fn deactivate(&mut self) -> SourceOutcome {
        self.playing = None;
        self.current = None;
        SourceOutcome::new(SourceAction::Stop).plays_nothing()
    }

    /// Stopped: the preset stays on screen, armed; Play starts it again.
    ///
    /// A playback whose resolution failed ends here too (mpv goes idle, the
    /// core turns that into a Stop): when the wrapper recorded a failure
    /// since this playback's address was handed over, the status says why,
    /// once (the next Stop starts from a new playback, or from none).
    async fn stop(&mut self) -> SourceOutcome {
        let since = self.playing.take().map(|p| p.since);
        self.current = None;
        let outcome = self.armed_outcome().await;
        match since.and_then(|since| PlaybackFailure::load(&self.data).filter(|f| f.time >= since)) {
            Some(failure) => outcome.status_text(keyed(failure.key())),
            None => outcome,
        }
    }

    async fn select(&mut self, n: u8) -> SourceOutcome {
        self.play_preset(n).await
    }

    async fn next(&mut self) -> SourceOutcome {
        self.step(true).await
    }

    async fn prev(&mut self) -> SourceOutcome {
        self.step(false).await
    }

    async fn eject(&mut self) -> SourceOutcome {
        SourceOutcome::new(SourceAction::Noop)
    }

    /// mpv moved on its own to entry `n` of the m3u it was given: name that
    /// video and declare its number (the last of the range for a video past
    /// the ceiling's cut), as the files plugin realigns its track. Anything
    /// else (stopped, a single video, mpv's `-1`, an index past the list)
    /// declares nothing.
    async fn player_track(&mut self, n: i64) -> SourceOutcome {
        let found = match &mut self.playing {
            Some(Playing { list: Some(list), since, at, key, title, first, len }) => {
                // mpv moved on: a failure of the entry it left is not this
                // one's (it played, or mpv skipped it to reach this one).
                *since = now();
                let found = usize::try_from(n).ok().and_then(|i| Some((i, list.get(i)?.clone())));
                if let Some((i, _)) = &found {
                    *at = *i;
                }
                found.map(|(i, v)| (i, v, key.clone(), title.clone(), *first, *len))
            }
            _ => None,
        };
        let Some((i, v, key, title, (first, len), url)) =
            found.and_then(|(i, v, key, title, first, len)| Some((i, v.clone(), key, title, (first, len), v.play_url()?)))
        else {
            return SourceOutcome::new(SourceAction::Noop);
        };
        // The m3u was written from the list as read then; a refresh since
        // may have moved this video in its range (live ranges): its place in
        // the list as last read, mpv's when no list is readable. A video that
        // list no longer holds plays on with no number declared, rather than
        // one naming another video, under its own name (the core keeps a
        // name left undeclared: it would be the previous video's).
        let place = offset_in_cache(&self.data, &key, &v.identity()).unwrap_or(Some(i));
        self.followed = Some(Followed { key, video: Some(v.identity()) });
        self.look_for_cover(v.identity(), v.thumbnail_jpg.clone(), None);
        let outcome = SourceOutcome::new(SourceAction::Noop).plays_at(video_identity(&v.identity()), url);
        let Some(i) = place else {
            return outcome.preset_name(list_video_name(&title, Some(&v), i)).status_text(list_title(&v, i));
        };
        let number = declared(first, len, i);
        self.set_preset(number);
        outcome.preset(number).preset_name(list_video_name(&title, Some(&v), i)).status_text(list_title(&v, i))
    }

    async fn list_presets(&mut self) -> Vec<Preset> {
        let entries = self.entries.read().await.clone();
        let layout = numbering::layout(&entries);
        self.presets_of(&entries, &layout)
    }

    /// After the admin half saved the table: the new count and names, and the
    /// **number and name of what plays or is armed**, followed by its link
    /// across the save (the radio's fix for the same defect: the preset is a
    /// position, so a reorder made the card name another preset, Stop arm
    /// it, and a reboot play it). No status and no action, so nothing that
    /// plays is disturbed.
    ///
    /// - Found again: its number, persisted if it moved, and its name (a
    ///   rename shows at once).
    /// - Gone while playing: it keeps playing, and no number is declared
    ///   rather than one that now names another preset.
    /// - Gone while stopped: re-armed from the number, as Play would start
    ///   it — whatever now sits there, or nothing.
    ///
    /// And the **cover** of the video playing, once found, if it still plays.
    ///
    /// The SDK cancels this future whenever a request arrives: both waits are
    /// cancel-safe (`mpsc::recv`, `watch::changed`), and a cover taken from
    /// the channel is announced or dropped without another suspension.
    async fn poll_notification(&mut self) -> Option<Notification> {
        loop {
            let wake = {
                let (covers, saved) = (&mut self.cover_rx, &mut self.saved_rx);
                let saved = async {
                    match saved {
                        Some(rx) => match rx.changed().await {
                            Ok(()) => {
                                rx.borrow_and_update();
                                Wake::Saved
                            }
                            Err(_) => Wake::SaverGone,
                        },
                        None => std::future::pending().await,
                    }
                };
                tokio::select! {
                    biased;
                    Some((identity, path)) = covers.recv() => Wake::Cover(identity, path),
                    w = saved => w,
                }
            };
            match wake {
                Wake::Cover(identity, path) => {
                    if self.current.as_deref() == Some(identity.as_str()) {
                        let path = path.to_string_lossy().into_owned();
                        return Some(Notification::new().cover(CoverRef::Path { path }));
                    }
                }
                Wake::Saved => return Some(self.after_save().await),
                // The sender is gone: not a reason to end notifications,
                // which would be terminal. Covers still come.
                Wake::SaverGone => self.saved_rx = None,
            }
        }
    }
}

#[cfg(test)]
mod tests;
