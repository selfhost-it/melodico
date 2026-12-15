//! The job `radio_catalog`: the stations of radio-browser, page by page, into the catalog in SQLite
//! (`melodico_core::radio`), and the raw answer, compressed, in
//! `{data_dir}/radio/catalog-YYYYMMDD.json.zst` (UTC date; only the latest is kept). It runs every
//! week (`schedule.radio`) and when an admin asks, never on its own otherwise.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_compression::tokio::write::ZstdEncoder;
use melodico_core::db::Db;
use melodico_core::jobs::{Job, JobFn, Progress};
use melodico_core::radio::{self, Import};
use tokio::fs::File;
use tokio::io::AsyncWriteExt;
use url::Url;

use super::RadioBrowser;

/// Stations per request: a page is about 10 MB of JSON, and the memory of an update stays near
/// that of one page whatever the size of the catalog.
pub const PAGE_SIZE: usize = 10_000;

/// The work of the job `radio_catalog`, with `servers` (`radio_browser.servers`) or those of
/// the DNS.
pub fn job(db: Db, data_dir: &Path, servers: Option<Vec<Url>>) -> JobFn {
    job_from(db, data_dir, servers, PAGE_SIZE)
}

/// The work of the job with `servers` in place of those of the DNS, `page_size` stations per
/// request: for tests.
pub fn job_from(db: Db, data_dir: &Path, servers: Option<Vec<Url>>, page_size: usize) -> JobFn {
    let dir = data_dir.join("radio");
    Arc::new(move |job: Job| {
        let (db, dir, servers) = (db.clone(), dir.clone(), servers.clone());
        Box::pin(async move {
            let client = match servers {
                Some(servers) => RadioBrowser::new(servers)?,
                None => RadioBrowser::discover().await?,
            };
            update(&job, &db, &dir, &client, page_size.max(1)).await
        })
    })
}

/// Downloads the catalog into a new table and a new file; both replace the old ones only once
/// the download is complete.
async fn update(
    job: &Job,
    db: &Db,
    dir: &Path,
    client: &RadioBrowser,
    page_size: usize,
) -> Result<(), String> {
    let before = radio::count(db).await?;
    tokio::fs::create_dir_all(dir).await.map_err(on(dir))?;
    let name = format!(
        "catalog-{}.json.zst",
        jiff::Timestamp::now().strftime("%Y%m%d")
    );
    let file = dir.join(&name);
    let part = dir.join(format!("{name}.part"));
    let mut import = Import::begin(db).await?;
    let downloaded: Result<(), String> = async {
        let mut raw = Raw::create(&part).await.map_err(on(&part))?;
        download(job, client, page_size, before, &mut raw, &mut import).await?;
        raw.finish().await.map_err(on(&part))
    }
    .await;
    if let Err(e) = downloaded {
        import.abort().await;
        tokio::fs::remove_file(&part).await.ok();
        return Err(e);
    }
    let (stations, skipped) = (import.stations(), import.skipped());
    // The old raw file goes only once the new table has replaced the old one.
    let swapped = match import.finish().await {
        Ok(_) => tokio::fs::rename(&part, &file).await.map_err(on(&file)),
        Err(e) => Err(e),
    };
    if let Err(e) = swapped {
        tokio::fs::remove_file(&part).await.ok();
        return Err(e);
    }
    remove_others(dir, &name).await?;
    job.report(Progress {
        percent: 100,
        message: Some(format!("{stations} stations")),
        counters: [("stations", stations), ("skipped", skipped)]
            .map(|(key, value)| (key.to_owned(), value))
            .into(),
    });
    Ok(())
}

/// Asks for pages of `page_size` stations until a shorter one. The percent counts on the size of
/// the catalog before the update (`before`). An answer with no station, or with fewer than half
/// of `before`, is an error: a server that is resyncing must not empty the catalog.
async fn download(
    job: &Job,
    client: &RadioBrowser,
    page_size: usize,
    before: u64,
    raw: &mut Raw,
    import: &mut Import,
) -> Result<(), String> {
    let (limit, mut offset) = (page_size.to_string(), 0_usize);
    loop {
        if job.is_cancelled() {
            return Err("cancelled".to_owned());
        }
        let start = offset.to_string();
        let query = [
            ("hidebroken", "true"),
            ("limit", &limit),
            ("offset", &start),
        ];
        let page = client.get("json/stations", &query).await?;
        let stations = radio::parse(&page)?;
        raw.append(&page)
            .await
            .map_err(|e| format!("radio catalog file: {e}"))?;
        drop(page);
        import.add(&stations).await?;
        offset += stations.len();
        let done = u64::try_from(offset).unwrap_or(u64::MAX);
        job.report(Progress {
            percent: u8::try_from((done * 100).checked_div(before).unwrap_or(0).min(99))
                .unwrap_or(99),
            message: Some(format!("{} stations", import.stations())),
            counters: [
                ("stations", import.stations()),
                ("skipped", import.skipped()),
            ]
            .map(|(key, value)| (key.to_owned(), value))
            .into(),
        });
        if stations.len() < page_size {
            return enough(import.stations(), before);
        }
    }
}

/// Ok if `stations` can replace a catalog of `before` stations.
fn enough(stations: u64, before: u64) -> Result<(), String> {
    if stations == 0 || stations < before / 2 {
        return Err(format!(
            "radio-browser sent {stations} stations for a catalog of {before}: the catalog stays as it was"
        ));
    }
    Ok(())
}

/// The raw catalog: the stations of every page in one JSON array, compressed with zstd.
struct Raw {
    out: ZstdEncoder<File>,
    empty: bool,
}

impl Raw {
    async fn create(path: &Path) -> io::Result<Self> {
        let mut out = ZstdEncoder::new(File::create(path).await?);
        out.write_all(b"[").await?;
        Ok(Self { out, empty: true })
    }

    /// Adds the stations of `page`, a JSON array.
    async fn append(&mut self, page: &[u8]) -> io::Result<()> {
        let items = page
            .trim_ascii()
            .strip_prefix(b"[")
            .and_then(|page| page.strip_suffix(b"]"))
            .unwrap_or_default()
            .trim_ascii();
        if items.is_empty() {
            return Ok(());
        }
        if !self.empty {
            self.out.write_all(b",").await?;
        }
        self.empty = false;
        self.out.write_all(items).await
    }

    async fn finish(mut self) -> io::Result<()> {
        self.out.write_all(b"]").await?;
        self.out.shutdown().await?;
        self.out.into_inner().sync_all().await
    }
}

/// Deletes the catalog files in `dir` but `keep`, and the unfinished ones.
async fn remove_others(dir: &Path, keep: &str) -> Result<(), String> {
    let mut entries = tokio::fs::read_dir(dir).await.map_err(on(dir))?;
    while let Some(entry) = entries.next_entry().await.map_err(on(dir))? {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let catalog = name.starts_with("catalog-")
            && (name.ends_with(".json.zst") || name.ends_with(".json.zst.part"));
        if catalog && name != keep {
            let path: PathBuf = entry.path();
            tokio::fs::remove_file(&path).await.map_err(on(&path))?;
        }
    }
    Ok(())
}

/// The message of an I/O error on `path`.
fn on(path: &Path) -> impl FnOnce(io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}
