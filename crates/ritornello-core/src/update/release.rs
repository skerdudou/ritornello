//! What a GitHub release says about itself.
//!
//! Every function here is pure and reads a string: the network lives in
//! `download`. That split is what lets the shapes that actually break — an
//! asset name off convention, a rate-limit page instead of JSON, a release
//! that does not exist yet — be tested without a socket.
//!
//! **The release describes itself, and the core embeds no catalogue.** The
//! list of official plugins comes from the asset names, a plugin's
//! `plugins.toml` line comes from inside its archive, and whether it can be
//! installed from the UI is read off the archive's contents. A core has no
//! business knowing the composition of a version it is not.

use serde::Deserialize;
use std::collections::BTreeMap;

/// Fixed at compile time, never read from a configuration file.
///
/// This is the authenticity anchor of the whole feature: HTTPS to GitHub, for
/// this repository and no other. A configurable repository would turn a
/// compromise of the unprivileged core into a compromise of what gets
/// installed.
pub const REPO: &str = "skerdudou/ritornello";

/// The name the release-wide catalogue asset is published under.
///
/// Recognised by literal equality, exactly like `SHA256SUMS`: it is not an
/// archive, and `classify_asset` must answer `None` for it.
pub const CATALOGUE_ASSET: &str = "catalogue.json";

/// The name the release-wide install inventory is published under, the one
/// `ritornello-install` reads. Recognised the same way, and no archive
/// either.
pub const INVENTORY_ASSET: &str = "inventory.json";

/// The architecture label this binary's archives carry.
///
/// Chosen by the compiler rather than probed at runtime: a binary that
/// downloads for an architecture other than its own is a binary that will not
/// start, and the mistake is not detectable at the moment it is made.
pub const ARCH: &str = if cfg!(target_arch = "arm") {
    "armv7"
} else if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x86_64"
};

/// The closed set of architecture labels an archive name may carry — every
/// value `ARCH` can ever be, on any device, not only this one's own.
///
/// A language pack carries **none** of them: it is text, not a binary, so no
/// name it can legitimately take ends in one of these labels. That is what
/// makes this set device-independent where `ARCH` alone is not — the same
/// archive name must classify identically whichever device reads it, since
/// this whole delivery scheme rests on every device seeing the same
/// catalogue (`differs` compares by equality, never by order, for the same
/// reason). A guard written against `ARCH` alone would refuse
/// `ritornello-lang-fr-0.2.1-arm64.tar.gz` only on an `arm64` device and
/// silently accept it as a pack named "fr" at version "0.2.1-arm64" on an
/// `armv7` one — a name-dependent rule turned into a device-dependent one,
/// which produces a bug report nobody else can reproduce.
pub const ARCHES: [&str; 3] = ["armv7", "arm64", "x86_64"];

/// GitHub requires a User-Agent and answers 403 without one. Same convention
/// as the six other outbound clients in this repository.
pub const USER_AGENT: &str = concat!(
    "ritornello/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/skerdudou/ritornello)"
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

/// What one asset offers, once its name has been read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    Core,
    Plugin(String),
    /// A language pack: the language it carries. **No architecture** -- it
    /// is text, and publishing the same bytes three times over would be a
    /// lie about what a pack is. That is also why the release workflow
    /// builds packs in a job of its own rather than inside the per-arch
    /// matrix, where three runs would collide on one file name.
    LanguagePack(String),
    /// Every plugin at once. Never used by the updater — it installs component
    /// by component so a failure names one thing — but recognised so it is not
    /// mistaken for a plugin.
    Bundle,
    /// A plugin's companion (`crate::plugins::COMPANIONS`): the companion's
    /// own name, `files-mount` today. **Never a row and never placed from
    /// here** — only `ritornello-install` places a companion — but its
    /// version is what decides whether the plugin it ships with may be
    /// updated from the web UI (`update::companion_allows`), so the fold keeps
    /// it like any other component.
    Companion(String),
}

/// The endpoint listing releases, newest first, one page.
///
/// The list and not "latest": a release carries only the components whose
/// version moved, so the newest one does not describe a component that did not
/// change. Folding the list is what recovers the current version of every
/// component — and the catalogue of what exists at all.
///
/// One hundred is the API's maximum for a single page, and the depth this
/// feature accepts: a component not published in the last hundred deliveries
/// would drop out of the catalogue. Written down rather than suffered.
///
/// **The one seam this endpoint has, and it does not reach a shipped
/// device.** Every earlier task that wrote a test against `check()` left
/// this function untouched and said so in a comment (see `update::mod`'s
/// `Job::InstallLanguage` arm), because there was no way to drive the real
/// worker end to end without addressing the real GitHub host. Task 14 (the
/// e2e journey) needed exactly that: an uninstalled language pack actually
/// offered, actually downloaded, through the real `POST /api/languages/
/// {language}` route rather than a `Checked` built by hand. `TEST_RELEASES_URL_ENV`
/// is that seam, and it is drawn as narrowly as this problem allows:
/// - `#[cfg(debug_assertions)]` means the branch below is not merely
///   inactive in a release build, it is **absent from the compiled binary**
///   — the same guarantee `REPO` itself relies on, extended to this one
///   override rather than contradicted by it. `deploy/build.sh`'s shipped
///   artifact is `cross build --release`, and `scripts/package-release.sh`
///   only ever packages a `target/<triple>/release` binary; neither can
///   read this variable because neither contains the code that would.
/// - It overrides the **list endpoint only**. Every URL `check()` reaches
///   afterwards — an archive, its `SHA256SUMS` — comes from the parsed
///   response itself (`Published::url`/`checksums_url`), so a test fixture
///   only ever has to control the one address it is read from, not every
///   address it names.
/// - It cannot touch `releases_url_for`, so a third-party plugin's own
///   repository is still read exactly where its manifest announced it.
#[cfg(debug_assertions)]
pub const TEST_RELEASES_URL_ENV: &str = "RITORNELLO_TEST_RELEASES_URL";

pub fn releases_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var(TEST_RELEASES_URL_ENV) {
        return url;
    }
    releases_url_for(REPO)
}

/// The same endpoint, for any `owner/repo`.
///
/// The one place a repository other than `REPO` is ever addressed, and it is
/// reached only for a plugin that **announced** that repository — a fact
/// derived from the binary's own manifest, not from anything an operator or a
/// page can set. `REPO` stays the anchor for the core and for every official
/// plugin; this is what lets a third-party plugin be checked against the
/// repository it actually came from instead of against ours, where it would
/// be answered a 404 or, worse, an official archive of the same name.
///
/// Still `https://api.github.com/repos/…`: the host is fixed here, and
/// `parse_repo_url` is what refuses anything that is not a GitHub URL, so no
/// announced string can redirect this request elsewhere.
pub fn releases_url_for(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases?per_page=100")
}

/// `owner/repo` out of a GitHub project URL, or nothing.
///
/// The exact prefix `https://github.com/`, a trailing `/` and a `.git` suffix
/// dropped, and **exactly two** non-empty segments. Anything else is left
/// alone rather than guessed at: the updater speaks one API, and a GitLab URL
/// turned into a GitHub path would produce a 404 the operator has no way to
/// interpret.
///
/// Strict on the prefix on purpose — `https://evil.example/github.com/a/b`
/// contains our host name and is not it, and this function is what decides
/// which host a request is about to be sent to.
///
/// Each segment is also held to GitHub's own charset. The host cannot move —
/// `releases_url_for` writes `api.github.com` itself — but the pair is
/// **interpolated into the path**, so without this a segment carrying `..`,
/// `?` or `#` would address a different endpoint on that host:
/// `https://github.com/a/..` would become `/repos/a/../releases?…`, which
/// normalises to `/repos/releases?…`. Nothing today acts on such an answer
/// (it is not a release list, so the check moves on), and that is precisely
/// the kind of "harmless for now" a whitelist costs one line to close.
pub fn parse_repo_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://github.com/")?;
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, repo) = rest.split_once('/')?;
    if !is_repo_segment(owner, OWNER_MAX) || !is_repo_segment(repo, REPO_NAME_MAX) {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

/// GitHub's own ceilings on the two halves of `owner/repo`: an account name
/// is at most 39 characters, a repository name at most 100.
const OWNER_MAX: usize = 39;
const REPO_NAME_MAX: usize = 100;

/// One segment of a GitHub `owner/repo`: non-empty, no longer than `max`,
/// `[A-Za-z0-9_.-]`, and not made of dots alone — `.` and `..` pass the
/// charset and are path traversal.
///
/// **The length is bounded too**, at GitHub's own limits. Without it the
/// sources route accepted an `owner/repo` as long as a request body may be,
/// sixteen times over: each stored in `state.json`, read back on every boot
/// and interpolated into a URL on every check — for names no repository can
/// carry.
fn is_repo_segment(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        && !s.bytes().all(|b| b == b'.')
}

/// Where a plugin's binary comes from, decided from the one thing that knows:
/// its own announcement.
///
/// **The comparison is made on the parsed pair, never on the raw string.**
/// `[workspace.package]` sets `repository` to the full URL
/// `https://github.com/skerdudou/ritornello`, which every plugin crate
/// inherits, while `REPO` is `skerdudou/ritornello`. A direct string
/// comparison between the two can never be equal, so it would classify all ten
/// official plugins as third-party — the core would go asking GitHub for a
/// "third-party" release of its own plugins, and the majority path would be
/// the broken one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// Announced no repository at all: a plugin whose manifest names none, one
    /// predating the field, **or one that has not announced anything yet** —
    /// switched off, dead, its binary absent, or not installed at all.
    ///
    /// **Treated as one of ours**, and that is a decision rather than a
    /// fall-through: the last three cases are the ordinary state of every row
    /// the page offers an *Install* button for, and a component judged against
    /// nothing has no offered version, so it could never be installed at all.
    /// See `state::component_offers`, where `Unknown` joins `Ours`, and
    /// `docs/plugins.md` for what that means for a third-party author — one
    /// line in `Cargo.toml`.
    Unknown,
    /// Ours. The path all twelve official plugins take.
    Ours,
    /// Another GitHub repository, addressable as `owner/repo`: its own
    /// releases decide this plugin's version.
    ThirdParty(String),
    /// A repository that is present and is **not** a GitHub URL this updater
    /// can address. Third-party, and not checkable.
    ///
    /// Deliberately not folded into `Ours`: that would let any string which
    /// fails to parse be adopted as official, which is the opposite of what
    /// failing to understand something should mean here.
    Foreign(String),
}

impl Origin {
    /// What the row shows as its repository, and `None` for a plugin this
    /// release is entitled to speak about.
    ///
    /// Derived here rather than stored beside the origin: two fields for one
    /// fact are two fields that can disagree.
    pub fn third_party_repo(&self) -> Option<String> {
        match self {
            Self::Unknown | Self::Ours => None,
            Self::ThirdParty(repo) => Some(repo.clone()),
            // The raw announced string, because there is no `owner/repo` to
            // show: the row must still name where the operator's binary claims
            // to come from.
            Self::Foreign(raw) => Some(raw.clone()),
        }
    }
}

/// Reads an announced repository. The single place that decision is made.
pub fn origin(announced: Option<&str>) -> Origin {
    let Some(raw) = announced else { return Origin::Unknown };
    match parse_repo_url(raw) {
        Some(repo) if repo == REPO => Origin::Ours,
        Some(repo) => Origin::ThirdParty(repo),
        None => Origin::Foreign(raw.to_string()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    /// ISO-8601 UTC, kept as text: it is only ever compared, and such
    /// timestamps sort chronologically as plain strings.
    pub published_at: String,
    pub assets: Vec<Asset>,
}

/// One component, as the fold found it: the newest published version, and
/// where to get it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub offer: Offer,
    /// The component's own version, read from the asset's name.
    pub version: String,
    pub url: String,
    pub size: u64,
    /// The release that carries this archive — not necessarily the newest one.
    pub release_tag: String,
    /// The `SHA256SUMS` of that same release, when it has one. The digest of
    /// an archive lives in the release that carries it.
    pub checksums_url: Option<String>,
    /// The `catalogue.json` of that same release, when it has one — the same
    /// shape and the same reason as `checksums_url` beside it: an optional
    /// per-release asset, recognised by name, and `None` is a normal state
    /// (every release published before this chantier has none).
    pub catalogue_url: Option<String>,
    /// The `inventory.json` of that same release, when it has one: what the
    /// core reads, for its own offer, to know which content each privileged
    /// file of its archive is (`update::privileged`). `None` refuses that
    /// offer from the page, it never waves it through.
    pub inventory_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleasesError {
    /// The body is not a list of releases. A failure to report, not a state.
    Unreadable,
    /// It parsed, and nothing in it is published. A state to display — "no
    /// release published" — and never a failure.
    NoRelease,
    /// It parsed, something **is** published, and every published release is a
    /// prerelease this device declined. A state to display, and a different
    /// sentence from `NoRelease`, because the two are not the same fact and
    /// only one of them has a switch that changes it.
    ///
    /// Worth a variant of its own because the confusion it removes is the
    /// expensive kind: an owner who publishes a beta and reads "no release
    /// published yet" has been told something false about the world, when
    /// what the device meant was "none for the channel you chose". The
    /// counterpart — only drafts — collapses into `NoRelease` and cannot be
    /// distinguished from here anyway: GitHub lists drafts to a reader with
    /// push access alone, and this core polls with no token.
    OnlyPrereleases,
}

#[derive(Deserialize)]
struct WireAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Deserialize)]
struct WireRelease {
    tag_name: String,
    /// Null on a draft, which is filtered out before this is read.
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<WireAsset>,
}

/// Whether this device is willing to be offered unfinished software.
///
/// A device asks for prereleases or it does not (`Settings`'
/// `update_prereleases`, off by default), and the answer applies to **every**
/// repository it reads — ours and each third-party one — because it states
/// this owner's appetite and not a fact about who publishes.
///
/// An enum and not the bare `bool` it comes from: `parse_releases(&body,
/// true)` at a call site says nothing, and there are two call sites that must
/// not drift apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Finished releases only — what an owner who never heard of this gets.
    Stable,
    /// Prereleases as well. Drafts are still dropped.
    WithPrereleases,
}

impl Channel {
    /// From the setting, so neither call site spells the mapping out itself.
    pub fn from_setting(prereleases: bool) -> Self {
        if prereleases {
            Self::WithPrereleases
        } else {
            Self::Stable
        }
    }
}
/// Whether a tag belongs to the installer's own publication channel: the
/// fixed release `installer`, or a numbered `installer-vX.Y.Z`.
///
/// Those releases hold the workstation installer, which no device ever
/// fetches. They are dropped by `parse_releases` before anything is counted:
/// published and never a prerelease, they would otherwise stand for "a final
/// release exists" and hide the honest `OnlyPrereleases` answer. Not a bare
/// `starts_with("installer")`: the rule is the two shapes this repository
/// publishes, so no unrelated tag is swallowed by a prefix.
fn is_installer_tag(tag: &str) -> bool {
    tag == "installer" || tag.starts_with("installer-v")
}


/// Which of a repository's releases this device will consider: **drafts
/// always dropped, prereleases dropped unless the owner asked for them**.
///
/// A draft is dropped whatever the channel, because the workflow creates one:
/// publishing is the green light, so nothing can leave before a human has
/// read the notes. That filter is belt and braces rather than the only guard
/// — GitHub lists drafts only to a reader with push access, and this core
/// polls with no token at all — and it is kept because the fold downstream
/// must never depend on which of the two stopped it.
///
/// A prerelease is a **published** release GitHub flags as such, so nothing
/// but this filter separates it from a finished one: same assets, same
/// checksums, same fold. Hence `Channel`, and hence a single place where the
/// question is asked for our repository and for a stranger's alike.
/// **Two ways of ending up with nothing, and they are told apart.** A body
/// that listed releases of which every one was a prerelease this channel
/// declines yields `OnlyPrereleases`, not `NoRelease`: the difference is a
/// switch this owner owns, and reporting it as "nothing published" states a
/// falsehood about the repository. The reason is counted while filtering
/// rather than reconstructed after, because a dropped release no longer says
/// why it went.
pub fn parse_releases(body: &str, channel: Channel) -> Result<Vec<Release>, ReleasesError> {
    let wire: Vec<WireRelease> =
        serde_json::from_str(body).map_err(|_| ReleasesError::Unreadable)?;
    let mut declined_prereleases = 0usize;
    let out: Vec<Release> = wire
        .into_iter()
        .filter(|r| {
            if r.draft || is_installer_tag(&r.tag_name) {
                return false;
            }
            if r.prerelease && channel != Channel::WithPrereleases {
                declined_prereleases += 1;
                return false;
            }
            true
        })
        .map(|r| Release {
            tag: r.tag_name,
            published_at: r.published_at.unwrap_or_default(),
            assets: r
                .assets
                .into_iter()
                .map(|a| Asset {
                    name: a.name,
                    url: a.browser_download_url,
                    size: a.size,
                })
                .collect(),
        })
        .collect();
    if out.is_empty() {
        return Err(if declined_prereleases > 0 {
            ReleasesError::OnlyPrereleases
        } else {
            ReleasesError::NoRelease
        });
    }
    Ok(out)
}

/// For each component, the newest release that carries an archive for this
/// architecture.
///
/// Sorted here rather than trusted from the API: GitHub documents the endpoint
/// as newest-first, but a change of that order would make the device install
/// old versions over new ones with nothing to notice. An ISO-8601 UTC
/// timestamp sorts chronologically as text, so the guard costs a string
/// comparison.
///
/// Two archives for the same component INSIDE one release — a rerun workflow
/// that uploaded a rebuilt archive — resolve by asset order, which this code
/// does not control and no test pins.
///
/// `Offer::Bundle` IS emitted here, because it appears in every release like
/// any other component: this fold does not filter it out. A caller must skip
/// it itself — `download_name` returning `None` for it is the signal to do
/// so — rather than assume it never reaches a `Published`.
pub fn fold(releases: &[Release], arch: &str) -> Vec<Published> {
    let mut ordered: Vec<&Release> = releases.iter().collect();
    ordered.sort_by(|a, b| b.published_at.cmp(&a.published_at));

    let mut out: Vec<Published> = Vec::new();
    for release in ordered {
        let checksums = release
            .assets
            .iter()
            .find(|a| a.name == "SHA256SUMS")
            .map(|a| a.url.clone());
        let catalogue = release
            .assets
            .iter()
            .find(|a| a.name == CATALOGUE_ASSET)
            .map(|a| a.url.clone());
        let inventory = release
            .assets
            .iter()
            .find(|a| a.name == INVENTORY_ASSET)
            .map(|a| a.url.clone());
        for asset in &release.assets {
            let Some((offer, version)) = classify_asset(&asset.name, arch) else {
                continue;
            };
            // First wins: the list is newest-first, so a later release
            // carrying the same component is an older version of it.
            if out.iter().any(|p| p.offer == offer) {
                continue;
            }
            out.push(Published {
                offer,
                version,
                url: asset.url.clone(),
                size: asset.size,
                release_tag: release.tag.clone(),
                checksums_url: checksums.clone(),
                catalogue_url: catalogue.clone(),
                inventory_url: inventory.clone(),
            });
        }
    }
    out
}

/// The most current catalogue available, independent of which component's
/// archive its release happens to carry.
///
/// **Deliberately not `core.and_then(|p| p.catalogue_url.clone())`.** The
/// installables dialog exists to describe components the device does not
/// have — overwhelmingly, ones added recently — while the core's own
/// *carrying* release (the one `release_url` is built from) can be many
/// releases old: a repository where the core last moved at `v0.2.6` while
/// `v0.2.7` shipped a new plugin cannot have its new plugin described by a
/// catalogue read off `v0.2.6`. That degrades silently, too — the row would
/// show a name with no description, indistinguishable from "this release
/// publishes no catalogue at all".
///
/// `fold` pushes every release's entries **newest-first, in one pass**: it
/// walks releases newest to oldest, and for a release it has not yet
/// finished, every classifiable asset becomes a fresh entry (see `fold`'s own
/// doc). So the first entry in `published` whose `catalogue_url` is `Some`
/// names the newest release that published one, whatever component that
/// entry itself happens to be — `find_map` over `published` in that order is
/// exactly this rule.
///
/// This does assume the newest release contributes **at least one** entry to
/// `published` — true in practice because the publish workflow keeps the
/// all-plugins bundle in every release unconditionally (`fold` never filters
/// `Offer::Bundle` out), so every real release names at least one component.
/// A hypothetical release with no recognisable archive at all — not
/// something this repository's own release job can produce — would be
/// skipped by `find_map` in favour of the next release that does contribute
/// one, which is the same "next best" behaviour `fold` already gives a
/// component's own version when its own archive is absent from the newest
/// release.
pub fn newest_catalogue_url(published: &[Published]) -> Option<String> {
    published.iter().find_map(|p| p.catalogue_url.clone())
}

/// The tag of the newest release read: the one a device whose components are
/// all aligned is up to date with, and the one its page names and links.
///
/// The first entry, for the reason `newest_catalogue_url` gives (`fold` goes
/// newest-first). **Not** the release carrying the core: seen on the Pi, a
/// `v0.3.1-beta.2` that shipped one plugin left the page saying "beta.1",
/// the core's own number, and linking beta.1's notes.
pub fn newest_release_tag(published: &[Published]) -> Option<&str> {
    published.first().map(|p| p.release_tag.as_str())
}

/// Three dot-separated non-empty runs of digits, and nothing else.
///
/// Hand-rolled rather than a regex, like `valid_name` on the privileged side:
/// one dependency fewer, and the rule is short enough to read. It is what
/// stops `ritornello-plugin-radio-armv7.tar.gz` from being read as a plugin
/// named "radio" at version "armv7".
/// A version is `major.minor.patch`, optionally followed by a **prerelease
/// suffix**: `0.2.1`, and `0.2.1-beta.1`.
///
/// The three numbers stay digits only — that is what refuses `armv7` — and
/// the suffix is semver's own shape: dot-separated identifiers of letters,
/// digits and hyphens, none of them empty. `0.2.1-` and `0.2-beta.1` are
/// therefore not versions, and neither is a bare `beta.1`.
fn is_version(s: &str) -> bool {
    let (numbers, suffix) = match s.split_once('-') {
        Some((numbers, suffix)) => (numbers, Some(suffix)),
        None => (s, None),
    };
    let mut parts = 0;
    for part in numbers.split('.') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        parts += 1;
    }
    if parts != 3 {
        return false;
    }
    match suffix {
        None => true,
        Some(suffix) => suffix
            .split('.')
            .all(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')),
    }
}

/// `<base>-<version>-<arch>.tar.gz`, read from the right-hand side, yielding
/// the component AND the version it carries.
///
/// The version is extracted rather than matched: a release no longer has one
/// number that every archive in it shares, so nothing is known in advance to
/// compare a name against.
///
/// The bundle is tested BEFORE the singular prefix, and that order is the
/// point: the plugin branch below returns via `?` on `strip_prefix`, so
/// testing it first would make `ritornello-plugins-…` fail that `strip_prefix`
/// (its next byte is `s`, not `-`) and return `None` — never falling through
/// to be recognised as the bundle at all.
///
/// The plugin's version is found by **scanning the dashes from the left and
/// keeping the first split whose right-hand side is a whole version**.
///
/// It used to be split from the right, on the stated grounds that a plugin
/// name may contain a dash while a version never does. A **prerelease**
/// version does: splitting `nrj-metas-0.2.1-beta.1` from the right yields the
/// plugin `nrj-metas-0.2.1` at version `beta.1`, which is not a version — so
/// the archive was classified as nothing at all and the component's row read
/// "nothing published" while a release was carrying it. A silence, not an
/// error, which is the worst shape for this to take.
///
/// Scanning from the left and testing each candidate keeps both dashes
/// readable, the name's and the version's: the first candidate that parses is
/// the boundary, because a plugin name cannot itself end in a version.
pub fn classify_asset(name: &str, arch: &str) -> Option<(Offer, String)> {
    // **Before the arch suffix is stripped, deliberately.** A pack name
    // carries none, so the strip below would answer `None` for it and this
    // branch would never be reached.
    if let Some(rest) = name
        .strip_suffix(".tar.gz")
        .and_then(|s| s.strip_prefix(crate::langpack::store::PACK_ID_PREFIX))
    {
        for (dash, _) in rest.match_indices('-') {
            let (language, version) = (&rest[..dash], &rest[dash + 1..]);
            // A language the pack store would not name a directory after —
            // and `ritornello-install` would not plan around — is not a
            // language: `fr-` out of `ritornello-lang-fr--1.0.0.tar.gz` once
            // became `ritornello-xlang-fr--<h12>` on disk, which the
            // installer then refused on every run.
            if !crate::langpack::store::valid_pack_language(language)
                || !is_version(version)
                // A pack carries no architecture at all, so a version-shaped
                // string that itself ends in ANY of the closed set of arch
                // labels an archive name can carry (`ARCHES`) is not one a
                // pack archive can legitimately produce -- almost certainly
                // a name that meant to carry an architecture the way a
                // plugin's does, on a component that has none. `is_version`
                // alone cannot catch this: "armv7" is, by shape,
                // indistinguishable from a genuine single-word prerelease
                // identifier, so the version-only grammar would otherwise
                // accept `0.2.1-armv7` as a whole, valid version.
                //
                // Checked against the whole closed set, not just this
                // call's own `arch`: the name must classify the same way on
                // every device, and a guard scoped to the caller's own
                // architecture would let a name refused here slip through
                // as a pack on a device running a different one.
                || ARCHES.iter().any(|label| version.ends_with(&format!("-{label}")))
            {
                continue;
            }
            return Some((Offer::LanguagePack(language.to_string()), version.to_string()));
        }
        return None;
    }
    let stem = name.strip_suffix(&format!("-{arch}.tar.gz"))?;
    if let Some(version) = stem.strip_prefix("ritornello-core-") {
        return is_version(version).then(|| (Offer::Core, version.to_string()));
    }
    if let Some(version) = stem.strip_prefix("ritornello-plugins-") {
        return is_version(version).then(|| (Offer::Bundle, version.to_string()));
    }
    // A companion's archive, `ritornello-<companion>-<version>-<arch>`, and
    // only for a companion `COMPANIONS` names: its name is not a plugin's
    // (`ritornello-files-mount-…`, not `ritornello-plugin-…`), so the branch
    // below would answer `None` for it. Before that branch, which returns
    // through `?`.
    for (_, companion) in crate::plugins::COMPANIONS {
        if let Some(version) = stem.strip_prefix(&format!("ritornello-{companion}-")) {
            return is_version(version).then(|| (Offer::Companion(companion.to_string()), version.to_string()));
        }
    }
    let rest = stem.strip_prefix("ritornello-plugin-")?;
    for (dash, _) in rest.match_indices('-') {
        let (plugin, version) = (&rest[..dash], &rest[dash + 1..]);
        // `is_empty` and `starts_with('-')` both stay: they are what refuse
        // `ritornello-plugin--0.2.0` and `ritornello-plugin---0.2.0`, whose
        // plugin name would be nothing or a lone dash.
        if plugin.is_empty() || plugin.starts_with('-') || !is_version(version) {
            continue;
        }
        return Some((Offer::Plugin(plugin.to_string()), version.to_string()));
    }
    None
}

/// `<hex>  <name>` per line, as `sha256sum` writes it.
///
/// A malformed or blank line is skipped rather than fatal: a checksum file
/// that gained a comment must not make the whole release unreadable, and a
/// missing entry is caught later, when the archive it was for is verified.
pub fn parse_checksums(text: &str) -> BTreeMap<String, String> {
    let mut sums = BTreeMap::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(digest) = parts.next() else { continue };
        let Some(name) = parts.next() else { continue };
        // No shape check on the digest here. It would have to accept whatever
        // the tests use, and the real verification is the comparison against
        // the archive's own hash — where a wrong digest fails for the right
        // reason instead of being rejected for its length.
        sums.insert(name.to_string(), digest.to_string());
    }
    sums
}

/// Is this component out of step with what is published?
///
/// `differs` and not `is_newer`. The fold gives the most recently published
/// version of each component, so the only question is alignment — which is
/// also the right question after a rollback has left a component behind, where
/// "newer" would answer wrongly. Ordering versions would be code and tests for
/// a question nobody asks.
pub fn differs(installed: Option<&str>, offered: &str) -> bool {
    installed != Some(offered)
}

/// The bare name a staged file gets, for one offer.
///
/// Must satisfy `ritornello_updater::request::valid_name`: lowercase, digits
/// and dashes only. That is why the plugin's name is used as is — plugin names
/// in this repository already obey that shape, and `valid_name` on the
/// privileged side is what refuses one that does not.
pub fn download_name(offer: &Offer) -> Option<String> {
    match offer {
        Offer::Core => Some("staged-core".to_string()),
        Offer::Plugin(name) => Some(format!("staged-plugin-{name}")),
        // Never actually called for a pack: installing one takes no
        // privileged step, so nothing is ever placed in the staging area
        // this name would address. The arm exists so the match stays
        // exhaustive and nobody is tempted to answer `None` here believing
        // that is the safe default -- `None` is `Bundle`'s answer, and it
        // means something different: "never installed component by
        // component" rather than "installed, but not through staging".
        Offer::LanguagePack(lang) => Some(format!("staged-lang-{lang}")),
        Offer::Bundle => None,
        // Placed by `ritornello-install` alone, never staged by the core.
        Offer::Companion(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The seam's safety, asserted rather than merely true.** Two facts
    /// together are what keep `TEST_RELEASES_URL_ENV` off a shipped device:
    /// the line that reads it is compiled only under
    /// `#[cfg(debug_assertions)]` (so a release binary does not contain the
    /// code that would read it at all), and nothing in this workspace ever
    /// turns `debug_assertions` on inside a release profile, which would
    /// defeat the first guarantee even with the attribute left untouched.
    /// The second fact is checked in three places a `[profile.release]`
    /// override could hide: `Cargo.toml` itself, `.cargo/config.toml` (which
    /// cargo merges the same way), and `Cross.toml` (which can pass the same
    /// override through to the cross-compiled release build) — the last two
    /// read at runtime rather than `include_str!`ed, since neither exists in
    /// this workspace today.
    ///
    /// Built from concatenated pieces, exactly like `langpack::archive`'s
    /// own `the_pack_reader_and_the_component_reader_never_call_each_other`
    /// (its own comment explains why): a search pattern spelled out whole
    /// in this test's source would make this very line one of its own
    /// matches, which `here.lines().position(...)` -- taking the *first*
    /// line that contains it -- would then find *this test* rather than the
    /// real seam were the two ever to collide.
    #[test]
    fn the_debug_only_seam_cannot_reach_a_release_build() {
        let here = include_str!("release.rs");
        let lines: Vec<&str> = here.lines().collect();
        let read_pattern = ["std::env::var(", "TEST_RELEASES_URL_ENV", ")"].concat();
        let read_line = lines.iter().position(|l| l.contains(&read_pattern)).expect(
            "the seam's own read call must still exist, unchanged, for this guard to mean anything",
        );
        let guard_pattern = ["#[cfg(", "debug_assertions", ")]"].concat();
        let guarded = lines[..read_line].iter().rev().take(3).any(|l| l.contains(&guard_pattern));
        assert!(
            guarded,
            "the line reading {read_pattern:?} must be immediately preceded by {guard_pattern:?}, \
             or a release build could read RITORNELLO_TEST_RELEASES_URL"
        );

        // The other half: a release *profile* that re-enables debug
        // assertions would let a shipped `--release` binary read the seam
        // even though the source line above stays correctly annotated —
        // `#[cfg(debug_assertions)]` follows the *profile* setting, not the
        // `--release`/`--debug` flag by name.
        let workspace_toml = include_str!("../../../../Cargo.toml");
        assert!(
            !workspace_toml.contains("debug-assertions"),
            "a [profile.release] debug-assertions key would defeat the seam's own guard"
        );
        // The same override could also live outside `Cargo.toml`: cargo
        // merges a `[profile.release]` table found in `.cargo/config.toml`
        // exactly as if it were written here, and `Cross.toml` can pass
        // arbitrary environment or cargo flags through to the `cross build
        // --release` invocation `deploy/build.sh` and `ci.yml` both run.
        // Neither file exists in this workspace today, which is exactly why
        // `include_str!` is the wrong tool for them: it refuses to compile
        // the moment either is absent, so a copy of the check above pointed
        // at them would have to be written (and deleted, and rewritten) in
        // lockstep with whether the file happens to exist -- easy to forget
        // the day one is added for an unrelated reason. A runtime read has
        // no such day: an absent file reads as `""`, `"".contains(..)` is
        // `false`, and the assertion holds the same way it does for a
        // workspace with no override at all, while a file that exists and
        // does carry the key still reddens this test.
        let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for relative in [".cargo/config.toml", "Cross.toml"] {
            let text = std::fs::read_to_string(repo_root.join(relative)).unwrap_or_default();
            assert!(
                !text.contains("debug-assertions"),
                "{relative} must not re-enable debug assertions in a release profile -- \
                 it would defeat the seam's own guard the same way a [profile.release] \
                 key written directly in Cargo.toml would"
            );
        }
        // And the two places that actually build what ships must still ask
        // for `--release` at all — a workspace with no release profile in
        // sight but a build chain that quietly stopped using `--release`
        // would make the first two checks vacuous.
        let build_sh = include_str!("../../../../deploy/build.sh");
        assert!(
            build_sh.contains("cross build --release"),
            "deploy/build.sh must still build the shipped artifact in release mode"
        );
        let ci_yml = include_str!("../../../../.github/workflows/ci.yml");
        assert!(
            ci_yml.contains("cross build --release"),
            "ci.yml's release job must still build the shipped artifact in release mode"
        );
    }

    #[test]
    fn an_asset_name_yields_its_component_and_its_own_version() {
        assert_eq!(
            classify_asset("ritornello-core-0.2.1-armv7.tar.gz", "armv7"),
            Some((Offer::Core, "0.2.1".to_string()))
        );
        assert_eq!(
            classify_asset("ritornello-plugin-radio-0.2.4-armv7.tar.gz", "armv7"),
            Some((Offer::Plugin("radio".to_string()), "0.2.4".to_string()))
        );
        assert_eq!(
            classify_asset("ritornello-plugins-0.2.7-armv7.tar.gz", "armv7"),
            Some((Offer::Bundle, "0.2.7".to_string()))
        );
    }

    /// The companion's archive, in the name `scripts/package-release.sh`
    /// gives it, is recognised as the companion with its own version — never
    /// as nothing, and never as a plugin. A prerelease version keeps its
    /// dash, and an arch-less or unversioned name is still nothing.
    ///
    /// **[MUTATION]**: remove the companion loop in `classify_asset` — red
    /// (`None`).
    #[test]
    fn the_companion_s_archive_is_recognised_as_the_companion() {
        assert_eq!(
            classify_asset("ritornello-files-mount-0.2.0-beta.2-armv7.tar.gz", "armv7"),
            Some((Offer::Companion("files-mount".to_string()), "0.2.0-beta.2".to_string()))
        );
        assert_eq!(
            classify_asset("ritornello-files-mount-0.2.3-armv7.tar.gz", "armv7"),
            Some((Offer::Companion("files-mount".to_string()), "0.2.3".to_string()))
        );
        assert_eq!(classify_asset("ritornello-files-mount-armv7.tar.gz", "armv7"), None);
        assert_eq!(classify_asset("ritornello-files-mount-0.2.3.tar.gz", "armv7"), None);
        // A name that merely resembles one is not a companion.
        assert_eq!(classify_asset("ritornello-other-mount-0.2.3-armv7.tar.gz", "armv7"), None);
        assert_eq!(download_name(&Offer::Companion("files-mount".to_string())), None);
    }

    /// Folded like any component: the newest release carrying it wins, so a
    /// release that did not move the companion still leaves its version
    /// known, from the release where it last changed.
    #[test]
    fn the_companion_is_folded_from_the_release_that_last_carried_it() {
        let text = body(&[
            rel("v0.2.1", "2026-09-08T10:00:00Z", false, false, &[
                "ritornello-plugin-files-0.2.1-armv7.tar.gz",
            ]),
            rel("v0.2.0", "2026-08-01T10:00:00Z", false, false, &[
                "ritornello-plugin-files-0.2.0-armv7.tar.gz",
                "ritornello-files-mount-0.2.0-armv7.tar.gz",
            ]),
        ]
        .join(","));
        let folded = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");
        let companion = folded
            .iter()
            .find(|p| p.offer == Offer::Companion("files-mount".to_string()))
            .expect("the companion is folded");
        assert_eq!((companion.version.as_str(), companion.release_tag.as_str()), ("0.2.0", "v0.2.0"));
    }

    /// The case the whole extraction rule exists for: some plugin names in
    /// this repository contain a dash, so the version cannot be found by
    /// splitting *blindly* at the first dash after the prefix — only at the
    /// first one whose right-hand side is a whole version.
    #[test]
    fn a_plugin_name_containing_dashes_survives_extraction() {
        for (name, plugin) in [
            ("ritornello-plugin-nrj-metas-0.2.1-armv7.tar.gz", "nrj-metas"),
            ("ritornello-plugin-generic-input-0.2.0-armv7.tar.gz", "generic-input"),
            (
                "ritornello-plugin-radiofrance-metas-0.3.12-armv7.tar.gz",
                "radiofrance-metas",
            ),
        ] {
            let (offer, _) = classify_asset(name, "armv7").expect(name);
            assert_eq!(offer, Offer::Plugin(plugin.to_string()), "{name}");
        }
    }

    /// A prerelease version carries a dash of its own, and the whole of it
    /// must come back — including for a plugin whose name is dashed too, the
    /// case where the two dashes meet in one file name.
    ///
    /// The version travels to the device as an identity compared by equality
    /// (`differs`), so a version read as `0.2.1` where the archive says
    /// `0.2.1-beta.1` would make the final release look already installed.
    #[test]
    fn a_prerelease_version_comes_back_whole_dash_included() {
        for (name, offer, version) in [
            ("ritornello-core-0.2.1-beta.1-armv7.tar.gz", Offer::Core, "0.2.1-beta.1"),
            (
                "ritornello-plugin-radio-0.2.1-beta.1-armv7.tar.gz",
                Offer::Plugin("radio".to_string()),
                "0.2.1-beta.1",
            ),
            (
                "ritornello-plugin-nrj-metas-0.3.0-rc.2-armv7.tar.gz",
                Offer::Plugin("nrj-metas".to_string()),
                "0.3.0-rc.2",
            ),
            ("ritornello-plugins-0.2.1-beta.1-armv7.tar.gz", Offer::Bundle, "0.2.1-beta.1"),
        ] {
            assert_eq!(
                classify_asset(name, "armv7"),
                Some((offer, version.to_string())),
                "{name}"
            );
        }
    }

    /// Reading a suffix does not mean accepting anything with a dash in it.
    #[test]
    fn a_suffix_does_not_make_a_version_out_of_nothing() {
        for name in [
            // The guard the digits-only rule exists for, untouched by
            // prereleases: an architecture is not a version.
            "ritornello-plugin-radio-armv7.tar.gz",
            // A suffix with no numbers in front of it.
            "ritornello-plugin-radio-beta.1-armv7.tar.gz",
            // An empty identifier in the suffix.
            "ritornello-core-0.2.1--armv7.tar.gz",
            // Two numbers is not a version, suffix or no suffix.
            "ritornello-core-0.2-beta.1-armv7.tar.gz",
            // Four is not either.
            "ritornello-core-0.2.1.4-armv7.tar.gz",
        ] {
            assert_eq!(classify_asset(name, "armv7"), None, "{name}");
        }
    }

    #[test]
    fn a_name_that_is_not_a_component_archive_is_not_one() {
        for name in [
            // No version at all.
            "ritornello-plugin-radio-armv7.tar.gz",
            // Two-part version: a release must not be read from a name that
            // does not say which patch it is.
            "ritornello-plugin-radio-0.2-armv7.tar.gz",
            // Four parts.
            "ritornello-plugin-radio-0.2.0.1-armv7.tar.gz",
            // Not numeric.
            "ritornello-plugin-radio-x.y.z-armv7.tar.gz",
            // Empty version part.
            "ritornello-plugin-radio-0.2.-armv7.tar.gz",
            "ritornello-plugin-radio-0..2-armv7.tar.gz",
            // Empty plugin name.
            "ritornello-plugin--0.2.0-armv7.tar.gz",
            // Another architecture: downloading it would install a binary
            // that cannot start.
            "ritornello-plugin-radio-0.2.0-arm64.tar.gz",
            // No architecture.
            "ritornello-core-0.2.0.tar.gz",
            // Not an archive.
            "SHA256SUMS",
            // Close enough to matter.
            "ritornello-core-0.2.0-armv7.tar.gz.sig",
            "ritornello-plugin-0.2.0-armv7.tar.gz",
            "",
        ] {
            assert_eq!(classify_asset(name, "armv7"), None, "{name}");
        }
    }

    /// A pack carries text, so it has no architecture. The branch runs
    /// **before** the arch suffix is stripped: `classify_asset` cuts
    /// `-<arch>.tar.gz` first, so a name without one would otherwise be
    /// rejected before it was ever examined.
    #[test]
    fn a_language_pack_asset_is_recognised_without_an_architecture() {
        assert_eq!(
            classify_asset("ritornello-lang-fr-0.2.1.tar.gz", "armv7"),
            Some((Offer::LanguagePack("fr".to_string()), "0.2.1".to_string()))
        );
        assert_eq!(
            classify_asset("ritornello-lang-pt-BR-0.2.1-beta.1.tar.gz", "armv7"),
            Some((Offer::LanguagePack("pt-BR".to_string()), "0.2.1-beta.1".to_string())),
            "a regionalised code splits like a plugin name does"
        );
    }

    /// **The coupling itself, not a restatement of it.** `pack_id` (the
    /// prefix a pack is published and stored under) and `classify_asset`
    /// (the prefix a release's own asset list is read back through) must
    /// agree on the same string -- fix round 1 gave both a single home,
    /// `langpack::store::PACK_ID_PREFIX`, and this test is what actually
    /// exercises the agreement: the asset name is *built* from `pack_id`,
    /// never spelled out again, so a version of this test that hard-coded
    /// `"ritornello-lang-fr"` would go on passing even if `classify_asset`
    /// quietly read its own, different literal -- proving nothing about
    /// whether the two sides still agree.
    #[test]
    fn classify_asset_recognises_a_name_built_from_pack_id() {
        let name = format!("{}-0.2.1.tar.gz", crate::langpack::store::pack_id("fr"));
        assert_eq!(
            classify_asset(&name, "armv7"),
            Some((Offer::LanguagePack("fr".to_string()), "0.2.1".to_string()))
        );
        // A regionalised code, since that exact pairing (a dash inside the
        // language code, read back by the same left-to-right dash scan a
        // plugin name uses) has already caused one defect in this plan.
        let name = format!("{}-0.2.1.tar.gz", crate::langpack::store::pack_id("pt-BR"));
        assert_eq!(
            classify_asset(&name, "armv7"),
            Some((Offer::LanguagePack("pt-BR".to_string()), "0.2.1".to_string()))
        );
    }

    /// The same shapes the plugin branch already refuses, restated for this
    /// one: an empty language, a lone dash, and an arch where a version
    /// belongs.
    #[test]
    fn a_malformed_language_pack_asset_is_not_classified() {
        for name in [
            "ritornello-lang--0.2.1.tar.gz",
            // A lone dash as the language, reached on the loop's SECOND
            // dash rather than its first: the dash rules of
            // `store::valid_pack_language` are what refuse it (both of them
            // do, so it cannot prove either alone -- the two names below
            // do).
            "ritornello-lang---0.2.1.tar.gz",
            // B2: a language ending or starting with a dash, which the pack
            // store and `ritornello-install` both refuse as a directory name.
            // **[MUTATION]** drop `!language.ends_with('-')` in
            // `store::valid_pack_language`: red on `fr--`. **[MUTATION]** drop
            // `!language.starts_with('-')`: red on `-fr`.
            "ritornello-lang-fr--1.0.0.tar.gz",
            "ritornello-lang--fr-1.0.0.tar.gz",
            "ritornello-lang-fr.tar.gz",
            "ritornello-lang-fr-armv7.tar.gz",
            "ritornello-lang-0.2.1.tar.gz",
            "ritornello-lang-fr-0.2.1-armv7.tar.gz",
        ] {
            assert_eq!(classify_asset(name, "armv7"), None, "{name}");
        }
    }

    /// **Device-independent, not caller-arch-dependent.** The same archive
    /// name must classify identically whichever device reads it -- an
    /// `arm64` label in the name is refused even when the *caller* is
    /// `armv7`, because the guard checks the name against the whole closed
    /// set `ARCHES`, not against this one call's own `arch` parameter. Fix
    /// round 1's review named the failure mode a caller-scoped guard would
    /// produce: the same bytes accepted as a pack on one device and refused
    /// on another, which nothing could ever reproduce from a bug report.
    #[test]
    fn a_language_pack_asset_is_refused_for_any_arch_label_not_only_the_callers() {
        assert_eq!(classify_asset("ritornello-lang-fr-0.2.1-arm64.tar.gz", "armv7"), None);
        assert_eq!(classify_asset("ritornello-lang-fr-0.2.1-x86_64.tar.gz", "arm64"), None);
    }

    /// The drift guard: `ARCHES` is a second statement of the labels `ARCH`
    /// can ever take, so nothing keeps the two in step but a test that reads
    /// both.
    #[test]
    fn arch_is_always_one_of_the_labels_arches_names() {
        assert!(ARCHES.contains(&ARCH));
    }

    fn body(releases: &str) -> String {
        format!("[{releases}]")
    }

    fn rel(tag: &str, published_at: &str, draft: bool, pre: bool, assets: &[&str]) -> String {
        let assets: Vec<String> = assets
            .iter()
            .map(|n| {
                // Tag-qualified, as GitHub's real download URLs are. A helper
                // that derived every URL from the asset name alone made two
                // releases indistinguishable, and no test could then prove
                // that a digest comes from the release carrying the archive.
                format!(
                    r#"{{"name":"{n}","browser_download_url":"https://x/{tag}/{n}","size":{}}}"#,
                    n.len()
                )
            })
            .collect();
        // An absent timestamp is genuinely null on the wire, not the empty
        // string: a draft carries no publication date.
        let when = if published_at.is_empty() {
            "null".to_string()
        } else {
            format!("\"{published_at}\"")
        };
        format!(
            r#"{{"tag_name":"{tag}","published_at":{when},"draft":{draft},"prerelease":{pre},"assets":[{}]}}"#,
            assets.join(",")
        )
    }

    #[test]
    fn the_newest_release_that_carries_a_component_wins() {
        let text = body(&[
            rel("v0.2.7", "2026-09-08T10:00:00Z", false, false, &[
                "ritornello-plugin-radio-0.2.4-armv7.tar.gz",
                "SHA256SUMS",
            ]),
            rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[
                "ritornello-core-0.2.1-armv7.tar.gz",
                "ritornello-plugin-radio-0.2.3-armv7.tar.gz",
                "SHA256SUMS",
            ]),
        ]
        .join(","));
        let published = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");

        // Two components, not three: radio appears in both releases and the
        // fold must keep only the newest. Asserted here rather than left to
        // another test, because `.find()` below would return the right entry
        // even with a stale duplicate sitting behind it — the test would pass
        // while the property it is named for was broken.
        assert_eq!(published.len(), 2, "one entry per component, not per asset");

        let radio = published
            .iter()
            .find(|p| p.offer == Offer::Plugin("radio".to_string()))
            .expect("radio");
        assert_eq!(radio.version, "0.2.4");
        assert_eq!(radio.release_tag, "v0.2.7");
        assert_eq!(radio.checksums_url.as_deref(), Some("https://x/v0.2.7/SHA256SUMS"));

        // The core did not move in v0.2.7, so it is still installable — from
        // the release that last carried it. This is the property that makes
        // "publish only what changed" workable, and the reason a published
        // release can never be deleted.
        let core = published.iter().find(|p| p.offer == Offer::Core).expect("core");
        assert_eq!(core.version, "0.2.1");
        assert_eq!(core.release_tag, "v0.2.6");
        // The release that actually carries the core, not the newest one: a
        // digest from the wrong release would verify nothing.
        assert_eq!(core.checksums_url.as_deref(), Some("https://x/v0.2.6/SHA256SUMS"));
    }

    /// GitHub documents this endpoint as newest-first, but the fold does not
    /// take that on trust: an ISO-8601 UTC timestamp sorts chronologically as
    /// plain text, so ordering costs a string comparison and no date parsing.
    /// Were the order ever to change, the device would otherwise install old
    /// versions over new ones — silently.
    #[test]
    fn an_out_of_order_list_is_still_folded_newest_first() {
        let text = body(&[
            rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[
                "ritornello-plugin-radio-0.2.3-armv7.tar.gz",
            ]),
            rel("v0.2.7", "2026-09-08T10:00:00Z", false, false, &[
                "ritornello-plugin-radio-0.2.4-armv7.tar.gz",
            ]),
        ]
        .join(","));
        let published = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].version, "0.2.4");
    }

    /// The URL and the size are the asset's own, and this is the pair the
    /// device acts on: everything else in a `Published` only decides whether
    /// to act. A fold that carried the release's tag here instead would fail
    /// every download while every other assertion in this module still held.
    #[test]
    fn the_download_url_and_the_size_come_from_the_asset() {
        let name = "ritornello-core-0.2.1-armv7.tar.gz";
        let text = body(&rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[name]));
        let published = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].url, format!("https://x/v0.2.6/{name}"));
        assert_eq!(published[0].size, name.len() as u64);
    }

    /// A release published without a checksum file offers no digest, rather
    /// than borrowing one from elsewhere. The caller must refuse that
    /// component instead of installing unverified bytes.
    #[test]
    fn a_release_without_a_checksum_file_offers_no_digest() {
        let text = body(&rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[
            "ritornello-core-0.2.1-armv7.tar.gz",
        ]));
        let published = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");
        assert_eq!(published[0].checksums_url, None);
    }

    /// The catalogue is recognised the way `SHA256SUMS` is: by literal name,
    /// per release, outside the `classify_asset` loop. It is not an archive,
    /// so `classify_asset` answers `None` for it — as it does for
    /// `SHA256SUMS`, which a test already pins.
    ///
    /// One release only: the cheapest statement that the field exists and is
    /// recognised by its literal name. It stays readable when the two-release
    /// test below fails for an unrelated reason.
    #[test]
    fn the_catalogue_of_the_release_carrying_an_archive_travels_with_it() {
        let text = body(&rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[
            "ritornello-core-0.2.1-armv7.tar.gz",
            "catalogue.json",
        ]));
        let published = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");
        assert_eq!(published[0].catalogue_url.as_deref(), Some("https://x/v0.2.6/catalogue.json"));
    }

    /// **The property the single-release test above cannot prove.** With one
    /// release, "the newest release" and "the release carrying the archive"
    /// are the same object, so a fold that took the catalogue of the newest
    /// release rather than the one carrying the archive would still pass it.
    ///
    /// Modelled on `the_newest_release_that_carries_a_component_wins`: a
    /// NEWER release carries some other component's archive and its own
    /// catalogue, an OLDER release carries the core's archive and its own
    /// catalogue, and the core's `catalogue_url` must name the OLDER tag. A
    /// catalogue read from the wrong release would describe components with
    /// the wrong text, silently — the same failure `checksums_url` guards
    /// against for a digest, and for the same reason: an asset lives in the
    /// release that actually carries it, not in whichever release is newest.
    #[test]
    fn the_catalogue_of_the_release_carrying_the_archive_wins_over_the_newest_one() {
        let text = body(&[
            rel("v0.2.7", "2026-09-08T10:00:00Z", false, false, &[
                "ritornello-plugin-radio-0.2.4-armv7.tar.gz",
                "catalogue.json",
            ]),
            rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[
                "ritornello-core-0.2.1-armv7.tar.gz",
                "catalogue.json",
            ]),
        ]
        .join(","));
        let published = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");
        let core = published.iter().find(|p| p.offer == Offer::Core).expect("core");
        assert_eq!(core.release_tag, "v0.2.6");
        assert_eq!(
            core.catalogue_url.as_deref(),
            Some("https://x/v0.2.6/catalogue.json"),
            "a catalogue from the wrong release would describe the core with the wrong text"
        );
    }

    /// A release published before this chantier has none, and that is a
    /// normal state rather than an error: every release already published,
    /// `v0.2.0-beta.1` included, is in that case.
    #[test]
    fn a_release_without_a_catalogue_offers_none() {
        let text = body(&rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[
            "ritornello-core-0.2.1-armv7.tar.gz",
        ]));
        let published = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");
        assert_eq!(published[0].catalogue_url, None);
    }

    /// It is not an archive, and must not be mistaken for one.
    #[test]
    fn the_catalogue_is_not_a_component_archive() {
        assert_eq!(classify_asset("catalogue.json", "armv7"), None);
    }

    /// **Equality, not a prefix.** Every fixture above names the asset
    /// exactly `catalogue.json`, so a `fold` that recognised it with
    /// `starts_with` instead of `==` would still pass every one of them —
    /// none of them proves the distinction. Only an asset that shares the
    /// prefix without being the file itself can: `catalogue.json.bak` must
    /// not be offered as the catalogue.
    #[test]
    fn the_catalogue_is_recognised_by_its_exact_name_not_a_prefix_of_it() {
        let text = body(&rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[
            "ritornello-core-0.2.1-armv7.tar.gz",
            "catalogue.json.bak",
        ]));
        let published = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");
        assert_eq!(
            published[0].catalogue_url, None,
            "catalogue.json.bak is not the catalogue, and must not be offered as one"
        );
    }

    /// **The property `newest_catalogue_url` exists for, and the mutation this
    /// pins**: taking the core's own carrying release (`core.and_then(|p|
    /// p.catalogue_url.clone())`) instead of the newest one available fails
    /// this exact fixture — the core sits in the OLDER release here, so that
    /// expression would answer the older catalogue while a newer one exists.
    ///
    /// Two releases, each with its OWN `catalogue.json` (tag-qualified, like
    /// every asset URL `rel` builds, so the two are distinct addresses): a
    /// NEWER release carrying `radio`'s archive, an OLDER one carrying the
    /// core's. `newest_catalogue_url` must name the newer tag regardless of
    /// which component's archive that release ships.
    #[test]
    fn newest_catalogue_url_names_the_newest_release_regardless_of_which_archive_it_carries() {
        let text = body(&[
            rel("v0.2.7", "2026-09-08T10:00:00Z", false, false, &[
                "ritornello-plugin-radio-0.2.4-armv7.tar.gz",
                "catalogue.json",
            ]),
            rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[
                "ritornello-core-0.2.1-armv7.tar.gz",
                "catalogue.json",
            ]),
        ]
        .join(","));
        let published = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");
        let core = published.iter().find(|p| p.offer == Offer::Core).expect("core");
        // The rejected expression, spelled out rather than merely described:
        // `core.and_then(|p| p.catalogue_url.clone())` names the OLDER
        // release here, because that is the one carrying the core's own
        // archive. Asserted explicitly so this test would have failed
        // against the code this replaces, not just against a description of
        // it.
        assert_eq!(
            core.catalogue_url.as_deref(),
            Some("https://x/v0.2.6/catalogue.json"),
            "fixture sanity: the core sits in the older release, which is what makes the two expressions divergent"
        );
        assert_eq!(
            newest_catalogue_url(&published).as_deref(),
            Some("https://x/v0.2.7/catalogue.json"),
            "the newest release's own catalogue, not the one that happens to carry the core"
        );
        assert_eq!(core.release_tag, "v0.2.6");
        assert_eq!(newest_release_tag(&published), Some("v0.2.7"));
        assert_eq!(newest_release_tag(&[]), None);
    }

    /// An undated release sorts last and can therefore win a component only
    /// when nothing else carries it. The opposite would be the worst outcome
    /// this module can produce: a device pinned to an old version by a release
    /// whose date GitHub simply did not send.
    #[test]
    fn an_undated_release_cannot_outrank_a_dated_one() {
        let text = body(&[
            rel("v0.2.9", "", false, false, &[
                "ritornello-plugin-radio-0.2.1-armv7.tar.gz",
            ]),
            rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[
                "ritornello-plugin-radio-0.2.3-armv7.tar.gz",
            ]),
        ]
        .join(","));
        let published = fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7");
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].version, "0.2.3");
        assert_eq!(published[0].release_tag, "v0.2.6");
    }

    #[test]
    fn drafts_and_prereleases_are_not_offered() {
        let published = fold(&parse_releases(&draft_pre_stable(), Channel::Stable).unwrap(), "armv7");
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].version, "0.2.3");
    }

    /// The **same three releases**, read on the other channel: the prerelease
    /// is now the newest thing carrying `radio`, and the draft above it is
    /// still not offered.
    ///
    /// One fixture and two channels, which is what makes this separate the
    /// two flags rather than merely re-state the filter: an implementation
    /// that let drafts in alongside prereleases would answer `0.2.9` here,
    /// and one that let nothing in would answer `0.2.3`. Only reading the
    /// prerelease and refusing the draft gives `0.2.8`.
    #[test]
    fn a_prerelease_is_offered_on_the_prerelease_channel_and_a_draft_still_is_not() {
        let published =
            fold(&parse_releases(&draft_pre_stable(), Channel::WithPrereleases).unwrap(), "armv7");
        assert_eq!(published.len(), 1);
        assert_eq!(
            published[0].version, "0.2.8",
            "the prerelease, and not the draft published a day after it"
        );
    }

    /// Three releases of `radio`, newest first: a **draft** (0.2.9), a
    /// **prerelease** (0.2.8), and a finished release (0.2.3). Shared by the
    /// two tests above, which read it on the two channels.
    fn draft_pre_stable() -> String {
        body(
            &[
                rel("v0.2.8", "2026-09-09T10:00:00Z", true, false, &[
                    "ritornello-plugin-radio-0.2.9-armv7.tar.gz",
                ]),
                rel("v0.2.7", "2026-09-08T10:00:00Z", false, true, &[
                    "ritornello-plugin-radio-0.2.8-armv7.tar.gz",
                ]),
                rel("v0.2.6", "2026-08-01T10:00:00Z", false, false, &[
                    "ritornello-plugin-radio-0.2.3-armv7.tar.gz",
                ]),
            ]
            .join(","),
        )
    }

    #[test]
    fn another_architecture_is_not_offered() {
        let text = body(&rel("v0.2.7", "2026-09-08T10:00:00Z", false, false, &[
            "ritornello-plugin-radio-0.2.4-arm64.tar.gz",
        ]));
        assert!(fold(&parse_releases(&text, Channel::Stable).unwrap(), "armv7").is_empty());
    }

    /// The installer has its own publication channel: a release tagged
    /// `installer-vX.Y.Z`, and the fixed release tagged `installer`. Both sit
    /// in the very list a device reads, published and not prereleases, with
    /// archives that are no component. They must be invisible to it -- and
    /// not merely harmless to the fold: left in the list, one of them turns
    /// "only prereleases are published" (a switch the owner can flip) into an
    /// empty offer, because it counts as a published final release.
    #[test]
    fn an_installer_release_does_not_exist_for_a_device() {
        let installer = |tag: &str| {
            rel(tag, "2026-09-20T10:00:00Z", false, false, &[
                "ritornello-install-x86_64-unknown-linux-musl.tar.gz",
                "ritornello-install-x86_64-pc-windows-msvc.zip",
                "SHA256SUMS",
            ])
        };
        // Beside a prerelease the channel declines: the honest answer stays
        // "only prereleases", not an empty list of final releases.
        let text = body(
            &[
                installer("installer-v0.2.0"),
                installer("installer"),
                rel("v0.2.0-beta.1", "2026-09-10T08:07:25Z", false, true, &[
                    "ritornello-plugin-radio-0.2.0-beta.1-armv7.tar.gz",
                ]),
            ]
            .join(","),
        );
        assert_eq!(parse_releases(&text, Channel::Stable), Err(ReleasesError::OnlyPrereleases));
        // Alone, they are nothing published.
        let text = body(&[installer("installer-v0.2.0"), installer("installer")].join(","));
        assert_eq!(parse_releases(&text, Channel::Stable), Err(ReleasesError::NoRelease));
        assert_eq!(parse_releases(&text, Channel::WithPrereleases), Err(ReleasesError::NoRelease));
        // Beside a product release, they change nothing about what is offered,
        // whichever is newer, and none of them is ever a carrying release.
        let text = body(
            &[
                installer("installer-v0.2.0"),
                installer("installer"),
                rel("v0.2.7", "2026-09-08T10:00:00Z", false, false, &[
                    "ritornello-plugin-radio-0.2.4-armv7.tar.gz",
                    "SHA256SUMS",
                ]),
            ]
            .join(","),
        );
        let releases = parse_releases(&text, Channel::Stable).unwrap();
        assert_eq!(releases.len(), 1, "only the product release is read");
        let published = fold(&releases, "armv7");
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].release_tag, "v0.2.7");
        // A tag that merely starts with the letters is not the installer's.
        assert!(!is_installer_tag("installers-and-more"));
        assert!(!is_installer_tag("v0.2.0"));
        assert!(is_installer_tag("installer"));
        assert!(is_installer_tag("installer-v1.0.0"));
    }

    #[test]
    fn an_empty_list_is_no_release_and_not_a_failure() {
        assert_eq!(parse_releases("[]", Channel::Stable), Err(ReleasesError::NoRelease));
        // Only drafts is the same answer: nothing has been published.
        let text = body(&rel("v0.2.8", "2026-09-09T10:00:00Z", true, false, &[]));
        assert_eq!(parse_releases(&text, Channel::Stable), Err(ReleasesError::NoRelease));
        // A draft that is **also** flagged prerelease is still `NoRelease`,
        // which pins the order of the two halves of the filter: being a draft
        // is checked first and counts as nothing, because no switch this
        // owner can reach turns a draft into an offer. Read the other way —
        // prerelease first — this body would claim a switch would help.
        let text = body(&rel("v0.2.8", "", true, true, &[]));
        assert_eq!(parse_releases(&text, Channel::Stable), Err(ReleasesError::NoRelease));
    }

    /// **A published prerelease this channel declines is not "nothing
    /// published"**, and the regression this pins is one that happened: the
    /// first beta of this project was tagged, built and published while the
    /// switch was off, and the update card answered "no release published
    /// yet" — a statement about the repository, and a false one, where the
    /// true statement names a switch the reader owns.
    #[test]
    fn only_prereleases_is_told_apart_from_nothing_published() {
        let text = body(&rel("v0.2.0-beta.1", "2026-09-10T08:07:25Z", false, true, &[
            "ritornello-plugin-radio-0.2.0-beta.1-armv7.tar.gz",
        ]));
        assert_eq!(
            parse_releases(&text, Channel::Stable),
            Err(ReleasesError::OnlyPrereleases),
            "something is published; this channel is what declined it"
        );
        // The very same body, on the channel that asked for them, is not an
        // error at all — which is what makes the sentence actionable.
        assert!(parse_releases(&text, Channel::WithPrereleases).is_ok());
        // A draft sitting beside it changes nothing: the published prerelease
        // is still what the reader has to hear about.
        let mixed = body(
            &[
                rel("v0.2.1-beta.1", "", true, true, &[]),
                rel("v0.2.0-beta.1", "2026-09-10T08:07:25Z", false, true, &[]),
            ]
            .join(","),
        );
        assert_eq!(parse_releases(&mixed, Channel::Stable), Err(ReleasesError::OnlyPrereleases));
    }

    #[test]
    fn a_body_that_is_not_a_release_list_is_unreadable() {
        for text in ["", "{}", "not json", r#"{"message":"Not Found"}"#] {
            assert_eq!(parse_releases(text, Channel::Stable), Err(ReleasesError::Unreadable), "{text}");
        }
    }

    #[test]
    fn the_checksum_file_is_read_in_the_shape_sha256sum_writes() {
        // Two spaces, because that is what `sha256sum` emits for a binary
        // read. A single-space variant exists for text mode; accept both
        // rather than depend on which the runner used.
        let text = "\
abc123  ritornello-core-0.2.0-armv7.tar.gz
def456 ritornello-plugin-radio-0.2.0-armv7.tar.gz
";
        let sums = parse_checksums(text);
        assert_eq!(sums.get("ritornello-core-0.2.0-armv7.tar.gz").map(String::as_str), Some("abc123"));
        assert_eq!(sums.get("ritornello-plugin-radio-0.2.0-armv7.tar.gz").map(String::as_str), Some("def456"));
    }

    #[test]
    fn a_blank_or_malformed_checksum_line_is_skipped_not_fatal() {
        let sums = parse_checksums("\n   \nnot-a-line\nabc  ok.tar.gz\n");
        assert_eq!(sums.len(), 1);
        assert_eq!(sums.get("ok.tar.gz").map(String::as_str), Some("abc"));
    }

    /// `differs` and not `is_newer`, deliberately.
    ///
    /// The fold gives the most recently published version of each component,
    /// so the only question worth asking is "is this component aligned with
    /// what was folded", which also gives the right answer after a rollback
    /// has left a component behind. Ordering versions would be code, and
    /// tests, for a question nobody asks.
    #[test]
    fn alignment_is_what_is_compared_not_ordering() {
        assert!(!differs(Some("0.2.0"), "0.2.0"));
        assert!(differs(Some("0.1.9"), "0.2.0"));
        assert!(differs(Some("0.3.0"), "0.2.0"), "a component ahead of the release also differs");
        // A plugin that announced no version at all: it predates the field, so
        // it cannot be shown as aligned.
        assert!(differs(None, "0.2.0"));
    }

    #[test]
    fn a_github_url_yields_owner_and_repo() {
        assert_eq!(
            parse_repo_url("https://github.com/skerdudou/ritornello"),
            Some("skerdudou/ritornello".to_string())
        );
        assert_eq!(
            parse_repo_url("https://github.com/skerdudou/ritornello/"),
            Some("skerdudou/ritornello".to_string())
        );
        assert_eq!(
            parse_repo_url("https://github.com/skerdudou/ritornello.git"),
            Some("skerdudou/ritornello".to_string())
        );
    }

    /// Anything but GitHub is left alone rather than guessed at. The updater
    /// speaks one API, and a GitLab URL turned into a GitHub path would
    /// produce a 404 the operator has no way to interpret.
    ///
    /// `https://evil.example/github.com/a/b` is the one worth reading twice:
    /// it contains our host name and is not our host, and this function is
    /// what decides where a request is about to be sent.
    #[test]
    fn anything_that_is_not_github_is_not_a_repository_we_can_check() {
        for url in [
            "https://gitlab.com/someone/thing",
            "git@github.com:someone/thing.git",
            "https://github.com/only-one-segment",
            "https://github.com/",
            "https://evil.example/github.com/a/b",
            "http://github.com/someone/thing",
            "https://github.com/someone/thing/extra",
            "https://github.com//thing",
            "",
            // The pair is interpolated into the API path, so a segment that is
            // not a GitHub name is a segment that can address another endpoint
            // on that host. `a/..` would normalise to `/repos/releases?…`.
            "https://github.com/a/..",
            "https://github.com/./thing",
            "https://github.com/someone/thing?x=1",
            "https://github.com/someone/thing#frag",
            "https://github.com/some one/thing",
        ] {
            assert_eq!(parse_repo_url(url), None, "{url:?}");
        }
        // And the charset a real repository uses is not narrowed by accident.
        assert_eq!(
            parse_repo_url("https://github.com/Some-One_2/my.plugin-v2"),
            Some("Some-One_2/my.plugin-v2".to_string())
        );
    }

    /// GitHub's own ceilings, each half on its own: an owner of 39 characters
    /// and a repository of 100 read, one more on either side does not.
    /// **[MUTATION]** drop `s.len() <= max`: red on both oversized halves.
    /// **[MUTATION]** swap the two maxima: red on the 39/100 pair.
    #[test]
    fn a_repository_longer_than_github_allows_is_not_a_repository() {
        let (owner, repo) = ("o".repeat(39), "r".repeat(100));
        assert_eq!(
            parse_repo_url(&format!("https://github.com/{owner}/{repo}")),
            Some(format!("{owner}/{repo}"))
        );
        let long_owner = format!("https://github.com/{}/{repo}", "o".repeat(40));
        let long_repo = format!("https://github.com/{owner}/{}", "r".repeat(101));
        assert_eq!(parse_repo_url(&long_owner), None, "owner of 40");
        assert_eq!(parse_repo_url(&long_repo), None, "repository of 101");
    }

    /// **The majority path, and the one the other tests cannot reach.**
    ///
    /// `[workspace.package]` sets `repository` to a full URL and all ten
    /// plugin crates inherit it, so this literal is exactly what
    /// `declare_runtime!` puts in every official announcement. Written out
    /// rather than built from `REPO`: a test that reused whatever the code
    /// computes could not catch a comparison made on the raw string, which
    /// would classify all twelve official plugins as third-party.
    #[test]
    fn a_plugin_announcing_the_workspace_url_is_one_of_ours() {
        assert_eq!(origin(Some("https://github.com/skerdudou/ritornello")), Origin::Ours);
        assert_eq!(
            origin(Some("https://github.com/skerdudou/ritornello")).third_party_repo(),
            None,
            "an official plugin has no third-party repository to check"
        );
    }

    /// The other three answers, each distinguishable from the two it sits
    /// between.
    #[test]
    fn an_announced_repository_is_read_as_ours_theirs_or_unaddressable() {
        assert_eq!(origin(None), Origin::Unknown);
        assert_eq!(origin(None).third_party_repo(), None);

        assert_eq!(
            origin(Some("https://github.com/someone/their-plugin")),
            Origin::ThirdParty("someone/their-plugin".to_string())
        );
        assert_eq!(
            origin(Some("https://github.com/someone/their-plugin")).third_party_repo().as_deref(),
            Some("someone/their-plugin")
        );

        // Present, and not a GitHub URL: third-party and not checkable. Never
        // `Ours` — adopting a string we failed to parse as official is the
        // opposite of what failing to understand it should mean.
        let foreign = origin(Some("https://gitlab.com/someone/thing"));
        assert_eq!(foreign, Origin::Foreign("https://gitlab.com/someone/thing".to_string()));
        assert_eq!(
            foreign.third_party_repo().as_deref(),
            Some("https://gitlab.com/someone/thing"),
            "the row still names where the binary claims to come from"
        );
    }

    /// The endpoint is built from `owner/repo` and the host is fixed here, so
    /// nothing an announcement carries can redirect the request elsewhere.
    #[test]
    fn a_third_party_repository_is_queried_on_the_same_github_api() {
        assert_eq!(
            releases_url_for("someone/their-plugin"),
            "https://api.github.com/repos/someone/their-plugin/releases?per_page=100"
        );
        // And ours is the same function applied to the compile-time anchor
        // -- checked against `releases_url_for(REPO)` directly, deliberately
        // never through `releases_url()` itself (fix round 1, item 3):
        // that wrapper reads `RITORNELLO_TEST_RELEASES_URL` when it is set
        // (the debug-only e2e seam, see that constant's own doc), so a
        // developer whose shell still carries it from an earlier e2e run
        // would otherwise see this unrelated test fail for a reason it
        // says nothing about. The property under test -- "ours takes the
        // same path as a stranger's, just with a different argument" --
        // does not need the wrapper at all to be checked.
        assert_eq!(
            releases_url_for(REPO),
            "https://api.github.com/repos/skerdudou/ritornello/releases?per_page=100"
        );
    }

    /// The installer's releases carry the workstation installer, built for
    /// five workstation targets (they are dropped from the list before a
    /// device reads it: see `an_installer_release_does_not_exist_for_a_device`),
    /// and the names must stay harmless should one ever reach the asset list
    /// anyway. What keeps a device from taking one of those for a component is that
    /// their names end in a **full target triple** -- never one of the
    /// device labels in `ARCHES`, which is the only suffix this function
    /// strips -- and that `ritornello-install-` is no component prefix.
    /// Checked against every label, not only the caller's: a name must
    /// classify the same way on every device.
    ///
    /// Pinned because it holds by a naming choice made in `ci.yml`, not by
    /// anything this file decides: an installer named after a device label
    /// (`…-x86_64.tar.gz`) would still be ignored today only because no
    /// component branch matches `ritornello-install-` -- one renamed
    /// companion away from a device installing a workstation binary.
    ///
    /// The targets and the name shape are **read from ci.yml**, not restated
    /// here: a list copied into this test would stay green while the
    /// workflow gained a target or changed the name it packages under.
    #[test]
    fn an_installer_archive_is_never_a_component() {
        let ci_yml = include_str!("../../../../.github/workflows/ci.yml").replace("\r\n", "\n");
        let job = ci_yml
            .split("\n  installer:\n")
            .nth(1)
            .and_then(|rest| rest.split("\n  release:\n").next())
            .expect("ci.yml has an `installer` job followed by the `release` job");
        let targets: Vec<&str> = job
            .lines()
            .filter_map(|l| l.trim().strip_prefix("target: "))
            .collect();
        assert_eq!(targets.len(), 5, "the installer job's matrix: {targets:?}");
        // The naming rule itself, asserted rather than left to the loop
        // below: with today's prefix a device label would still classify as
        // nothing, so the loop alone would not notice the rule being broken.
        for target in &targets {
            assert!(!ARCHES.contains(target), "{target} is a device label, not a workstation triple");
        }
        assert!(
            job.contains(r#"name="ritornello-install-$TARGET""#),
            "the installer archive is named after the full target, and nothing else"
        );
        for target in targets {
            for ext in ["tar.gz", "zip"] {
                let name = format!("ritornello-install-{target}.{ext}");
                for arch in ARCHES {
                    assert_eq!(classify_asset(&name, arch), None, "{name} on {arch}");
                }
            }
        }
    }

    /// The README's download table points at
    /// `releases/download/installer/<file>`: the fixed release tagged
    /// `installer`, whose assets the installer job of ci.yml replaces with the
    /// newest installer's archives. The link holds no version and never
    /// changes. It is NOT `releases/latest/download/...`: GitHub's "latest"
    /// is the newest final **product** release, which does not exist while
    /// only prereleases are published (the link then led nowhere), and which
    /// no longer carries the installer at all.
    ///
    /// That only works because ci.yml names the installer archives the same
    /// way in every installer release, so the two must agree: this reads
    /// both. A target added to the workflow without its link, a link left
    /// behind after a rename, or the wrong extension for a system would
    /// otherwise only be found by someone clicking on it.
    #[test]
    fn the_readme_links_every_installer_the_ci_publishes() {
        let ci_yml = include_str!("../../../../.github/workflows/ci.yml").replace("\r\n", "\n");
        let job = ci_yml
            .split("\n  installer:\n")
            .nth(1)
            .and_then(|rest| rest.split("\n  release:\n").next())
            .expect("ci.yml has an `installer` job followed by the `release` job");
        let readme = include_str!("../../../../README.md");
        let base = format!("https://github.com/{REPO}/releases/download/installer/");
        let targets: Vec<&str> = job.lines().filter_map(|l| l.trim().strip_prefix("target: ")).collect();
        assert_eq!(targets.len(), 5, "the installer job's matrix: {targets:?}");
        for target in targets {
            let ext = if target.contains("windows") { "zip" } else { "tar.gz" };
            let link = format!("{base}ritornello-install-{target}.{ext}");
            assert!(readme.contains(&link), "README.md has no download link {link}");
        }
        let linked = readme.matches(base.as_str()).count();
        assert_eq!(linked, 5, "README.md links {linked} files under {base}, one per installer target expected");
        // The old form must be gone: it 404s while only prereleases exist and
        // would lead to a release that no longer carries an installer.
        assert!(
            !readme.contains("releases/latest/download/ritornello-install"),
            "README.md still links an installer through releases/latest"
        );
    }
}
