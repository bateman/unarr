//! Lidarr's `IDecisionEngineSpecification`s, in the order the original
//! runs them: by priority (`Default`, `Parsing` and `Database` are one
//! group, `Disk` the next, run only when the first rejected nothing), and
//! within a group as its source files are compiled, a folder's own files
//! before its subfolders' (`RssSync`, then `Search`).

use crate::decision::lookup::ProperDownloadTypes;
use crate::decision::{megabytes, size_suffix};
use crate::model::{Protocol, QualityModel, QualityProfile};
use crate::music::decision::engine::MusicCatalog;
use crate::music::decision::mapping::{match_album, FUZZY_MATCH_MAX_YEAR_DIFF};
use crate::music::decision::{history_event, MusicLookup, MusicRejection, MusicSearch, RemoteAlbum};
use crate::music::parser::clean_artist_name;

/// What one specification reads.
pub struct Context<'a> {
    pub catalog: &'a MusicCatalog,
    pub lookup: &'a dyn MusicLookup,
    pub remote: &'a RemoteAlbum,
    pub search: Option<&'a MusicSearch>,
    pub profile: &'a QualityProfile,
}

type Spec = fn(&Context) -> anyhow::Result<Option<MusicRejection>>;

/// `(priority, specification)` in the original's order.
pub const SPECIFICATIONS: &[(u8, Spec)] = &[
    (0, acceptable_size),
    (0, already_imported),
    (0, blocked_indexer),
    (0, blocklist),
    (0, custom_format_allowed),
    (0, cutoff),
    (0, discography),
    (0, early_release),
    (1, free_space),
    (0, maximum_size),
    (0, minimum_age),
    (0, not_sample),
    (0, protocol),
    (0, quality_allowed),
    (0, queue),
    (0, raw_disk),
    (0, release_restrictions),
    (0, repack),
    (0, retention),
    (0, torrent_seeding),
    (0, upgrade_allowed),
    (0, upgrade_disk),
    (0, year_match),
    (0, delay),
    (1, deleted_track_file),
    (0, history),
    (0, indexer_tag),
    (0, monitored_album),
    (0, proper),
    (0, album_requested),
    (0, artist),
    (0, single_album_search_match),
];

fn reject(message: impl Into<String>) -> anyhow::Result<Option<MusicRejection>> {
    Ok(Some(MusicRejection::permanent(message)))
}

fn reject_temporarily(message: impl Into<String>) -> anyhow::Result<Option<MusicRejection>> {
    Ok(Some(MusicRejection::temporary(message)))
}

fn accept() -> anyhow::Result<Option<MusicRejection>> {
    Ok(None)
}

/// `Quality.ToString()`: its name.
pub fn quality_name(id: i64) -> &'static str {
    crate::music::quality::by_id(id).name
}

/// `QualityModel.ToString()`: `"{name} v{version}[ Real:{real}]"`.
pub fn quality_model_string(q: &QualityModel) -> String {
    let mut s = format!("{} v{}", quality_name(q.quality_id), q.version);
    if q.real > 0 {
        s.push_str(&format!(" Real:{}", q.real));
    }
    s
}

/// `ConcatToString` of qualities: joined by `, `.
fn qualities_string(qualities: &[QualityModel]) -> String {
    qualities
        .iter()
        .map(quality_model_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `QualityProfileQualityItem.ToString()`.
fn profile_item_string(item: &crate::model::ProfileItem) -> String {
    let names: Vec<&str> = crate::profile::qualities_of(item)
        .into_iter()
        .map(quality_name)
        .collect();
    match item.name.as_deref().filter(|n| !n.trim().is_empty()) {
        Some(name) => format!("{name} ({})", names.join(", ")),
        None => names.join(", "),
    }
}

/// `1 kilobit` as Lidarr's `Kilobits()` counts it: 128 bytes.
fn kilobits(n: f64) -> i64 {
    (n * 128.0).round() as i64
}

fn current_qualities(files: &[crate::music::decision::FileFacts]) -> Vec<QualityModel> {
    let mut out: Vec<QualityModel> = Vec::new();
    for f in files {
        if !out.contains(&f.quality) {
            out.push(f.quality);
        }
    }
    out
}

// --- Lidarr's `UpgradableSpecification`, over lists of qualities.

#[derive(PartialEq)]
enum Comparison {
    Downgrade,
    Equal,
    Upgrade,
}

fn compare_model(profile: &QualityProfile, new: &QualityModel, current: &QualityModel) -> i32 {
    let a = crate::profile::index_of(profile, new.quality_id);
    let b = crate::profile::index_of(profile, current.quality_id);
    match a
        .cmp(&b)
        .then(new.real.cmp(&current.real))
        .then(new.version.cmp(&current.version))
    {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

fn is_quality_upgradable(
    catalog: &MusicCatalog,
    profile: &QualityProfile,
    current: &[QualityModel],
    new: &QualityModel,
) -> Comparison {
    let mut total = 0;
    for q in current {
        let c = compare_model(profile, new, q);
        total += c;
        if c < 0 {
            return Comparison::Downgrade;
        }
    }
    if total == 0 {
        return Comparison::Equal;
    }
    if catalog.base.config.download_propers_and_repacks == ProperDownloadTypes::DoNotPrefer {
        let min = current
            .iter()
            .min_by(|a, b| a.real.cmp(&b.real).then(a.version.cmp(&b.version)));
        if let Some(min) = min {
            if new.real.cmp(&min.real).then(new.version.cmp(&min.version)) == std::cmp::Ordering::Greater {
                return Comparison::Equal;
            }
        }
    }
    Comparison::Upgrade
}

/// `IsUpgradable`; the custom formats' scores are both zero, Lidarr's
/// custom formats being outside this port.
pub fn is_upgradable(
    catalog: &MusicCatalog,
    profile: &QualityProfile,
    current: &[QualityModel],
    new: &QualityModel,
) -> bool {
    is_quality_upgradable(catalog, profile, current, new) == Comparison::Upgrade
}

pub fn is_revision_upgrade(current: &QualityModel, new: &QualityModel) -> bool {
    current.quality_id == new.quality_id
        && new
            .real
            .cmp(&current.real)
            .then(new.version.cmp(&current.version))
            == std::cmp::Ordering::Greater
}

fn quality_cutoff_not_met(
    profile: &QualityProfile,
    current: &QualityModel,
    new: Option<&QualityModel>,
) -> bool {
    let cutoff = crate::profile::effective_cutoff(profile);
    if crate::profile::index_of(profile, current.quality_id) < crate::profile::index_of(profile, cutoff) {
        return true;
    }
    new.is_some_and(|n| is_revision_upgrade(current, n))
}

/// `CutoffNotMet`.
pub fn cutoff_not_met(
    profile: &QualityProfile,
    current: &[QualityModel],
    new: Option<&QualityModel>,
) -> bool {
    current.iter().any(|q| quality_cutoff_not_met(profile, q, new)) || profile.cutoff_format_score > 0
}

fn is_upgrade_allowed(
    catalog: &MusicCatalog,
    profile: &QualityProfile,
    current: &[QualityModel],
    new: &QualityModel,
) -> bool {
    let upgrade = is_quality_upgradable(catalog, profile, current, new) == Comparison::Upgrade;
    !upgrade || profile.upgrade_allowed
}

fn cutoff_string(profile: &QualityProfile) -> String {
    let index = crate::profile::index_of(profile, profile.cutoff);
    profile
        .items
        .get(index)
        .map(profile_item_string)
        .unwrap_or_default()
}

// --- The specifications.

fn acceptable_size(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let release = &cx.remote.release;
    if release.size == 0 {
        return accept();
    }
    let definition = cx.catalog.base.definition(cx.remote.quality().quality_id);
    let min_duration: i64 = cx.remote.albums.iter().map(|a| a.min_duration()).sum::<i64>() / 1000;
    let max_duration: i64 = cx.remote.albums.iter().map(|a| a.max_duration()).sum::<i64>() / 1000;
    if let Some(min) = definition.min_size {
        if max_duration == 0 {
            return reject("Album duration is 0, unable to validate size until it is available");
        }
        let min_size = kilobits(min) * min_duration;
        if release.size < min_size {
            return reject(format!(
                "{} is smaller than minimum allowed {}",
                size_suffix(release.size),
                size_suffix(min_size)
            ));
        }
    }
    match definition.max_size {
        None => {}
        Some(m) if m == 0.0 => {}
        Some(_) if max_duration == 0 => {
            return reject("Album duration is 0, unable to validate size until it is available")
        }
        Some(max) => {
            let max_size = kilobits(max) * max_duration;
            if release.size > max_size {
                return reject(format!(
                    "{} is larger than maximum allowed {}",
                    size_suffix(release.size),
                    size_suffix(max_size)
                ));
            }
        }
    }
    accept()
}

fn already_imported(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    if !cx.catalog.base.config.enable_completed_download_handling {
        return accept();
    }
    let release = &cx.remote.release;
    for album in &cx.remote.albums {
        if cx.lookup.track_files(album.album.id)?.is_empty() {
            continue;
        }
        let history = cx.lookup.history(album.album.id)?;
        let Some(grabbed) = history.iter().find(|h| h.event_type == history_event::GRABBED) else {
            continue;
        };
        let Some(imported) = history.iter().find(|h| {
            h.event_type == history_event::DOWNLOAD_IMPORTED && h.download_id == grabbed.download_id
        }) else {
            continue;
        };
        if grabbed.quality == imported.quality {
            continue;
        }
        if release.protocol == Protocol::Torrent {
            if let Some(hash) = release.info_hash.as_deref() {
                if grabbed.download_id.as_deref() == Some(hash.to_uppercase().as_str()) {
                    return reject("Has same torrent hash as a grabbed and imported release");
                }
            }
        }
        if release.title.to_lowercase() == grabbed.source_title.to_lowercase() {
            return reject("Has same release name as a grabbed and imported release");
        }
    }
    accept()
}

fn blocked_indexer(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let release = &cx.remote.release;
    match cx.catalog.base.blocked_indexers.get(&release.indexer_id) {
        Some(status) => reject_temporarily(format!(
            "Indexer {} is blocked till {} due to failures, cannot grab release.",
            release.indexer,
            status
                .disabled_till
                .map(|t| t.format("%m/%d/%Y %H:%M:%S").to_string())
                .unwrap_or_default()
        )),
        None => accept(),
    }
}

fn blocklist(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let Some(artist) = &cx.remote.artist else {
        return accept();
    };
    let release = &cx.remote.release;
    let rows = cx.lookup.blocklist(artist.id)?;
    let blocked = match release.protocol {
        Protocol::Usenet => rows
            .iter()
            .filter(|b| {
                b.source_title
                    .to_lowercase()
                    .contains(&release.title.to_lowercase())
                    && b.protocol == Protocol::Usenet
            })
            .any(|b| {
                if b.published_date == Some(release.publish_date) {
                    return true;
                }
                let same_indexer = b
                    .indexer
                    .as_deref()
                    .is_none_or(|i| i.trim().is_empty() || i.eq_ignore_ascii_case(&release.indexer));
                let same_date = b.published_date.is_none_or(|d| {
                    d - chrono::Duration::minutes(2) <= release.publish_date
                        && d + chrono::Duration::minutes(2) >= release.publish_date
                });
                let same_size = b.size.is_none_or(|s| (s - release.size).abs() <= megabytes(2));
                !same_indexer && same_date && same_size
            }),
        Protocol::Torrent => match release.info_hash.as_deref().filter(|h| !h.trim().is_empty()) {
            Some(hash) => rows.iter().any(|b| {
                b.torrent_info_hash
                    .as_deref()
                    .is_some_and(|h| h.eq_ignore_ascii_case(hash))
            }),
            None => rows.iter().any(|b| {
                b.source_title
                    .to_lowercase()
                    .contains(&release.title.to_lowercase())
                    && b.protocol == Protocol::Torrent
                    && b.indexer
                        .as_deref()
                        .is_some_and(|i| i.eq_ignore_ascii_case(&release.indexer))
            }),
        },
        Protocol::Unknown => false,
    };
    if blocked {
        return reject("Release is blocklisted");
    }
    accept()
}

fn custom_format_allowed(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let min = cx.profile.min_format_score;
    let score = cx.remote.custom_format_score;
    if score < min {
        return reject(format!(
            "Custom Formats  have score {score} below Artist profile minimum {min}"
        ));
    }
    accept()
}

fn cutoff(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let new = cx.remote.quality();
    for album in &cx.remote.albums {
        let missing = cx.lookup.tracks_missing(album.album.id)?;
        let files = cx.lookup.track_files(album.album.id)?;
        if !missing && !files.is_empty() {
            let current = current_qualities(&files);
            if !cutoff_not_met(cx.profile, &current, Some(&new)) {
                return reject(format!(
                    "Existing files meets cutoff: {}",
                    cutoff_string(cx.profile)
                ));
            }
        }
    }
    accept()
}

fn discography(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    if cx.remote.parsed.as_ref().is_some_and(|p| p.discography) {
        let limit = cx.catalog.base.now + chrono::Duration::hours(24);
        let unreleased = cx.remote.albums.iter().any(|a| {
            a.album
                .release_date
                .as_deref()
                .and_then(crate::music::decision::parse_date)
                .is_none_or(|d| d > limit)
        });
        if unreleased {
            return reject("Discography release rejected. All albums haven't released yet.");
        }
    }
    accept()
}

fn early_release(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let release = &cx.remote.release;
    if release.indexer_id == 0 || cx.remote.albums.len() != 1 {
        return accept();
    }
    let Some(limit) = cx.catalog.early_release_limits.get(&release.indexer_id).copied() else {
        return accept();
    };
    let Some(date) = cx.remote.albums[0]
        .album
        .release_date
        .as_deref()
        .and_then(crate::music::decision::parse_date)
    else {
        return accept();
    };
    if date > release.publish_date + chrono::Duration::days(limit) {
        return reject(format!(
            "Release published date, {}, is outside of {limit} day early grab limit allowed by user",
            release.publish_date.format("%-m/%-d/%Y")
        ));
    }
    accept()
}

fn free_space(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    if cx.catalog.base.config.skip_free_space_check_when_importing {
        return accept();
    }
    let Some(artist) = &cx.remote.artist else {
        return accept();
    };
    let Some(free) = std::path::Path::new(&artist.path)
        .ancestors()
        .find_map(crate::fs::free_space)
    else {
        return accept();
    };
    let minimum = megabytes(cx.catalog.base.config.minimum_free_space_when_importing_mb);
    let remaining = free - cx.remote.release.size;
    if remaining <= 0 {
        return reject("Importing after download will exceed available disk space");
    }
    if remaining < minimum {
        return reject(format!(
            "Not enough free space ({}) to import after download: {}. (Settings: Media Management: Minimum Free Space)",
            size_suffix(minimum),
            size_suffix(remaining)
        ));
    }
    accept()
}

fn maximum_size(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let size = cx.remote.release.size;
    let maximum = megabytes(cx.catalog.base.config.indexer.maximum_size);
    if maximum == 0 || size == 0 {
        return accept();
    }
    if size > maximum {
        return reject(format!(
            "{} is too big, maximum size is {} (Settings->Indexers->Maximum Size)",
            size_suffix(size),
            size_suffix(maximum)
        ));
    }
    accept()
}

fn minimum_age(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let release = &cx.remote.release;
    if release.protocol != Protocol::Usenet {
        return accept();
    }
    let minimum = cx.catalog.base.config.indexer.minimum_age;
    if minimum == 0 {
        return accept();
    }
    let age = (cx.catalog.base.now - release.publish_date).num_milliseconds() as f64 / 60_000.0;
    if age < minimum as f64 {
        return reject_temporarily(format!(
            "Only {} minutes old, minimum age is {minimum} minutes",
            crate::downloads::grab::format_double((age * 10.0).round() / 10.0)
        ));
    }
    accept()
}

fn not_sample(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let release = &cx.remote.release;
    if release.title.to_lowercase().contains("sample") && release.size < megabytes(20) {
        return reject("Sample");
    }
    accept()
}

fn protocol(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let Some(artist) = &cx.remote.artist else {
        return accept();
    };
    let profile = cx.catalog.delay_profile_for(&artist.tags);
    let p = cx.remote.release.protocol;
    if !profile.is_allowed(p) {
        return reject(format!(
            "{} is not enabled for this artist",
            crate::music::decision::protocol_name(p)
        ));
    }
    accept()
}

fn quality_allowed(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let quality = cx.remote.quality().quality_id;
    let index = crate::profile::index_of(cx.profile, quality);
    let allowed = cx.profile.items.get(index).is_some_and(|i| i.allowed);
    if !allowed {
        return reject(format!("{} is not wanted in profile", quality_name(quality)));
    }
    accept()
}

fn queue(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let Some(artist) = &cx.remote.artist else {
        return accept();
    };
    let ids = cx.remote.album_ids();
    let new = cx.remote.quality();
    for queued in cx
        .catalog
        .queue
        .iter()
        .filter(|q| q.artist_id == artist.id && q.album_ids.iter().any(|a| ids.contains(a)))
    {
        if queued.failed_pending {
            continue;
        }
        let current = [queued.quality];
        if !cutoff_not_met(cx.profile, &current, Some(&new)) {
            return reject(format!(
                "Release in queue already meets cutoff: {}",
                quality_model_string(&queued.quality)
            ));
        }
        if !is_upgradable(cx.catalog, cx.profile, &current, &new) {
            return reject(format!(
                "Release in queue is of equal or higher preference: {}",
                quality_model_string(&queued.quality)
            ));
        }
        if !is_upgrade_allowed(cx.catalog, cx.profile, &current, &new) {
            return reject("Another release is queued and the Quality profile does not allow upgrades");
        }
        if is_revision_upgrade(&queued.quality, &new)
            && cx.catalog.base.config.download_propers_and_repacks == ProperDownloadTypes::DoNotUpgrade
        {
            return reject("Proper downloading is disabled");
        }
    }
    accept()
}

fn raw_disk(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let container = cx.remote.release.container.as_deref().unwrap_or("");
    if ["vob", "iso"].contains(&container.to_lowercase().as_str()) {
        return reject("Raw CD release");
    }
    accept()
}

fn release_restrictions(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let Some(artist) = &cx.remote.artist else {
        return accept();
    };
    let release = &cx.remote.release;
    let profiles = cx
        .catalog
        .base
        .release_profiles_for(&artist.tags, release.indexer_id);
    for p in profiles.iter().filter(|p| !p.required.is_empty()) {
        if !p
            .required
            .iter()
            .any(|t| crate::decision::specs::term_matches(t, &release.title))
        {
            return reject(format!(
                "Does not contain one of the required terms: {}",
                p.required.join(", ")
            ));
        }
    }
    for p in profiles.iter().filter(|p| !p.ignored.is_empty()) {
        let found: Vec<&String> = p
            .ignored
            .iter()
            .filter(|t| crate::decision::specs::term_matches(t, &release.title))
            .collect();
        if !found.is_empty() {
            return reject(format!(
                "Contains these ignored terms: {}",
                found.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    accept()
}

fn repack(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let new = cx.remote.quality();
    if !new.is_repack {
        return accept();
    }
    let propers = cx.catalog.base.config.download_propers_and_repacks;
    if propers == ProperDownloadTypes::DoNotPrefer {
        return accept();
    }
    let group = cx.remote.parsed.as_ref().and_then(|p| p.release_group.clone());
    for album in &cx.remote.albums {
        for file in cx.lookup.track_files(album.album.id)? {
            if !is_revision_upgrade(&file.quality, &new) {
                continue;
            }
            if propers == ProperDownloadTypes::DoNotUpgrade {
                return reject("Repack downloading is disabled");
            }
            let Some(file_group) = file.release_group.as_deref().filter(|g| !g.trim().is_empty()) else {
                return reject("Unable to determine release group for the existing file");
            };
            let Some(group) = group.as_deref().filter(|g| !g.trim().is_empty()) else {
                return reject("Unable to determine release group for this release");
            };
            if !file_group.eq_ignore_ascii_case(group) {
                return reject(format!(
                    "Release is a repack for a different release group. Release Group: {group}. File release group: {file_group}"
                ));
            }
        }
    }
    accept()
}

fn retention(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let release = &cx.remote.release;
    if release.protocol != Protocol::Usenet {
        return accept();
    }
    let retention = cx.catalog.base.config.indexer.retention;
    let age = (cx.catalog.base.now - release.publish_date).num_days();
    if retention > 0 && age > retention {
        return reject("Older than configured retention");
    }
    accept()
}

fn torrent_seeding(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let release = &cx.remote.release;
    if release.protocol != Protocol::Torrent || release.indexer_id == 0 {
        return accept();
    }
    let Some(minimum) = cx
        .catalog
        .base
        .indexer(release.indexer_id)
        .and_then(|i| i.minimum_seeders)
    else {
        return accept();
    };
    if let Some(seeders) = release.seeders {
        if seeders < minimum {
            return reject(format!(
                "Not enough seeders: {seeders}. Minimum seeders: {minimum}"
            ));
        }
    }
    accept()
}

fn upgrade_allowed(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let new = cx.remote.quality();
    for album in &cx.remote.albums {
        let missing = cx.lookup.tracks_missing(album.album.id)?;
        let files = cx.lookup.track_files(album.album.id)?;
        if !missing && !files.is_empty() {
            let current = current_qualities(&files);
            if !is_upgrade_allowed(cx.catalog, cx.profile, &current, &new) {
                return reject("Existing files and the Quality profile does not allow upgrades");
            }
        }
    }
    accept()
}

fn upgrade_disk(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let new = cx.remote.quality();
    for album in &cx.remote.albums {
        let missing = cx.lookup.tracks_missing(album.album.id)?;
        let files = cx.lookup.track_files(album.album.id)?;
        if !missing && !files.is_empty() {
            let current = current_qualities(&files);
            if !is_upgradable(cx.catalog, cx.profile, &current, &new) {
                return reject(format!(
                    "Existing files on disk is of equal or higher preference: {}",
                    qualities_string(&current)
                ));
            }
        }
    }
    accept()
}

fn year_match(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let Some(year) = cx.remote.parsed.as_ref().and_then(|p| p.release_year) else {
        return accept();
    };
    for album in &cx.remote.albums {
        let m = match_album(album, Some(year));
        if !m.is_match {
            return reject(m.rejection_reason.unwrap_or_default());
        }
        // A difference above the fuzzy limit is only logged.
        let _ = m.year_difference.is_some_and(|d| d > FUZZY_MATCH_MAX_YEAR_DIFF);
    }
    accept()
}

fn delay(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    if cx.search.is_some_and(|s| s.user_invoked) {
        return accept();
    }
    let Some(artist) = &cx.remote.artist else {
        return accept();
    };
    let profile = cx.catalog.delay_profile_for(&artist.tags);
    let p = cx.remote.release.protocol;
    let wait = profile.delay(p);
    if wait == 0 {
        return accept();
    }
    let new = cx.remote.quality();
    let preferred = profile.is_preferred(p);
    if preferred {
        for album in &cx.remote.albums {
            for file in cx.lookup.track_files(album.album.id)? {
                let same = crate::profile::index_of(cx.profile, new.quality_id)
                    == crate::profile::index_of(cx.profile, file.quality.quality_id);
                if same
                    && new
                        .real
                        .cmp(&file.quality.real)
                        .then(new.version.cmp(&file.quality.version))
                        == std::cmp::Ordering::Greater
                {
                    return accept();
                }
            }
        }
    }
    if profile.bypass_if_highest_quality && preferred {
        let last = cx
            .profile
            .items
            .iter()
            .rev()
            .find(|i| i.allowed)
            .and_then(|i| crate::profile::qualities_of(i).last().copied());
        if let Some(last) = last {
            if crate::profile::index_of(cx.profile, new.quality_id)
                >= crate::profile::index_of(cx.profile, last)
            {
                return accept();
            }
        }
    }
    if profile.bypass_if_above_custom_format_score
        && preferred
        && cx.remote.custom_format_score >= profile.minimum_custom_format_score
    {
        return accept();
    }
    let minutes =
        |d: chrono::DateTime<chrono::Utc>| (cx.catalog.base.now - d).num_milliseconds() as f64 / 60_000.0;
    if let Some(oldest) = cx.lookup.oldest_pending(artist.id, &cx.remote.album_ids())? {
        if minutes(oldest) > wait as f64 {
            return accept();
        }
    }
    if minutes(cx.remote.release.publish_date) < wait as f64 {
        return reject_temporarily("Waiting for better quality release");
    }
    accept()
}

fn deleted_track_file(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    if !cx.catalog.auto_unmonitor_previously_downloaded_tracks || cx.search.is_some() {
        return accept();
    }
    for album in &cx.remote.albums {
        for file in cx.lookup.track_files(album.album.id)? {
            if !std::path::Path::new(&file.path).exists() {
                return reject_temporarily("Artist is not monitored");
            }
        }
    }
    accept()
}

fn history(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    if cx.search.is_some() {
        return accept();
    }
    let cdh = cx.catalog.base.config.enable_completed_download_handling;
    let new = cx.remote.quality();
    for album in &cx.remote.albums {
        let Some(recent) = cx.lookup.history(album.album.id)?.into_iter().next() else {
            continue;
        };
        if recent.event_type != history_event::GRABBED {
            continue;
        }
        let is_recent = recent.date > cx.catalog.base.now - chrono::Duration::hours(12);
        if !is_recent && cdh {
            continue;
        }
        let current = [recent.quality];
        let quality = quality_model_string(&recent.quality);
        if !cutoff_not_met(cx.profile, &current, Some(&new)) {
            return reject(if is_recent {
                format!("Recent grab event in history already meets cutoff: {quality}")
            } else {
                format!("CDH is disabled and grab event in history already meets cutoff: {quality}")
            });
        }
        if !is_upgradable(cx.catalog, cx.profile, &current, &new) {
            return reject(if is_recent {
                format!("Recent grab event in history is of equal or higher quality: {quality}")
            } else {
                format!("CDH is disabled and grab event in history is of equal or higher quality: {quality}")
            });
        }
    }
    accept()
}

fn indexer_tag(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let release = &cx.remote.release;
    let Some(artist) = &cx.remote.artist else {
        return accept();
    };
    if release.indexer_id == 0 {
        return accept();
    }
    let Some(indexer) = cx.catalog.base.indexer(release.indexer_id) else {
        return accept();
    };
    if !indexer.tags.is_empty() && !indexer.tags.iter().any(|t| artist.tags.contains(t)) {
        return reject("Artist tags do not match any of the indexer tags");
    }
    accept()
}

fn monitored_album(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    // A search for monitored albums only is never made here: Lidarr's
    // searches leave `MonitoredEpisodesOnly` false.
    if cx.search.is_some() {
        return accept();
    }
    let Some(artist) = &cx.remote.artist else {
        return accept();
    };
    if !artist.monitored {
        return reject("Artist is not monitored");
    }
    let monitored = cx.remote.albums.iter().filter(|a| a.album.monitored).count();
    if monitored == cx.remote.albums.len() {
        return accept();
    }
    reject("Album is not monitored")
}

fn proper(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    if cx.search.is_some() {
        return accept();
    }
    let propers = cx.catalog.base.config.download_propers_and_repacks;
    if propers == ProperDownloadTypes::DoNotPrefer {
        return accept();
    }
    let new = cx.remote.quality();
    let week_ago = cx.catalog.base.now.date_naive() - chrono::Duration::days(7);
    for album in &cx.remote.albums {
        for file in cx.lookup.track_files(album.album.id)? {
            if is_revision_upgrade(&file.quality, &new) {
                if propers == ProperDownloadTypes::DoNotUpgrade {
                    return reject("Proper downloading is disabled");
                }
                if file.date_added.is_some_and(|d| d.date_naive() < week_ago) {
                    return reject("Proper for old file");
                }
            }
        }
    }
    accept()
}

fn album_requested(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let Some(search) = cx.search else {
        return accept();
    };
    let requested: Vec<i64> = search.albums.iter().map(|a| a.album.id).collect();
    if !cx.remote.albums.iter().any(|a| requested.contains(&a.album.id)) {
        return reject("Album wasn't requested");
    }
    accept()
}

fn artist(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let Some(search) = cx.search else {
        return accept();
    };
    if cx
        .remote
        .artist
        .as_ref()
        .is_some_and(|a| a.id != search.artist.id)
    {
        return reject("Wrong artist");
    }
    accept()
}

fn single_album_search_match(cx: &Context) -> anyhow::Result<Option<MusicRejection>> {
    let Some(title) = cx.search.and_then(|s| s.album_title.as_deref()) else {
        return accept();
    };
    let parsed = cx
        .remote
        .parsed
        .as_ref()
        .map(|p| p.album_title.as_str())
        .unwrap_or("");
    if clean_artist_name(title) != clean_artist_name(parsed) {
        return reject("Wrong album");
    }
    if parsed.is_empty() {
        return reject("Full artist pack");
    }
    accept()
}
