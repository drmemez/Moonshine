//! Release selection is repeated at install time. The UI supplies a tag, never URLs.
use super::*;
use serde::de::DeserializeOwned;

// Going back further would leave a version that cannot update itself again.
const FIRST_WITH_UPDATES: &str = "1.0.0-beta.5";

/// A tag this project publishes: `v1.2.3`, or `v1.2.3-beta.4` for a beta.
fn published(tag: &str) -> Option<SemVer> {
    let version = parse_semver(tag)?;
    let core = format!("v{}.{}.{}", version.major, version.minor, version.patch);
    if version.pre.is_empty() {
        return (tag == core).then_some(version);
    }
    let number: u32 = version.pre.strip_prefix("beta.")?.parse().ok()?;
    (tag == format!("{core}-beta.{number}")).then_some(version)
}

fn current() -> Result<SemVer> {
    parse_semver(CURRENT_VERSION).context("Invalid launcher version")
}

fn rollback_version(tag: &str, current: &SemVer) -> Result<SemVer> {
    let version = published(tag).context("Choose a release tag such as v1.0.0")?;
    ensure!(
        version >= parse_semver(FIRST_WITH_UPDATES).unwrap() && version < *current,
        "Choose an older Moonshine release from v{FIRST_WITH_UPDATES} onward"
    );
    Ok(version)
}

pub(super) fn response_text(response: reqwest::blocking::Response, limit: u64) -> Result<String> {
    ensure!(
        allowed_update_url(response.url().as_str()),
        "Unexpected release host"
    );
    let mut text = String::new();
    response.take(limit + 1).read_to_string(&mut text)?;
    ensure!(
        text.len() as u64 <= limit,
        "Release response exceeds size limit"
    );
    Ok(text)
}

fn fetch<T: DeserializeOwned>(source: Source, suffix: &str) -> Result<T> {
    let client = http_client(Duration::from_secs(20))?;
    let mut request = client.get(format!("{}{suffix}", source.api()));
    if source == Source::GitHub {
        request = request
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
    } else {
        request = request.header("Accept", "application/json");
    }
    let name = source.name();
    let response = request
        .send()
        .with_context(|| format!("Checking {name} for releases"))?;
    // GitHub answers 404, not 403, for a repository the caller may not see.
    ensure!(
        response.status() != reqwest::StatusCode::NOT_FOUND,
        "Moonshine's releases are not public yet"
    );
    ensure!(
        response.status().is_success(),
        "{name} returned HTTP {}",
        response.status()
    );
    serde_json::from_str(&response_text(response, 8 * 1024 * 1024)?)
        .with_context(|| format!("Parsing {name} release metadata"))
}

fn info(source: Source, release: GitHubRelease, requested: Option<&str>) -> Result<UpdateInfo> {
    let tag = release.tag_name.as_str();
    let version = published(tag).context("Unexpected release tag")?;
    ensure!(
        !release.draft && release.prerelease != version.pre.is_empty(),
        "{tag} is not marked correctly as a beta or a release"
    );
    if let Some(expected) = requested {
        ensure!(
            tag == expected,
            "Requested {expected}, but {} returned {tag}",
            source.name()
        );
    }
    let page = source.page();
    let release_url = format!("{page}/tag/{tag}");
    ensure!(release.html_url == release_url, "Unexpected release page");
    let asset = |name: &str| -> Result<&GitHubAsset> {
        let mut matches = release
            .assets
            .iter()
            .filter(|a| a.name.eq_ignore_ascii_case(name));
        let file = matches
            .next()
            .with_context(|| format!("{tag} is missing {name}"))?;
        ensure!(
            matches.next().is_none() && file.name == name,
            "Ambiguous release asset {name}"
        );
        ensure!(
            file.browser_download_url == format!("{page}/download/{tag}/{name}"),
            "Unexpected {name} URL for {tag}"
        );
        Ok(file)
    };
    let zip = asset(ASSET_NAME)?;
    let sums = asset(CHECKSUMS_NAME)?;
    ensure!(
        (1..=MAX_RELEASE_ZIP).contains(&zip.size) && (1..=65536).contains(&sums.size),
        "Invalid release asset size"
    );
    let latest_version = tag[1..].to_owned();
    Ok(UpdateInfo {
        current_version: CURRENT_VERSION.to_owned(),
        update_available: is_newer(CURRENT_VERSION, &latest_version),
        latest_version,
        release_name: release
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| tag.to_owned()),
        release_url,
        notes: release.body.unwrap_or_default(),
        asset_url: Some(zip.browser_download_url.clone()),
        asset_size: Some(zip.size),
        checksums_url: Some(sums.browser_download_url.clone()),
        source: source.name().to_owned(),
    })
}

fn release(source: Source, tag: &str) -> Result<UpdateInfo> {
    ensure!(published(tag).is_some(), "Invalid release tag");
    info(source, fetch(source, &format!("/tags/{tag}"))?, Some(tag))
}

/// A newer full release always wins, whatever betas exist. Only a beta is offered
/// the next beta, so nobody on a full release is moved onto one.
fn newest(source: Source, current: &SemVer, releases: Vec<GitHubRelease>) -> Option<UpdateInfo> {
    releases
        .into_iter()
        .filter_map(|release| {
            let version = published(&release.tag_name)?;
            let full = version.pre.is_empty();
            (full || !current.pre.is_empty())
                .then(|| info(source, release, None).ok())
                .flatten()
                .map(|info| ((full && version > *current, version), info))
        })
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(_, info)| info)
}

pub(super) fn latest(source: Source) -> Result<UpdateInfo> {
    newest(source, &current()?, fetch(source, "?per_page=100")?).context("No release has been published yet")
}

pub(super) fn rollback(tag: &str) -> Result<UpdateInfo> {
    rollback_version(tag, &current()?)?;
    release(Source::GitHub, tag).map_err(|github| anyhow!("Could not verify {tag}: {github:#}"))
}

/// The running version's own release, to put back files that were changed or lost.
pub(super) fn repair() -> Result<UpdateInfo> {
    let tag = format!("v{}", super::CURRENT_VERSION);
    release(Source::GitHub, &tag).map_err(|github| anyhow!("Could not find {tag} to repair from: {github:#}"))
}

fn eligible(source: Source, current: &SemVer, releases: Vec<GitHubRelease>) -> Vec<UpdateInfo> {
    let mut versions = std::collections::BTreeMap::new();
    for release in releases {
        if let Ok(version) = rollback_version(&release.tag_name, current)
            && let Ok(info) = info(source, release, None)
        {
            versions.entry(version).or_insert(info);
        }
    }
    versions.into_values().rev().collect()
}

fn list(source: Source) -> Result<Vec<UpdateInfo>> {
    Ok(eligible(source, &current()?, fetch(source, "?per_page=100")?))
}

pub fn previous_releases() -> Result<Vec<UpdateInfo>> {
    list(Source::GitHub).map_err(|github| anyhow!("Could not list releases: {github:#}"))
}

// The checksum authenticates the ZIP against the release metadata. Check the
// actual payload as well to catch mislabelled or mixed release artifacts.
pub(super) fn build_stamp(exe: &[u8]) -> Result<&[u8]> {
    ensure!(exe.starts_with(b"MZ"), "Not a Moonshine executable");
    let mut stamp = None;
    for (offset, _) in exe.iter().enumerate().filter(|(_, b)| **b == b'M') {
        let Some(id) = exe[offset..]
            .strip_prefix(b"MOONSHINE-BUILD-ID:")
            .and_then(|tail| tail.get(..28))
        else {
            continue;
        };
        if id[..12].iter().all(u8::is_ascii_hexdigit)
            && id[12] == b'-'
            && id[13..27].iter().all(u8::is_ascii_digit)
            && id[27] == b';'
        {
            ensure!(
                stamp.is_none_or(|prev| prev == id),
                "Conflicting Moonshine build IDs"
            );
            stamp = Some(id);
        }
    }
    stamp.context("Missing Moonshine build ID")
}

// A suffix alone does not prove this is a self-update artifact. The runner
// also carries a build ID, so require the launcher's config filename as well.
pub(super) fn launcher_backup(bytes: &[u8]) -> bool {
    const CONFIG: &[u8] = b"launcher-config.json";
    build_stamp(bytes).is_ok() && bytes.windows(CONFIG.len()).any(|word| word == CONFIG)
}

pub(super) fn verify_pair(tag: &str, core: &[u8], launcher: &[u8]) -> Result<()> {
    let version = published(tag).context("Invalid release tag")?;
    ensure!(
        build_stamp(core)? == build_stamp(launcher)?,
        "Launcher and runner builds do not match"
    );
    // Tauri writes both file and product versions in VS_FIXEDFILEINFO.
    // Include its resource key and padding to avoid matching a stray DWORD.
    let ms =
        u32::from(u16::try_from(version.major)?) << 16 | u32::from(u16::try_from(version.minor)?);
    let ls = u32::from(u16::try_from(version.patch)?) << 16;
    let fixed: Vec<u8> = [0xfeef04bd, 0x10000, ms, ls, ms, ls]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let key = b"V\0S\0_\0V\0E\0R\0S\0I\0O\0N\0_\0I\0N\0F\0O\0\0\0\0\0";
    ensure!(
        launcher.iter().enumerate().any(|(i, byte)| *byte == 0xbd
            && launcher[..i].ends_with(key)
            && launcher[i..].starts_with(&fixed)),
        "Downloaded launcher does not report version {tag}"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(source: Source, tag: &str) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.into(),
            name: None,
            body: None,
            html_url: format!("{}/tag/{tag}", source.page()),
            draft: false,
            prerelease: tag.contains("-beta."),
            assets: [ASSET_NAME, CHECKSUMS_NAME]
                .map(|name| GitHubAsset {
                    name: name.into(),
                    size: 42,
                    browser_download_url: format!("{}/download/{tag}/{name}", source.page()),
                })
                .into(),
        }
    }

    #[test]
    fn accepts_only_canonical_paired_older_versions() {
        let current = parse_semver("1.2.0").unwrap();
        for tag in [
            "1.1.0",
            "v1.1",
            "v01.1.0",
            "V1.1.0",
            "v1.1.0 ",
            "v1.1.0/../",
            "v1.1.0+local",
            "v1.1.0-beta",
            "v1.1.0-beta.02",
            "v1.1.0-rc.1",
            "v1.0.0-beta.4",
            "v0.7.6",
            "v1.2.0",
            "v999.0.0",
        ] {
            assert!(rollback_version(tag, &current).is_err(), "{tag}");
        }
        for tag in ["v1.0.0-beta.5", "v1.0.0", "v1.2.0-beta.1"] {
            assert!(rollback_version(tag, &current).is_ok(), "{tag}");
        }
    }

    #[test]
    fn a_full_release_beats_every_beta_and_only_betas_follow_betas() {
        let pick = |current: &str, tags: &[&str]| {
            let releases = tags.iter().map(|tag| fixture(Source::GitHub, tag)).collect();
            newest(Source::GitHub, &parse_semver(current).unwrap(), releases).map(|i| i.latest_version)
        };
        let beta = "1.0.0-beta.5";
        assert_eq!(pick(beta, &["v1.0.0-beta.9", "v1.0.0-beta.10"]).unwrap(), "1.0.0-beta.10");
        assert_eq!(pick(beta, &["v1.0.0-beta.6", "v1.0.0"]).unwrap(), "1.0.0");
        assert_eq!(pick(beta, &["v1.1.0-beta.1", "v1.0.0"]).unwrap(), "1.0.0");
        assert_eq!(pick("1.0.0", &["v1.1.0-beta.1", "v1.0.0"]).unwrap(), "1.0.0");
        assert_eq!(pick("1.1.0-beta.1", &["v1.1.0-beta.2", "v1.0.0"]).unwrap(), "1.1.0-beta.2");
        assert_eq!(pick("1.0.0", &["v1.1.0-beta.1"]), None);
        assert_eq!(pick(beta, &["v0.7.6-1", "nightly"]), None);
    }

    #[test]
    fn a_beta_must_be_marked_as_a_prerelease_and_a_release_must_not() {
        for tag in ["v1.0.0-beta.6", "v1.0.0"] {
            let mut release = fixture(Source::GitHub, tag);
            release.prerelease = !release.prerelease;
            assert!(info(Source::GitHub, release, None).is_err(), "{tag}");
        }
    }

    #[test]
    fn history_excludes_incomplete_drafts_and_duplicates_and_sorts_numerically() {
        let source = Source::GitHub;
        let mut input: Vec<_> = [
            "v1.0.15", "v1.5.0", "v1.0.15", "v0.4.10", "v1.5.1", "v1.5.2", "v1.5.3", "v1.5.4",
        ]
        .map(|tag| fixture(source, tag))
        .into();
        input[4].draft = true;
        input[5].prerelease = true;
        input[6].assets.pop();
        input[7].assets.remove(0);
        assert_eq!(
            eligible(source, &parse_semver("2.0.0").unwrap(), input)
                .into_iter()
                .map(|i| i.latest_version)
                .collect::<Vec<_>>(),
            ["1.5.0", "1.0.15"]
        );
    }

    #[test]
    fn release_must_match_requested_tag_and_all_urls() {
        let github = Source::GitHub;
        let tag = "v0.5.0";
        assert!(info(github, fixture(github, tag), Some(tag)).is_ok());
        assert!(info(github, fixture(github, tag), Some("v0.5.1")).is_err());
        let mut bad = fixture(github, tag);
        bad.assets[1].browser_download_url =
            format!("https://github.com/someone/else/releases/download/{tag}/{CHECKSUMS_NAME}");
        assert!(info(github, bad, Some(tag)).is_err());
        let mut dup = fixture(github, tag);
        dup.assets.push(fixture(github, tag).assets.remove(0));
        assert!(info(github, dup, Some(tag)).is_err());
    }

    #[test]
    fn launcher_must_match_tag_and_core_stamp() {
        let core = b"MZ...MOONSHINE-BUILD-ID:123456789abc-20261212000000;";
        let mut exe = core.to_vec();
        for c in "VS_VERSION_INFO\0\0".encode_utf16() {
            exe.extend(c.to_le_bytes());
        }
        for word in [0xfeef04bdu32, 0x10000, 5, 0, 5, 0] {
            exe.extend(word.to_le_bytes());
        }
        verify_pair("v0.5.0", core, &exe).unwrap();
        assert!(verify_pair("v0.5.1", core, &exe).is_err());
        exe[20] = b'f';
        assert!(verify_pair("v0.5.0", core, &exe).is_err());
        assert!(build_stamp(b"MZ...MOONSHINE-BUILD-ID:dev;").is_err());
    }

    #[test]
    fn missing_or_null_title_and_notes_use_the_release_tag() {
        for nullable in [false, true] {
            let mut json = serde_json::json!({
                "tag_name":"v0.5.0", "draft":false, "prerelease":false,
                "html_url":"https://github.com/drmemez/Moonshine/releases/tag/v0.5.0"
            });
            if nullable {
                json["name"] = serde_json::Value::Null;
                json["body"] = serde_json::Value::Null;
            }
            let mut release: GitHubRelease = serde_json::from_value(json).unwrap();
            release.assets = fixture(Source::GitHub, "v0.5.0").assets;
            let result = info(Source::GitHub, release, None).unwrap();
            assert_eq!(result.release_name, "v0.5.0");
            assert_eq!(result.notes, "");
        }
    }

    #[test]
    #[ignore = "Live read-only request to the release host"]
    fn official_history_tags_are_usable() {
        for source in [Source::GitHub] {
            let history = list(source).unwrap();
            let first = history.first().expect("no eligible versions");
            let tag = format!("v{}", first.latest_version);
            let exact = release(source, &tag).unwrap();
            assert_eq!(first.asset_url, exact.asset_url);
            assert_eq!(first.checksums_url, exact.checksums_url);
            assert_eq!(first.asset_size, exact.asset_size);
            println!("{source:?}: {} releases through {tag}", history.len());
        }
    }
}
