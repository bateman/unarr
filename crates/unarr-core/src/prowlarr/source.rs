//! Where the definitions come from (decision 7 of the phase): the copy
//! built into the image under everything, the `Definitions` folder over
//! it, and the Servarr server, as the original uses it, filling that
//! folder on start and every day (`UpdateLocalDefinitions`).

use std::io::Read;
use std::path::Path;

use anyhow::Context as _;

/// `https://indexers.prowlarr.com/{DEFINITION_BRANCH}/{DEFINITION_VERSION}/package.zip`.
pub const PACKAGE_URL: &str = "https://indexers.prowlarr.com/master/12/package.zip";

/// The definitions the original's server no longer gives, moved to C#
/// (`_definitionBlocklist`).
pub const BLOCKLIST: &[&str] = &[
    "aither",
    "animeworld",
    "audiobookbay",
    "beyond-hd-oneurl",
    "beyond-hd",
    "blutopia",
    "brsociety",
    "danishbytes",
    "datascene",
    "desitorrents",
    "hdbits",
    "lat-team",
    "mteamtp",
    "mteamtp2fa",
    "reelflix",
    "shareisland",
    "skipthecommercials",
    "tellytorrent",
];

/// The largest package read.
const MAX_PACKAGE_BYTES: usize = 64 * 1024 * 1024;

/// Fetch the package and lay its files over the folder; how many files
/// were written. Each file is written beside its place and renamed into
/// it, so a reader never meets half a file.
pub async fn update(http: &reqwest::Client, url: &str, dir: &Path) -> anyhow::Result<usize> {
    let response = http.get(url).send().await.context("fetching the definitions")?;
    let status = response.status();
    if !status.is_success() {
        anyhow::bail!("HTTP request failed: [{}] [GET] at [{url}]", status.as_u16());
    }
    let data = crate::http::read_body(response, MAX_PACKAGE_BYTES)
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || extract(&data, &dir))
        .await
        .context("extracting the definitions")?
}

/// `ExtractToDirectory(folder, overwrite: true)`, for the `.yml` files at
/// the archive's top level (the package holds nothing else).
pub fn extract(data: &[u8], dir: &Path) -> anyhow::Result<usize> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).context("reading package.zip")?;
    std::fs::create_dir_all(dir)?;
    let mut written = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name()?.to_string();
        if entry.is_dir()
            || name.contains('/')
            || name.contains('\\')
            || name.contains("..")
            || !name.ends_with(".yml")
        {
            continue;
        }
        let mut text = Vec::new();
        entry.read_to_end(&mut text)?;
        let target = dir.join(&name);
        let partial = dir.join(format!(".{name}.part"));
        std::fs::write(&partial, &text)?;
        std::fs::rename(&partial, &target)?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn the_package_is_laid_over_the_folder() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("a.yml", options).unwrap();
            zip.write_all(b"id: a\n").unwrap();
            zip.start_file("../evil.yml", options).unwrap();
            zip.write_all(b"x").unwrap();
            zip.start_file("readme.md", options).unwrap();
            zip.write_all(b"x").unwrap();
            zip.finish().unwrap();
        }
        let dir = std::env::temp_dir().join(format!("unarr-defs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.yml"), "old").unwrap();
        assert_eq!(extract(buf.get_ref(), &dir).unwrap(), 1);
        assert_eq!(std::fs::read_to_string(dir.join("a.yml")).unwrap(), "id: a\n");
        assert!(!dir.join("readme.md").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
