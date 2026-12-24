use super::*;
use crate::source::WebStreamingSource;
use ritornello_files_mount::roots::{Root, RootKind, Roots};
use ritornello_plugin_sdk::SourcePlugin;
use ritornello_plugin_web_streaming::download::{Ctx, Limits};
use ritornello_plugin_web_streaming::entries::{Entry, ListCache};
use ritornello_plugin_web_streaming::reason;
use ritornello_plugin_web_streaming::targets::{Resolved, TargetError};
use ritornello_plugin_web_streaming::tool::fetch::{BoxFuture, Fetch, Limit};
use ritornello_plugin_web_streaming::tool::{self, verify, Deps};
use ritornello_proto::SourceAction;
use serde_json::{json, Value};
use std::future::Future;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Instant;

const VIDEO: &str = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
const LIST_ID: &str = "PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI";
const LIST: &str = "https://www.youtube.com/playlist?list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// A fetcher that never answers in time: an update that reached the network
/// would hold for ten seconds.
struct SlowFetch;

impl Fetch for SlowFetch {
    fn get(&self, _url: &str, _limit: Limit) -> BoxFuture<Result<Vec<u8>, String>> {
        Box::pin(async {
            tokio::time::sleep(Duration::from_secs(10)).await;
            Err("the network is slow".to_string())
        })
    }

    fn redirect_of(&self, _url: &str, _deadline: Duration) -> BoxFuture<Result<String, String>> {
        Box::pin(async {
            tokio::time::sleep(Duration::from_secs(10)).await;
            Err("the network is slow".to_string())
        })
    }
}

fn install_tool(data: &Path, body: &str) {
    let bin = data.join("bin/yt-dlp");
    std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
    std::fs::write(&bin, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A yt-dlp that answers a probe with the captures, and "downloads" nothing.
fn answering() -> String {
    format!(
        "case \"$6\" in *playlist*) cat '{dir}/playlist.json';; *) cat '{dir}/video.json';; esac",
        dir = fixtures().display()
    )
}

struct World {
    _tmp: tempfile::TempDir,
    data: PathBuf,
    admin: WebStreamingAdmin,
    saved: tokio::sync::watch::Receiver<()>,
    entries: Arc<AsyncRwLock<Entries>>,
    mounts: Arc<Mutex<String>>,
    /// How long reading the mount table takes (a stalled system).
    mounts_delay_ms: Arc<std::sync::atomic::AtomicU64>,
    /// A job resolves its target before it looks its presets up, with one of
    /// these permits: a test that takes them all holds every job right there.
    resolve_gate: Arc<tokio::sync::Semaphore>,
}

/// The permits of `World::resolve_gate`: more than any test's jobs take.
const RESOLVE_PERMITS: u32 = 1000;

fn smb_root(name: &str, writable: bool) -> Root {
    Root {
        name: name.into(),
        kind: RootKind::Smb,
        path: None,
        host: "nas".into(),
        share: "music".into(),
        subpath: None,
        user: String::new(),
        domain: String::new(),
        writable,
    }
}

fn write_roots(tmp: &Path, roots: Vec<Root>) {
    replace_roots_file(tmp, &toml::to_string(&Roots { root: roots }).unwrap());
}

/// Replaces the files plugin's roots file the way that plugin does: a
/// temporary file renamed over it. `std::fs::write` truncates first, and a
/// refresh running in a task (max age zero keeps one going) that read the
/// empty file in between found a valid table with no root: the share was
/// forgotten, and the broken file written next kept it forgotten. That flaked
/// `a_failed_read_of_the_shares_keeps_the_known_list` in CI.
fn replace_roots_file(tmp: &Path, text: &str) {
    std::fs::create_dir_all(tmp.join("files")).unwrap();
    let staged = tmp.join("files/media-roots.toml.tmp");
    std::fs::write(&staged, text).unwrap();
    std::fs::rename(&staged, tmp.join("files/media-roots.toml")).unwrap();
}

/// A world around a fake yt-dlp whose body is `tool_body`; the downloads land
/// in a temporary folder whatever the target.
async fn world(tool_body: &str) -> World {
    world_with(tool_body, Duration::from_secs(30)).await
}

async fn world_with(tool_body: &str, targets_max_age: Duration) -> World {
    world_on(tool_body, targets_max_age, "arm").await
}

async fn world_on(tool_body: &str, targets_max_age: Duration, arch: &str) -> World {
    world_searching(tool_body, targets_max_age, arch, vec![]).await
}

/// The same, the machine's programs looked for in `search`.
async fn world_searching(tool_body: &str, targets_max_age: Duration, arch: &str, search: Vec<PathBuf>) -> World {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("web-streaming");
    std::fs::create_dir_all(&data).unwrap();
    install_tool(&data, tool_body);
    let entries = Arc::new(AsyncRwLock::new(Entries::default()));
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let resolved = Resolved { base: out.clone(), dir: out };
    let resolve_gate = Arc::new(tokio::sync::Semaphore::new(RESOLVE_PERMITS as usize));
    let gate = resolve_gate.clone();
    let ctx = Ctx {
        ytdlp: Arc::new(Ytdlp::new(&data)),
        lists: ListCache::new(&data),
        limits: Limits { fetch_cover: Arc::new(|_| Box::pin(async { None })), ..Limits::default() },
    };
    let jobs = Jobs::start(
        &data,
        ctx,
        Arc::new(move |_| {
            let (r, gate) = (resolved.clone(), gate.clone());
            Box::pin(async move {
                drop(gate.acquire().await.unwrap());
                Ok(r)
            })
        }),
    );
    let deps = Deps {
        fetch: Arc::new(SlowFetch),
        now: Arc::new(|| 1_000_000),
        search,
        arch: arch.into(),
        gate: jobs.tool_gate(),
        key: verify::ytdlp_key().unwrap(),
        node_keys: verify::node_keys().unwrap(),
    };
    let tool = Tool::with_deps(&data, deps);
    let (tx, saved) = tokio::sync::watch::channel(());
    let mounts = Arc::new(Mutex::new(String::new()));
    let seen = mounts.clone();
    let mounts_delay_ms = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let delay = mounts_delay_ms.clone();
    let env = Environment {
        roots_path: files_roots_path(&data),
        mounts: Arc::new(move || {
            std::thread::sleep(Duration::from_millis(delay.load(std::sync::atomic::Ordering::SeqCst)));
            seen.lock().unwrap().clone()
        }),
        arch: arch.into(),
        targets_max_age,
    };
    let admin = WebStreamingAdmin::new(data.clone(), entries.clone(), tool, jobs, tx, env);
    World { _tmp: tmp, data, admin, saved, entries, mounts, mounts_delay_ms, resolve_gate }
}

/// A call that must come back at once, whatever the tool or the share does.
async fn quickly<T>(what: &str, f: impl Future<Output = T>) -> T {
    let started = Instant::now();
    let out = f.await;
    assert!(started.elapsed() < Duration::from_millis(100), "{what} took {:?}", started.elapsed());
    out
}

impl World {
    async fn op(&mut self, v: Value) -> Result<(), Text> {
        self.admin.set_data(v).await
    }

    /// Polls `get_data` until `done` holds.
    async fn until(&self, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..200 {
            let d = self.admin.get_data().await;
            if done(&d) {
                return d;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("never: {what}: {}", self.admin.get_data().await);
    }
}

fn entry(preset: u8, url: &str, kind: Kind) -> Entry {
    Entry { preset, url: url.into(), kind, title: format!("t{preset}"), channel: None, count: None, site: None, identity: None }
}

/// A preset as the page names it in a request: its number and its address.
fn pick(preset: u8, url: &str) -> Value {
    json!({ "preset": preset, "url": url })
}

fn key_of(r: Result<(), Text>) -> String {
    match r {
        Err(Text::Keyed { key, .. }) => {
            let en = ritornello_i18n::try_parse(ritornello_plugin_web_streaming::WEB_STREAMING_EN).unwrap();
            assert!(en.contains_key(&key), "key {key} is not in the English catalogue");
            key
        }
        other => panic!("expected a keyed refusal, got {other:?}"),
    }
}

// ---- no route waits ---------------------------------------------------------

#[tokio::test]
async fn no_admin_op_waits_for_yt_dlp() {
    // Every yt-dlp this plugin runs sleeps ten seconds; every update that
    // reaches the network does too.
    let mut w = world("exec sleep 10").await;
    tokio::spawn(tool::schedule(w.admin.tool.clone()));
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video)];
    let target = json!({ "root": "nas", "path": "" });

    quickly("probe", w.op(json!({ "op": "probe", "text": VIDEO }))).await.unwrap();
    quickly("download", w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": target }))).await.unwrap();
    quickly("update_tool", w.op(json!({ "op": "update_tool", "force": true }))).await.unwrap();
    quickly("set_channel", w.op(json!({ "op": "set_channel", "channel": "nightly" }))).await.unwrap();
    quickly("reprobe", w.op(json!({ "op": "reprobe" }))).await.unwrap();
    quickly("list_targets", w.op(json!({ "op": "list_targets" }))).await.unwrap();
    quickly("list_dirs", w.op(json!({ "op": "list_dirs", "target": target }))).await.unwrap();
    quickly("create_dir", w.op(json!({ "op": "create_dir", "target": target, "name": "x" }))).await.unwrap();
    quickly("cancel", w.op(json!({ "op": "cancel", "job": 1 }))).await.unwrap();
    let data = quickly("get_data while all that runs", w.admin.get_data()).await;
    assert_eq!(data["probe"]["running"], true, "the probe is still waiting for the tool");
    assert_eq!(data["tool"]["updating"], true);
}

// ---- probe ------------------------------------------------------------------

impl World {
    /// Sends the links and waits for the worker to be done with them.
    async fn probe_all(&mut self, text: &str) -> Value {
        self.op(json!({ "op": "probe", "text": text })).await.unwrap();
        self.until("probe done", |d| d["probe"]["running"] == false).await
    }
}

/// The lines the page still shows.
fn lines(d: &Value) -> Vec<Value> {
    d["probe"]["results"].as_array().unwrap().clone()
}

#[tokio::test]
async fn each_refused_line_has_its_own_error_and_the_valid_ones_are_probed() {
    let mut w = world(&answering()).await;
    let text = format!(
        "{VIDEO}\nnot a link\nhttps://studio.youtube.com/watch?v=jNQXAC9IVRw\nhttps://www.youtube.com/live/jNQXAC9IVRw\n{LIST}\nhttp://192.168.1.1/x\n"
    );
    let d = w.probe_all(&text).await;
    // The recognised ones went into the table, in the order sent.
    let rows = d["entries"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0]["url"].clone(), rows[0]["kind"].clone(), rows[0]["title"].clone()), (json!(VIDEO), json!("video"), json!("Me at the zoo")));
    assert_eq!((rows[1]["url"].clone(), rows[1]["kind"].clone(), rows[1]["count"].clone()), (json!(LIST), json!("playlist"), json!(12)));
    assert_eq!(rows[1]["site"], "YoutubeTab");
    assert_eq!(rows[1].get("identity"), None);
    // The refused ones stay as errors, each with its own id.
    let results = lines(&d);
    assert_eq!(results.len(), 4, "{results:?}");
    assert_eq!((results[0]["state"].clone(), results[0]["code"].clone()), (json!("error"), json!("not_a_url")));
    assert_eq!(results[0]["line"], "not a link");
    assert_eq!(results[1]["code"], "foreign_host");
    assert_eq!(results[1]["detail"], "studio.youtube.com");
    assert_eq!(results[2]["code"], "live_stream");
    assert_eq!((results[3]["code"].clone(), results[3]["detail"].clone()), (json!("local_network"), json!("192.168.1.1")));
    let ids: std::collections::HashSet<u64> = results.iter().map(|l| l["id"].as_u64().unwrap()).collect();
    assert_eq!(ids.len(), results.len(), "distinct ids");
}

/// A yt-dlp that answers with the SoundCloud and Bandcamp captures, by the
/// address it is given, and writes each address it is given to `bin/calls`.
fn answering_web() -> String {
    format!(
        "echo \"$6\" >> \"$(dirname \"$0\")/calls\"\ncase \"$6\" in *sets*) cat '{dir}/soundcloud-set.json';; *album*) cat '{dir}/bandcamp-album.json';; *live*) echo '{{\"_type\":\"video\",\"id\":\"1\",\"title\":\"t\",\"is_live\":true}}';; *) cat '{dir}/soundcloud-track.json';; esac",
        dir = fixtures().display()
    )
}

const SC_TRACK: &str = "https://soundcloud.com/forss/flickermood";
const SC_SET: &str = "https://soundcloud.com/the-concept-band/sets/the-royal-concept-ep";

#[tokio::test]
async fn another_site_s_link_is_whatever_yt_dlp_says_it_is() {
    let mut w = world(&answering_web()).await;
    let text = format!("{SC_TRACK}#t=1\n{SC_SET}\nhttps://example.org/live\n");
    let d = w.probe_all(&text).await;
    let rows = d["entries"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let track = &rows[0];
    assert_eq!(track["kind"], "video");
    assert_eq!(track["url"], SC_TRACK, "normalised: no fragment");
    assert_eq!(track["title"], "Flickermood");
    assert_eq!(track["site"], "Soundcloud");
    assert_eq!(track["identity"], "Soundcloud:293");
    let set = &rows[1];
    assert_eq!((set["kind"].clone(), set["count"].clone()), (json!("playlist"), json!(6)));
    assert_eq!(set["site"], "SoundcloudSet");
    assert_eq!(set.get("identity"), None);
    let results = lines(&d);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["code"], "live_stream");
    let calls = std::fs::read_to_string(w.data.join("bin/calls")).unwrap();
    assert_eq!(calls, format!("{SC_TRACK}\n{SC_SET}\nhttps://example.org/live\n"), "each link probed once");

    // The set was cached on its way in, under its own key: the first select plays.
    let key = ritornello_plugin_web_streaming::link::parse_link(SC_SET).unwrap().cache_key().unwrap();
    assert_eq!(ListCache::new(&w.data).load(&key).unwrap().len(), 6);
    let mut source = WebStreamingSource::new(w.data.clone(), w.entries.clone(), Some(w.saved.clone()));
    assert!(matches!(source.select(2).await.action, SourceAction::Play { .. }));
}

#[tokio::test]
async fn a_web_link_fits_either_kind_and_a_local_one_does_not_save() {
    let w = world("exit 1").await;
    let both = vec![entry(1, SC_TRACK, Kind::Video), entry(2, SC_SET, Kind::Playlist)];
    w.add(both).await.unwrap();
    let local = vec![entry(1, "http://192.168.1.1/x", Kind::Video)];
    assert_eq!(key_of(w.add(local).await), "bad_entry");
    assert_eq!(w.entries.read().await.entry.len(), 2, "the refusal changed nothing");
}

#[tokio::test]
async fn a_recognised_video_becomes_a_preset_and_its_line_goes() {
    let mut w = world(&answering()).await;
    let d = w.probe_all(VIDEO).await;
    let rows = w.entries.read().await.entry.clone();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].preset, rows[0].url.as_str(), rows[0].kind, rows[0].title.as_str()), (1, VIDEO, Kind::Video, "Me at the zoo"));
    assert_eq!(lines(&d), Vec::<Value>::new());
    assert!(w.saved.has_changed().unwrap(), "the source half is told");
    assert_eq!(Entries::load(&w.data.join("entries.toml")).unwrap().entry, rows, "the disk is the memory");
}

#[tokio::test]
async fn a_recognised_playlist_is_cached_on_its_way_in() {
    let mut w = world(&answering()).await;
    w.probe_all(LIST).await;
    assert_eq!(w.rows().await, [(1, LIST.to_string())]);
    assert_eq!(ListCache::new(&w.data).load(LIST_ID).unwrap().len(), 12);
    // The very first select, before any background refresh could have run.
    let mut source = WebStreamingSource::new(w.data.clone(), w.entries.clone(), Some(w.saved.clone()));
    let outcome = source.select(1).await;
    assert!(matches!(outcome.action, SourceAction::Play { .. }), "{:?}", outcome.status_text);
}

const BOTH: &str = "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI";

#[tokio::test]
async fn a_link_naming_a_video_and_its_playlist_waits_for_a_choice() {
    let mut w = world(&answering()).await;
    let d = w.probe_all(BOTH).await;
    let line = &lines(&d)[0];
    assert_eq!(line["state"], "found");
    let choices = line["choices"].as_array().unwrap();
    assert_eq!(choices.len(), 2);
    assert_eq!((choices[0]["kind"].clone(), choices[0]["url"].clone(), choices[0]["present"].clone()), (json!("video"), json!(VIDEO), json!(false)));
    assert_eq!((choices[1]["kind"].clone(), choices[1]["url"].clone(), choices[1]["present"].clone()), (json!("playlist"), json!(LIST), json!(false)));
    assert!(w.rows().await.is_empty(), "nothing added before the operator chose");
    assert!(!w.saved.has_changed().unwrap());

    let id = line["id"].clone();
    w.op(json!({ "op": "choose", "line": id, "url": LIST })).await.unwrap();
    assert_eq!(w.rows().await, [(1, LIST.to_string())]);
    assert_eq!(ListCache::new(&w.data).load(LIST_ID).unwrap().len(), 12, "cached on its way in");
    assert_eq!(lines(&w.admin.get_data().await), Vec::<Value>::new(), "the line is gone");
    // Chosen once: the line is not there any more.
    assert_eq!(key_of(w.op(json!({ "op": "choose", "line": id, "url": VIDEO })).await), "stale");
}

#[tokio::test]
async fn a_choice_the_line_does_not_offer_is_stale() {
    let mut w = world(&answering()).await;
    let d = w.probe_all(BOTH).await;
    let id = lines(&d)[0]["id"].clone();
    assert_eq!(key_of(w.op(json!({ "op": "choose", "line": id, "url": OTHER })).await), "stale");
    assert_eq!(key_of(w.op(json!({ "op": "choose", "line": 999, "url": VIDEO })).await), "stale");
    assert!(w.rows().await.is_empty());
    assert_eq!(lines(&w.admin.get_data().await).len(), 1, "the line stays");
}

#[tokio::test]
async fn the_choice_already_in_the_table_is_marked_present() {
    let mut w = world(&answering()).await;
    w.seed(vec![entry(1, VIDEO, Kind::Video)]).await;
    let d = w.probe_all(BOTH).await;
    let line = &lines(&d)[0];
    assert_eq!(line["state"], "found");
    assert_eq!(line["choices"][0]["present"], true);
    assert_eq!(line["choices"][1]["present"], false);
    let r = w.op(json!({ "op": "choose", "line": line["id"], "url": VIDEO })).await;
    assert_eq!(key_of(r), "already_present");
    assert_eq!(w.rows().await, [(1, VIDEO.to_string())]);
    assert_eq!(lines(&w.admin.get_data().await).len(), 1, "a refused choice leaves the line");
    assert!(!w.saved.has_changed().unwrap());
}

#[tokio::test]
async fn a_link_whose_two_choices_are_both_present_is_an_error_line() {
    let mut w = world(&answering()).await;
    w.seed(vec![entry(1, VIDEO, Kind::Video), entry(2, LIST, Kind::Playlist)]).await;
    let d = w.probe_all(BOTH).await;
    let line = &lines(&d)[0];
    assert_eq!((line["state"].clone(), line["code"].clone()), (json!("error"), json!("already_present")));
}

#[tokio::test]
async fn a_recognised_duplicate_is_an_error_line() {
    let mut w = world(&answering()).await;
    w.seed(vec![entry(1, VIDEO, Kind::Video)]).await;
    let d = w.probe_all(VIDEO).await;
    let line = &lines(&d)[0];
    assert_eq!((line["state"].clone(), line["code"].clone()), (json!("error"), json!("already_present")));
    assert_eq!(w.rows().await, [(1, VIDEO.to_string())]);
    assert!(!w.saved.has_changed().unwrap(), "nothing ticked");
}

#[tokio::test]
async fn the_same_link_twice_in_one_send_is_added_once() {
    let mut w = world(&answering()).await;
    let d = w.probe_all(&format!("{VIDEO}\n{VIDEO}")).await;
    assert_eq!(w.rows().await, [(1, VIDEO.to_string())]);
    let results = lines(&d);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["code"], "already_present");
}

#[tokio::test]
async fn the_256th_is_a_table_full_line() {
    let mut w = world(&answering()).await;
    // 255 distinct videos: an 11-character id each.
    let rows: Vec<Entry> = (1..=255u8).map(|i| entry(i, &format!("https://www.youtube.com/watch?v=video{i:06}"), Kind::Video)).collect();
    w.seed(rows).await;
    let d = w.probe_all(VIDEO).await;
    let line = &lines(&d)[0];
    assert_eq!((line["state"].clone(), line["code"].clone()), (json!("error"), json!("table_full")));
    assert_eq!(w.entries.read().await.entry.len(), 255);
    assert!(!w.saved.has_changed().unwrap());
}

#[tokio::test]
async fn the_255th_row_is_accepted() {
    let mut w = world(&answering()).await;
    let rows: Vec<Entry> = (1..=254u8).map(|i| entry(i, &format!("https://www.youtube.com/watch?v=video{i:06}"), Kind::Video)).collect();
    w.seed(rows).await;
    let d = w.probe_all(VIDEO).await;
    assert!(lines(&d).is_empty(), "an added link's line goes: {d:?}");
    assert_eq!(w.entries.read().await.entry.len(), 255);
}

#[tokio::test]
async fn a_dismissed_pending_line_is_not_added() {
    let mut w = world(&format!("sleep 1\n{}", answering())).await;
    w.op(json!({ "op": "probe", "text": VIDEO })).await.unwrap();
    let id = w.admin.get_data().await["probe"]["results"][0]["id"].clone();
    w.op(json!({ "op": "dismiss", "line": id })).await.unwrap();
    assert_eq!(lines(&w.admin.get_data().await), Vec::<Value>::new(), "gone at once");
    w.until("probe done", |d| d["probe"]["running"] == false).await;
    assert!(w.rows().await.is_empty(), "the answer that came after added nothing");
    assert_eq!(lines(&w.admin.get_data().await), Vec::<Value>::new());
    // An id already gone is no error.
    w.op(json!({ "op": "dismiss", "line": id })).await.unwrap();
}

#[tokio::test]
async fn an_error_line_is_dismissed() {
    let mut w = world("exit 1").await;
    let d = w.probe_all("not a link").await;
    let id = lines(&d)[0]["id"].clone();
    w.op(json!({ "op": "dismiss", "line": id })).await.unwrap();
    assert_eq!(lines(&w.admin.get_data().await), Vec::<Value>::new());
}

#[tokio::test]
async fn a_second_send_while_probing_is_queued() {
    let mut w = world(&format!("sleep 1\n{}", answering())).await;
    w.op(json!({ "op": "probe", "text": VIDEO })).await.unwrap();
    let d = w.until("probing", |d| d["probe"]["results"][0]["state"] == "probing").await;
    assert_eq!(d["probe"]["running"], true);
    w.op(json!({ "op": "probe", "text": OTHER })).await.unwrap();
    let d = w.admin.get_data().await;
    let results = lines(&d);
    assert_eq!(results.len(), 2);
    assert_eq!((results[1]["line"].clone(), results[1]["state"].clone()), (json!(OTHER), json!("pending")));
    assert_ne!(results[0]["id"], results[1]["id"]);
    w.until("both added", |d| d["entries"].as_array().unwrap().len() == 2 && d["probe"]["running"] == false).await;
    assert_eq!(w.rows().await, [(1, VIDEO.to_string()), (2, OTHER.to_string())], "in the order sent");
}

#[tokio::test]
async fn a_failed_write_leaves_an_error_line() {
    let mut w = world(&answering()).await;
    std::fs::create_dir(w.data.join("entries.toml")).unwrap();
    let d = w.probe_all(VIDEO).await;
    let line = &lines(&d)[0];
    assert_eq!((line["state"].clone(), line["code"].clone()), (json!("error"), json!("save_failed")));
    assert!(w.rows().await.is_empty());
}

#[tokio::test]
async fn a_failing_tool_is_a_line_error_with_its_last_line() {
    let mut w = world("echo 'ERROR: Video unavailable' >&2; exit 1").await;
    let d = w.probe_all(VIDEO).await;
    let line = &d["probe"]["results"][0];
    assert_eq!((line["state"].clone(), line["code"].clone()), (json!("error"), json!("failed")));
    assert!(line["detail"].as_str().unwrap().contains("Video unavailable"));
}

/// What the plugin itself wrote reaches the page as a code, never as English
/// behind "yt-dlp: ": a silent exit, the guard's refusal of a name that
/// resolved locally.
#[tokio::test]
async fn the_plugins_own_probe_failures_reach_the_page_as_codes() {
    let mut w = world("exit 1").await;
    let d = w.probe_all(VIDEO).await;
    let line = &d["probe"]["results"][0];
    assert_eq!((line["code"].clone(), line["detail"].clone()), (json!("exited"), json!("exit status: 1")));

    let refused = "echo 'ERROR: [generic] Unable to download webpage: [Errno 13] local network refused: 10.0.0.7' >&2; exit 1";
    let mut w = world(refused).await;
    let d = w.probe_all("https://router.example/x").await;
    let line = &d["probe"]["results"][0];
    assert_eq!((line["code"].clone(), line["detail"].clone()), (json!("local_network"), json!("10.0.0.7")));
}

#[tokio::test]
async fn too_many_links_and_no_links_are_refused() {
    let mut w = world("exec sleep 10").await;
    let many = (0..=MAX_LINKS).map(|_| VIDEO).collect::<Vec<_>>().join("\n");
    assert_eq!(key_of(w.op(json!({ "op": "probe", "text": many })).await), "too_many_links");
    assert_eq!(key_of(w.op(json!({ "op": "probe", "text": "  \n " })).await), "no_links");
    assert_eq!(lines(&w.admin.get_data().await), Vec::<Value>::new(), "a refused send adds no line");
}

// ---- the table's operations -------------------------------------------------

const OTHER: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

impl World {
    /// Puts a table in place as it would be after earlier changes: the file
    /// and the memory, no notification.
    async fn seed(&mut self, rows: Vec<Entry>) {
        let table = Entries { entry: rows };
        table.save(&self.data.join("entries.toml")).unwrap();
        *self.entries.write().await = table;
        self.saved.borrow_and_update();
    }

    /// Adds rows through the store, the way the probe task will.
    async fn add(&self, rows: Vec<Entry>) -> Result<(), Text> {
        self.admin
            .store
            .change(&self.admin.shared.probe, |table| {
                table.extend(rows);
                Ok(())
            })
            .await
    }

    async fn rows(&self) -> Vec<(u8, String)> {
        self.entries.read().await.entry.iter().map(|e| (e.preset, e.url.clone())).collect()
    }
}

async fn three(w: &mut World) {
    w.seed(vec![entry(1, VIDEO, Kind::Video), entry(2, LIST, Kind::Playlist), entry(3, OTHER, Kind::Video)]).await;
}

#[tokio::test]
async fn remove_renumbers_by_position() {
    let mut w = world("exit 1").await;
    three(&mut w).await;
    w.op(json!({ "op": "remove", "preset": 2, "url": LIST })).await.unwrap();
    assert_eq!(w.rows().await, [(1, VIDEO.to_string()), (2, OTHER.to_string())]);
    assert_eq!(Entries::load(&w.data.join("entries.toml")).unwrap(), *w.entries.read().await, "the disk is the memory");
    assert!(w.saved.has_changed().unwrap());
}

#[tokio::test]
async fn move_puts_the_preset_at_its_new_position() {
    let mut w = world("exit 1").await;
    three(&mut w).await;
    w.op(json!({ "op": "move", "preset": 3, "url": OTHER, "to": 1 })).await.unwrap();
    assert_eq!(w.rows().await, [(1, OTHER.to_string()), (2, VIDEO.to_string()), (3, LIST.to_string())]);
    assert_eq!(Entries::load(&w.data.join("entries.toml")).unwrap(), *w.entries.read().await);
    // Down as well, and out of range is refused with nothing changed.
    w.op(json!({ "op": "move", "preset": 1, "url": OTHER, "to": 3 })).await.unwrap();
    assert_eq!(w.rows().await, [(1, VIDEO.to_string()), (2, LIST.to_string()), (3, OTHER.to_string())]);
    for to in [0, 4] {
        assert_eq!(key_of(w.op(json!({ "op": "move", "preset": 1, "url": VIDEO, "to": to })).await), "bad_request");
    }
    assert_eq!(w.rows().await, [(1, VIDEO.to_string()), (2, LIST.to_string()), (3, OTHER.to_string())]);
}

#[tokio::test]
async fn rename_trims_and_refuses_blank() {
    let mut w = world("exit 1").await;
    three(&mut w).await;
    w.op(json!({ "op": "rename", "preset": 1, "url": VIDEO, "title": "  New  " })).await.unwrap();
    assert_eq!(w.entries.read().await.entry[0].title, "New");
    let r = w.op(json!({ "op": "rename", "preset": 1, "url": VIDEO, "title": "   " })).await;
    assert_eq!(key_of(r), "empty_title");
    assert_eq!(w.entries.read().await.entry[0].title, "New");
}

#[tokio::test]
async fn an_op_on_a_moved_preset_is_stale_and_changes_nothing() {
    let mut w = world("exit 1").await;
    w.seed(vec![entry(1, VIDEO, Kind::Video), entry(2, LIST, Kind::Playlist)]).await;
    let path = w.data.join("entries.toml");
    let (before_text, before_mtime) = (std::fs::read_to_string(&path).unwrap(), std::fs::metadata(&path).unwrap().modified().unwrap());
    let before_rows = w.rows().await;
    // Preset 1 is not LIST any more than preset 2 is VIDEO.
    assert_eq!(key_of(w.op(json!({ "op": "remove", "preset": 1, "url": LIST })).await), "stale");
    assert_eq!(key_of(w.op(json!({ "op": "move", "preset": 2, "url": VIDEO, "to": 1 })).await), "stale");
    assert_eq!(key_of(w.op(json!({ "op": "rename", "preset": 9, "url": VIDEO, "title": "x" })).await), "stale");
    assert_eq!(w.rows().await, before_rows);
    assert!(!w.saved.has_changed().unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before_text);
    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), before_mtime, "not rewritten");
}

#[tokio::test]
async fn a_failed_write_changes_nothing() {
    let mut w = world("exit 1").await;
    three(&mut w).await;
    let path = w.data.join("entries.toml");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let before = w.rows().await;
    assert_eq!(key_of(w.op(json!({ "op": "remove", "preset": 1, "url": VIDEO })).await), "save_failed");
    assert_eq!(w.rows().await, before);
    assert!(!w.saved.has_changed().unwrap());
}

#[tokio::test]
async fn concurrent_changes_lose_nothing() {
    let mut w = world("exit 1").await;
    three(&mut w).await;
    let (store, probe) = (&w.admin.store, &w.admin.shared.probe);
    let (renamed, removed) = tokio::join!(
        store.change(probe, |rows| {
            let at = super::store::find(rows, 1, VIDEO)?;
            rows[at].title = "Renamed".into();
            Ok(())
        }),
        store.change(probe, |rows| {
            let at = super::store::find(rows, 3, OTHER)?;
            rows.remove(at);
            Ok(())
        }),
    );
    renamed.unwrap();
    removed.unwrap();
    let rows = w.entries.read().await.entry.clone();
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].preset, rows[0].title.as_str()), (1, "Renamed"));
    assert_eq!(Entries::load(&w.data.join("entries.toml")).unwrap().entry, rows);
}

#[tokio::test]
async fn a_change_that_runs_does_not_hold_back_a_reader() {
    // `f` runs under the edit lock only: the table stays readable meanwhile.
    let mut w = world("exit 1").await;
    three(&mut w).await;
    let (entries, store, probe) = (w.entries.clone(), &w.admin.store, &w.admin.shared.probe);
    store
        .change(probe, |_| {
            assert!(entries.try_read().is_ok(), "the write lock is held while the edit runs");
            Ok(())
        })
        .await
        .unwrap();
}

/// A change queued behind one that still writes (the probe worker's, in the
/// background) used to wait for it without a deadline, then write under its
/// own: two deadlines of an exclusive `SetData`, past `GetData`'s ceiling.
#[tokio::test]
async fn a_change_that_cannot_take_the_lock_in_time_fails_and_changes_nothing() {
    let mut w = world("exit 1").await;
    three(&mut w).await;
    Arc::get_mut(&mut w.admin.store).unwrap().deadline = Duration::from_millis(200);
    let path = w.data.join("entries.toml");
    let (before_text, before_rows) = (std::fs::read_to_string(&path).unwrap(), w.rows().await);
    // Another change holds the lock, and keeps it.
    let _held = w.admin.store.edit.clone().lock_owned().await;
    let started = Instant::now();
    let r = tokio::time::timeout(Duration::from_secs(3), w.op(json!({ "op": "remove", "preset": 1, "url": VIDEO })))
        .await
        .expect("the change waited for the lock past its deadline");
    assert_eq!(key_of(r), "save_failed");
    assert!(started.elapsed() < Duration::from_secs(1), "took {:?}", started.elapsed());
    assert_eq!(w.rows().await, before_rows);
    assert!(!w.saved.has_changed().unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before_text);
}

/// A write that outlived its deadline still ends later. It used to release
/// the lock when the deadline passed: the next change then wrote before it,
/// and the late write put an older table on disk than the one in memory.
#[tokio::test]
async fn a_write_that_outlived_its_deadline_keeps_the_lock_until_it_ends() {
    let mut w = world("exit 1").await;
    three(&mut w).await;
    // The first write is held on its blocking thread until the test lets it go.
    let (release, held) = std::sync::mpsc::channel::<()>();
    let held = Arc::new(Mutex::new(held));
    let first = Arc::new(AtomicBool::new(true));
    {
        let store = Arc::get_mut(&mut w.admin.store).unwrap();
        store.deadline = Duration::from_millis(300);
        store.before_write = Some(Arc::new(move || {
            if first.swap(false, Ordering::SeqCst) {
                let _ = held.lock().unwrap().recv();
            }
        }));
    }
    let before = w.rows().await;
    assert_eq!(key_of(w.op(json!({ "op": "remove", "preset": 1, "url": VIDEO })).await), "save_failed");
    // The late write still holds the lock: the next change fails cleanly
    // instead of writing first and being overwritten.
    let r = w.op(json!({ "op": "rename", "preset": 1, "url": VIDEO, "title": "Renamed" })).await;
    assert_eq!(key_of(r), "save_failed", "a change was written while a late write still ran");
    assert_eq!(w.rows().await, before);
    assert_eq!(w.entries.read().await.entry[0].title, "t1");

    // Once it ends the lock is free, and the next change writes the memory's
    // table over the late one.
    release.send(()).unwrap();
    drop(w.admin.store.edit.clone().lock_owned().await);
    w.op(json!({ "op": "rename", "preset": 1, "url": VIDEO, "title": "Renamed" })).await.unwrap();
    assert_eq!(w.rows().await, before);
    assert_eq!(Entries::load(&w.data.join("entries.toml")).unwrap(), *w.entries.read().await, "the disk is the memory");
}

/// The playlist was probed, so added and cached, and the table is saved
/// again later in another order without being probed again: its cache stays.
#[tokio::test]
async fn a_cached_playlist_not_probed_this_session_keeps_its_cache_when_the_table_is_saved_again() {
    let mut w = world(&answering()).await;
    w.probe_all(LIST).await;
    let cached = ListCache::new(&w.data).load(LIST_ID).unwrap();
    assert_eq!(cached.len(), 12);

    // Changed again, nothing probed in between: the memory of the probe is gone.
    w.add(vec![entry(2, VIDEO, Kind::Video)]).await.unwrap();
    w.op(json!({ "op": "move", "preset": 2, "url": VIDEO, "to": 1 })).await.unwrap();
    assert_eq!(w.rows().await, [(1, VIDEO.to_string()), (2, LIST.to_string())]);
    assert_eq!(ListCache::new(&w.data).load(LIST_ID), Some(cached));
}

#[tokio::test]
async fn a_change_notifies_the_source_and_survives_a_restart() {
    let w = world("exit 1").await;
    w.add(vec![entry(2, VIDEO, Kind::Video)]).await.unwrap();
    assert!(w.saved.has_changed().unwrap(), "the source half is told");
    assert_eq!(Entries::load(&w.data.join("entries.toml")).unwrap().entry.len(), 1);
    let d = w.admin.get_data().await;
    assert_eq!(d["entries"][0]["preset"], 1, "numbered by position");
}

#[tokio::test]
async fn a_playlist_that_was_never_probed_is_saved_without_a_cache() {
    let w = world(&answering()).await;
    w.add(vec![entry(1, LIST, Kind::Playlist)]).await.unwrap();
    assert!(ListCache::new(&w.data).load(LIST_ID).is_none());
}

// ---- downloads and targets --------------------------------------------------

const MOUNTED: &str = "//nas/music /mnt/ritornello/nas cifs rw,relatime 0 0\n//nas/music /mnt/ritornello/ro cifs ro 0 0\n";

#[tokio::test]
async fn only_a_writable_mounted_share_is_a_target() {
    let mut w = world("exit 1").await;
    write_roots(w._tmp.path(), vec![smb_root("nas", true), smb_root("ro", true), smb_root("locked", false)]);
    *w.mounts.lock().unwrap() = MOUNTED.to_string();
    w.op(json!({ "op": "list_targets" })).await.unwrap();
    let d = w.until("targets", |d| d["targets"] == json!(["nas"])).await;
    assert_eq!(d["last_target"], Value::Null);
}

/// At boot the share is mounted after this plugin starts: the page must see
/// it without a restart, and get_data must never be the one reading it.
#[tokio::test]
async fn a_stale_target_cache_is_refreshed_in_a_task_and_never_on_the_get_data_path() {
    let w = world_with("exit 1", Duration::ZERO).await;
    write_roots(w._tmp.path(), vec![smb_root("nas", true)]);
    *w.mounts.lock().unwrap() = MOUNTED.to_string();
    // Reading the mount table now takes half a second: a get_data that read
    // it itself would show.
    w.mounts_delay_ms.store(500, std::sync::atomic::Ordering::SeqCst);
    let first = quickly("get_data with nothing cached", w.admin.get_data()).await;
    assert_eq!(first["targets"], json!([]), "the cache is what it answers with");
    let second = quickly("get_data while the refresh runs", w.admin.get_data()).await;
    assert_eq!(second["targets"], json!([]));
    // And the refresh that get_data started lands by itself.
    w.until("the share appears", |d| d["targets"] == json!(["nas"])).await;
    // Later the share goes away: noticed by the next reads, no restart.
    *w.mounts.lock().unwrap() = String::new();
    w.until("the share is gone", |d| d["targets"] == json!([])).await;
}

/// A roots file that cannot be read for a moment says nothing about the
/// shares: the list the page had stays.
#[tokio::test]
async fn a_failed_read_of_the_shares_keeps_the_known_list() {
    let mut w = world_with("exit 1", Duration::ZERO).await;
    write_roots(w._tmp.path(), vec![smb_root("nas", true)]);
    *w.mounts.lock().unwrap() = MOUNTED.to_string();
    w.op(json!({ "op": "list_targets" })).await.unwrap();
    w.until("targets", |d| d["targets"] == json!(["nas"])).await;

    replace_roots_file(w._tmp.path(), "this is [not toml");
    // The cache is stale at once (max age zero): the next reads try again,
    // fail, and must not forget the share.
    for _ in 0..4 {
        w.admin.get_data().await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(w.admin.get_data().await["targets"], json!(["nas"]));

    // A file that is gone is a different thing: no roots declared, no share.
    std::fs::remove_file(w._tmp.path().join("files/media-roots.toml")).unwrap();
    w.op(json!({ "op": "list_targets" })).await.unwrap();
    w.until("no roots, no share", |d| d["targets"] == json!([])).await;
}

#[tokio::test]
async fn a_fresh_target_cache_is_not_read_again() {
    let mut w = world("exit 1").await;
    write_roots(w._tmp.path(), vec![smb_root("nas", true)]);
    *w.mounts.lock().unwrap() = MOUNTED.to_string();
    w.op(json!({ "op": "list_targets" })).await.unwrap();
    w.until("targets", |d| d["targets"] == json!(["nas"])).await;
    *w.mounts.lock().unwrap() = String::new();
    for _ in 0..5 {
        assert_eq!(w.admin.get_data().await["targets"], json!(["nas"]), "30 s have not passed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn the_last_target_is_remembered_and_dropped_when_gone() {
    let mut w = world("exit 1").await;
    write_roots(w._tmp.path(), vec![smb_root("nas", true)]);
    *w.mounts.lock().unwrap() = MOUNTED.to_string();
    w.op(json!({ "op": "list_targets" })).await.unwrap();
    w.until("targets", |d| d["targets"] == json!(["nas"])).await;
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video)];

    w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": { "root": "nas", "path": "rock/live" } }))
        .await
        .unwrap();
    let d = w.until("remembered", |d| d["last_target"] != Value::Null).await;
    assert_eq!(d["last_target"], json!({ "root": "nas", "path": "rock/live" }));
    let settings = std::fs::read_to_string(w.data.join("settings.toml")).unwrap();
    assert!(settings.contains("last_target"), "one settings file: {settings}");

    // The share goes away (unmounted): the page must not preselect it.
    *w.mounts.lock().unwrap() = String::new();
    w.op(json!({ "op": "list_targets" })).await.unwrap();
    let d = w.until("dropped", |d| d["targets"] == json!([])).await;
    assert_eq!(d["last_target"], Value::Null);

    // And it comes back with the share.
    *w.mounts.lock().unwrap() = MOUNTED.to_string();
    w.op(json!({ "op": "list_targets" })).await.unwrap();
    let d = w.until("back", |d| d["targets"] == json!(["nas"])).await;
    assert_eq!(d["last_target"], json!({ "root": "nas", "path": "rock/live" }));
}

#[tokio::test]
async fn a_download_is_queued_and_shows_in_the_jobs() {
    let mut w = world(&answering()).await;
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video)];
    w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": { "root": "nas", "path": "" } })).await.unwrap();
    let d = w.until("a job", |d| !d["jobs"].as_array().unwrap().is_empty()).await;
    assert_eq!(d["jobs"][0]["presets"], json!([1]));
    assert_eq!(key_of(w.op(json!({ "op": "download", "items": [], "target": { "root": "nas", "path": "" } })).await), "nothing_selected");
    assert_eq!(
        key_of(w.op(json!({ "op": "download", "items": [pick(1, VIDEO), pick(1, VIDEO)], "target": { "root": "nas", "path": "" } })).await),
        "duplicate_preset"
    );
}

/// Jobs are shown with codes for what the plugin wrote and raw text, as
/// `detail`, for what yt-dlp or the system said.
#[test]
fn a_reason_the_plugin_wrote_is_a_code_and_an_outside_voice_stays_raw() {
    use ritornello_plugin_web_streaming::download::VideoState;
    use ritornello_plugin_web_streaming::jobs::{Job, JobState, Row};
    let target = Target { root: "nas".into(), path: String::new() };
    let row = |state| Row { preset: 1, id: "x".into(), title: "t".into(), state, percent: None, notes: Vec::new() };
    let job = Job {
        id: 1,
        presets: vec![1],
        entries: Vec::new(),
        target,
        state: JobState::Failed(TargetError::NotMounted.to_string()),
        rows: vec![
            row(VideoState::Failed("ERROR: Video unavailable".into())),
            row(VideoState::Failed(reason::INTERRUPTED.into())),
            row(VideoState::Skipped(reason::UNAVAILABLE.into())),
            row(VideoState::Done),
        ],
        options: Default::default(),
    };
    let v = jobs_for_page(&[job]);
    assert_eq!(v[0]["detail"], json!({ "code": "not_mounted" }));
    assert_eq!(v[0]["rows"][0]["detail"], json!({ "code": "failed", "detail": "ERROR: Video unavailable" }));
    assert_eq!(v[0]["rows"][1]["detail"], json!({ "code": "interrupted" }));
    assert_eq!(v[0]["rows"][2]["detail"], json!({ "code": "unavailable" }));
    assert!(v[0]["rows"][3].get("detail").is_none());
}

/// A download of several presets says what it holds before their turn comes:
/// the page only showed "queued", and nothing of its content.
#[test]
fn a_job_tells_the_page_the_presets_it_has_not_reached() {
    use ritornello_plugin_web_streaming::download::VideoState;
    use ritornello_plugin_web_streaming::jobs::{Job, JobState, Row};
    let entry = |preset: u8, title: &str, kind, count| Entry {
        preset, url: format!("https://x/{preset}"), kind, title: title.into(), channel: None, count, site: None, identity: None,
    };
    let mut job = Job {
        id: 1,
        presets: vec![2, 5],
        entries: vec![entry(2, "One", Kind::Video, None), entry(5, "An album", Kind::Playlist, Some(80))],
        target: Target { root: "nas".into(), path: String::new() },
        state: JobState::Queued,
        rows: Vec::new(),
        options: Default::default(),
    };
    let one = json!({ "preset": 2, "title": "One", "kind": "video", "count": null });
    let album = json!({ "preset": 5, "title": "An album", "kind": "playlist", "count": 80 });
    assert_eq!(jobs_for_page(std::slice::from_ref(&job))[0]["unreached"], json!([one, album]));
    // Its turn come, a preset has its own rows.
    job.rows.push(Row { preset: 2, id: "x".into(), title: "One".into(), state: VideoState::Running, percent: None, notes: Vec::new() });
    assert_eq!(jobs_for_page(std::slice::from_ref(&job))[0]["unreached"], json!([album]));
    job.rows.push(Row { preset: 5, id: "y".into(), title: "Track".into(), state: VideoState::Pending, percent: None, notes: Vec::new() });
    let v = jobs_for_page(&[job]);
    assert!(v[0].get("unreached").is_none() && v[0].get("entries").is_none(), "{v}");
}

/// A real failure, end to end: the update runs (no python3 on this machine's
/// empty search path) and the page's data carries its code, not its English.
#[tokio::test]
async fn the_tool_error_reaches_the_page_as_a_code() {
    let mut w = world("exit 1").await;
    tokio::spawn(tool::schedule(w.admin.tool.clone()));
    w.op(json!({ "op": "update_tool", "force": false })).await.unwrap();
    let d = w.until("the update failed", |d| d["tool"]["error_code"]["code"] == "python3_missing").await;
    assert!(d["tool"].get("error").is_none(), "the English text stays out of the page's data");
    assert_eq!(d["tool"]["forceable"], false);
    assert!(d["tool"].get("runtime_error").is_none());
}

#[tokio::test]
async fn folders_of_an_unusable_share_come_back_as_an_error_not_a_hang() {
    let mut w = world("exit 1").await;
    write_roots(w._tmp.path(), vec![smb_root("nas", true)]);
    // Declared, but the kernel does not list it.
    w.op(json!({ "op": "list_dirs", "target": { "root": "nas", "path": "" } })).await.unwrap();
    let d = w.until("an answer", |d| d["explore"]["busy"] == false).await;
    assert_eq!(d["explore"]["error"]["code"], "not_mounted");
    w.op(json!({ "op": "list_dirs", "target": { "root": "ghost", "path": "" } })).await.unwrap();
    let d = w.until("an answer", |d| d["explore"]["busy"] == false).await;
    assert_eq!(d["explore"]["error"]["code"], "unknown_root");
    // `$` is never a folder name, whatever the page asks.
    *w.mounts.lock().unwrap() = MOUNTED.to_string();
    w.op(json!({ "op": "create_dir", "target": { "root": "nas", "path": "" }, "name": "a$b" })).await.unwrap();
    let d = w.until("an answer", |d| d["explore"]["busy"] == false).await;
    assert_eq!(d["explore"]["error"]["code"], "escapes");
}

// ---- the tool ---------------------------------------------------------------

#[tokio::test]
async fn the_channel_is_switched_in_the_settings_and_an_update_is_asked() {
    let mut w = world("exit 1").await;
    w.op(json!({ "op": "set_channel", "channel": "nightly" })).await.unwrap();
    let d = w.until("channel", |d| d["tool"]["channel"] == "nightly").await;
    assert_eq!(d["tool"]["updating"], true, "the switch asks for the new channel's release");
    assert!(std::fs::read_to_string(w.data.join("settings.toml")).unwrap().contains("nightly"));
}

#[tokio::test]
async fn the_capabilities_panel_says_what_is_missing() {
    // No python3 and no JavaScript runtime on this (empty) search path. On
    // armv7 the plugin installs its own node, on x86_64 its own deno: one is
    // on its way. Elsewhere nothing could help.
    for (arch, hopeless) in [("arm", false), ("x86_64", false), ("riscv64", true)] {
        let mut w = world_on("exit 1", Duration::from_secs(30), arch).await;
        w.op(json!({ "op": "reprobe" })).await.unwrap();
        let d = w.until("probed", |d| d["capabilities"]["checking"] == false && d["capabilities"]["apt_hint"] != Value::Null).await;
        let caps = &d["capabilities"];
        assert_eq!(caps["python3"], Value::Null);
        assert_eq!(caps["apt_hint"], "sudo apt install python3");
        assert_eq!(caps["js_runtime"], Value::Null);
        assert_eq!(caps["js_hopeless"], hopeless, "{arch}");
        assert_eq!(caps["js_runtime_unmaintained"], false, "{arch}");
        assert_eq!(caps["ffmpeg"], Value::Null);
        assert_eq!(caps["ffmpeg_hint"], "sudo apt install ffmpeg");
    }
}

// ---- format, cover and names -------------------------------------------------

#[tokio::test]
async fn mp3_is_refused_without_ffmpeg_whatever_the_page_sent() {
    let mut w = world("exit 1").await;
    w.op(json!({ "op": "reprobe" })).await.unwrap();
    w.until("probed", |d| d["capabilities"]["ffmpeg_hint"] != Value::Null).await;
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video)];
    let target = json!({ "root": "nas", "path": "" });
    assert_eq!(key_of(w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": target, "format": "mp3" })).await), "ffmpeg_missing");
    assert!(w.admin.get_data().await["jobs"].as_array().unwrap().is_empty(), "nothing was queued");
    // m4a goes through: the site's own m4a needs no ffmpeg.
    w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": target, "format": "m4a" })).await.unwrap();
}

#[tokio::test]
async fn mp3_is_taken_once_ffmpeg_is_found() {
    let sys = tempfile::tempdir().unwrap();
    let ffmpeg = sys.path().join("ffmpeg");
    std::fs::write(&ffmpeg, "#!/bin/sh\necho 'ffmpeg version 7.1.1-1+b1 Copyright (c) 2000-2025 the FFmpeg developers'\n").unwrap();
    std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut w = world_searching("exit 1", Duration::from_secs(30), "arm", vec![sys.path().into()]).await;
    w.op(json!({ "op": "reprobe" })).await.unwrap();
    let d = w.until("probed", |d| d["capabilities"]["ffmpeg"] != Value::Null).await;
    assert_eq!(d["capabilities"]["ffmpeg"], "7.1.1-1+b1");
    assert_eq!(d["capabilities"]["ffmpeg_hint"], Value::Null);
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video)];
    w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": { "root": "nas", "path": "" }, "format": "mp3" })).await.unwrap();
}

/// A world whose machine probe found an ffmpeg (a script that only says its
/// version).
async fn world_with_ffmpeg(tool_body: &str) -> (World, tempfile::TempDir) {
    let sys = tempfile::tempdir().unwrap();
    let ffmpeg = sys.path().join("ffmpeg");
    std::fs::write(&ffmpeg, "#!/bin/sh\necho 'ffmpeg version 7.1.1-1+b1 Copyright (c) 2000-2025 the FFmpeg developers'\n").unwrap();
    std::fs::set_permissions(&ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut w = world_searching(tool_body, Duration::from_secs(30), "arm", vec![sys.path().into()]).await;
    w.op(json!({ "op": "reprobe" })).await.unwrap();
    w.until("probed", |d| d["capabilities"]["ffmpeg"] != Value::Null).await;
    (w, sys)
}

#[tokio::test]
async fn a_cut_is_refused_without_ffmpeg_and_nothing_is_queued() {
    let mut w = world("exit 1").await;
    w.op(json!({ "op": "reprobe" })).await.unwrap();
    w.until("probed", |d| d["capabilities"]["ffmpeg_hint"] != Value::Null).await;
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video)];
    let target = json!({ "root": "nas", "path": "" });
    let cut = json!({ "op": "download", "items": [pick(1, VIDEO)], "target": target, "trims": { "1": { "start_ms": 10000, "end_ms": 70000 } } });
    assert_eq!(key_of(w.op(cut).await), "trim_needs_ffmpeg");
    assert!(w.admin.get_data().await["jobs"].as_array().unwrap().is_empty(), "nothing was queued");
    // A "cut" that keeps everything is none, and needs nothing.
    w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": target, "trims": { "1": { "start_ms": 0 } } })).await.unwrap();
}

#[tokio::test]
async fn a_cut_is_a_single_video_s_and_must_keep_something() {
    let (mut w, _sys) = world_with_ffmpeg("exit 1").await;
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video), entry(2, LIST, Kind::Playlist)];
    let target = json!({ "root": "nas", "path": "" });
    let refused = |trims: Value| json!({ "op": "download", "items": [pick(1, VIDEO), pick(2, LIST)], "target": target, "trims": trims });
    let r = w.op(refused(json!({ "2": { "end_ms": 60000 } }))).await;
    assert_eq!(key_of(r.clone()), "trim_playlist");
    assert_eq!(r.unwrap_err(), keyed_with("trim_playlist", "preset", 2));
    for empty in [json!({ "start_ms": 60000, "end_ms": 60000 }), json!({ "start_ms": 61000, "end_ms": 60000 }), json!({ "end_ms": 0 })] {
        assert_eq!(key_of(w.op(refused(json!({ "1": empty }))).await), "trim_empty", "{empty}");
    }
    assert!(w.admin.get_data().await["jobs"].as_array().unwrap().is_empty(), "nothing was queued");
    // Kept with the job, a whole "cut" and one of a preset not asked for
    // dropped (the playlist's included: it is not downloaded here).
    w.op(json!({
        "op": "download", "items": [pick(1, VIDEO)], "target": target,
        "trims": { "1": { "start_ms": 83000, "end_ms": 300000 }, "2": { "end_ms": 5000 } },
    }))
    .await
    .unwrap();
    w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": target, "trims": { "1": { "start_ms": 0 } } })).await.unwrap();
    let d = w.until("two jobs", |d| d["jobs"].as_array().unwrap().len() == 2).await;
    assert_eq!(d["jobs"][0]["options"]["trims"], json!({ "1": { "start_ms": 83000, "end_ms": 300000 } }));
    assert_eq!(d["jobs"][1]["options"].get("trims"), None);
}

#[tokio::test]
async fn a_fractional_cut_is_accepted_and_kept_with_the_job() {
    let (mut w, _sys) = world_with_ffmpeg("exit 1").await;
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video)];
    let target = json!({ "root": "nas", "path": "" });
    w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": target, "trims": { "1": { "start_ms": 90250, "end_ms": 300000 } } })).await.unwrap();
    let d = w.until("a job", |d| d["jobs"].as_array().unwrap().len() == 1).await;
    assert_eq!(d["jobs"][0]["options"]["trims"], json!({ "1": { "start_ms": 90250, "end_ms": 300000 } }));
}

#[tokio::test]
async fn the_choices_go_with_the_job_and_the_format_and_cover_are_remembered() {
    let mut w = world(&answering()).await;
    let d = w.admin.get_data().await;
    assert_eq!((d["last_format"].clone(), d["last_cover"].clone()), (json!("original"), json!("separate")), "the defaults");
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video), entry(2, LIST, Kind::Playlist)];
    w.op(json!({
        "op": "download", "items": [pick(1, VIDEO), pick(2, LIST)], "target": { "root": "nas", "path": "" },
        "format": "m4a", "cover": "embedded", "names": { "1": "Mine", "2": "Theirs" },
    }))
    .await
    .unwrap();
    let d = w.until("remembered", |d| d["last_format"] == "m4a").await;
    assert_eq!(d["last_cover"], "embedded");
    assert_eq!(d["jobs"][0]["options"], json!({ "format": "m4a", "cover": "embedded", "names": { "1": "Mine", "2": "Theirs" } }));
    let settings = std::fs::read_to_string(w.data.join("settings.toml")).unwrap();
    assert!(settings.contains("last_format") && settings.contains("last_cover"), "{settings}");
    // A request of an older page, without any of them: the defaults.
    w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": { "root": "nas", "path": "" } })).await.unwrap();
    let d = w.until("second job", |d| d["jobs"].as_array().unwrap().len() == 2).await;
    assert_eq!(d["jobs"][1]["options"], json!({ "format": "original", "cover": "separate" }));
}

#[tokio::test]
async fn the_names_a_download_would_give_are_served_without_any_network() {
    let w = world("exec sleep 10").await;
    let mut odd = entry(2, LIST, Kind::Playlist);
    odd.title = "a/b: $x".into();
    let mut blank = entry(3, VIDEO, Kind::Video);
    blank.title = "..".into();
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video), odd, blank];
    let d = quickly("get_data", w.admin.get_data()).await;
    assert_eq!(d["default_names"], json!({ "1": "t1", "2": "a_b_ _x", "3": "jNQXAC9IVRw" }));
}

#[tokio::test]
async fn an_unknown_op_is_a_keyed_refusal() {
    let mut w = world("exit 1").await;
    assert_eq!(key_of(w.op(json!({ "op": "explode" })).await), "bad_request");
}

#[tokio::test]
async fn the_admin_serves_its_two_assets() {
    let w = world("exit 1").await;
    assert!(w.admin.asset("ui.js").is_some() && w.admin.asset("ui.css").is_some());
    assert!(w.admin.asset("other").is_none());
}

#[test]
fn the_english_catalogue_has_every_message_the_page_derives_from_a_code() {
    let en = ritornello_i18n::try_parse(ritornello_plugin_web_streaming::WEB_STREAMING_EN).unwrap();
    for code in [
        "not_a_url", "foreign_host", "no_media", "live_stream", "tool_missing", "timeout", "failed", "unknown_root",
        "not_writable", "not_mounted", "escapes", "unresponsive", "io", "wrong_kind", "unavailable", "invalid_id",
        "timed_out", "interrupted", "job_lost", "no_such_preset", "preset_no_playlist", "preset_no_video",
        "bad_entry", "failed_silent", "exited", "local_network", "already_present", "table_full", "save_failed",
    ] {
        assert!(en.contains_key(&format!("fault_{code}")), "fault_{code}");
    }
    for code in [
        "busy", "python3_missing", "python3_unusable", "fetch", "refused_bad_signature", "refused_not_listed",
        "refused_mismatch", "rollback_older", "rollback_other_build", "rollback_unreadable", "install",
    ] {
        assert!(en.contains_key(&format!("update_{code}")), "update_{code}");
    }
    assert!(en["fault_live_stream"].contains("live streams are not supported"));
}

/// The page is served the last failed playback the wrapper recorded, as it
/// was written, and nothing before there is one.
#[tokio::test]
async fn the_last_failed_playback_is_served_to_the_page() {
    let w = world("exit 1").await;
    assert_eq!(quickly("get_data", w.admin.get_data()).await["last_failure"], Value::Null);
    let record = json!({"time": 1730000000.5, "host": "www.youtube.com", "code": "ytdlp_failed", "detail": "ERROR: gone"});
    std::fs::write(w.data.join(ritornello_plugin_web_streaming::playfail::FILE), record.to_string()).unwrap();
    assert_eq!(quickly("get_data", w.admin.get_data()).await["last_failure"], record);
}

/// The page's "Clear" on the last failure: gone from the next read, and a
/// second press (nothing left to clear) is not an error.
#[tokio::test]
async fn the_last_failed_playback_can_be_cleared_from_the_page() {
    let mut w = world("exit 1").await;
    let record = json!({"time": 1730000000.5, "host": "www.youtube.com", "code": "no_formats", "detail": ""});
    std::fs::write(w.data.join(ritornello_plugin_web_streaming::playfail::FILE), record.to_string()).unwrap();
    assert_eq!(quickly("get_data", w.admin.get_data()).await["last_failure"], record);
    quickly("clear_failure", w.op(json!({ "op": "clear_failure" }))).await.unwrap();
    assert_eq!(quickly("get_data", w.admin.get_data()).await["last_failure"], Value::Null);
    quickly("clear_failure", w.op(json!({ "op": "clear_failure" }))).await.unwrap();
}

// ---- a download and a table that moves ---------------------------------------

#[tokio::test]
async fn a_download_keeps_what_was_picked_when_the_table_moves() {
    let mut w = world(&format!("cat '{}/video.json'", fixtures().display())).await;
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video)];
    // Every job held at its resolver, before it looks its presets up.
    let held = w.resolve_gate.clone().acquire_many_owned(RESOLVE_PERMITS).await.unwrap();
    w.op(json!({ "op": "download", "items": [pick(1, VIDEO)], "target": { "root": "nas", "path": "" } })).await.unwrap();
    // The preset goes before the job has looked at it.
    w.op(json!({ "op": "remove", "preset": 1, "url": VIDEO })).await.unwrap();
    assert!(w.entries.read().await.entry.is_empty());
    drop(held);
    let d = w.until("the job is over", |d| d["jobs"][0]["state"] == "done" || d["jobs"][0]["state"] == "failed").await;
    let rows = d["jobs"][0]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{d}");
    assert_eq!(rows[0]["id"], "jNQXAC9IVRw", "the job names the video that was picked, not NO_SUCH_PRESET: {d}");
    assert!(d["jobs"][0].get("entries").is_none(), "the snapshot is the job's own, not the page's");
}

#[tokio::test]
async fn a_download_of_a_moved_preset_is_stale() {
    let mut w = world(&answering()).await;
    w.entries.write().await.entry = vec![entry(1, VIDEO, Kind::Video), entry(2, LIST, Kind::Playlist)];
    let target = json!({ "root": "nas", "path": "" });
    // The page drew preset 1 as the list: the table moved since.
    assert_eq!(key_of(w.op(json!({ "op": "download", "items": [pick(1, LIST)], "target": target })).await), "stale");
    // One stale pick refuses the lot.
    assert_eq!(
        key_of(w.op(json!({ "op": "download", "items": [pick(2, LIST), pick(1, LIST)], "target": target })).await),
        "stale"
    );
    assert!(w.admin.get_data().await["jobs"].as_array().unwrap().is_empty(), "no job was queued");
}

// ---- a playlist's range follows the list as last read -----------------------

impl World {
    /// Counts the writes of `entries.toml` the store makes from now on.
    fn count_writes(&mut self) -> Arc<std::sync::atomic::AtomicUsize> {
        let writes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = writes.clone();
        Arc::get_mut(&mut self.admin.store).unwrap().before_write = Some(Arc::new(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        }));
        writes
    }
}

/// A video, a playlist read with two videos (numbers 2 and 3), a video
/// (number 4).
async fn video_list_video(w: &mut World) {
    w.seed(vec![
        entry(1, VIDEO, Kind::Video),
        Entry { count: Some(2), ..entry(2, LIST, Kind::Playlist) },
        entry(3, OTHER, Kind::Video),
    ])
    .await;
}

#[tokio::test]
async fn a_refresh_that_grows_a_list_moves_the_rows_after_it() {
    let mut w = world("exit 1").await;
    video_list_video(&mut w).await;
    let writes = w.count_writes();
    assert_eq!(w.admin.store.set_playlist_count(LIST_ID, 4).await, Ok(true));
    let disk = Entries::load(&w.data.join("entries.toml")).unwrap();
    assert_eq!(disk.entry[1].count, Some(4), "the new count is on disk");
    assert_eq!(disk, *w.entries.read().await, "the disk is the memory");
    let layout = ritornello_plugin_web_streaming::numbering::layout(&disk);
    assert_eq!(layout.span(2).unwrap().first, 6, "the video after the list moved from 4 to 6");
    assert_eq!(writes.load(Ordering::SeqCst), 1, "written once");
    assert!(w.saved.has_changed().unwrap(), "the source half is told");
    assert_eq!(w.rows().await, [(1, VIDEO.to_string()), (2, LIST.to_string()), (3, OTHER.to_string())], "ranks unmoved");
}

#[tokio::test]
async fn a_refresh_that_changes_nothing_writes_nothing() {
    let mut w = world("exit 1").await;
    video_list_video(&mut w).await;
    let path = w.data.join("entries.toml");
    let (text, mtime) = (std::fs::read_to_string(&path).unwrap(), std::fs::metadata(&path).unwrap().modified().unwrap());
    let writes = w.count_writes();
    // The same count, and a list the table does not hold.
    assert_eq!(w.admin.store.set_playlist_count(LIST_ID, 2).await, Ok(false));
    assert_eq!(w.admin.store.set_playlist_count("PLnotintable", 9).await, Ok(false));
    assert_eq!(writes.load(Ordering::SeqCst), 0, "no write");
    assert!(!w.saved.has_changed().unwrap(), "no tick");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), mtime);
}

#[tokio::test]
async fn the_probe_counts_playable_videos_only() {
    let with_unavailable = fixtures().join("playlist-with-unavailable.json");
    let mut w = world(&format!("cat '{}'", with_unavailable.display())).await;
    w.probe_all(LIST).await;
    let rows = w.entries.read().await.entry.clone();
    assert_eq!(rows.len(), 1);
    // Seven entries, three of them private or deleted.
    assert_eq!(rows[0].count, Some(4));
}
