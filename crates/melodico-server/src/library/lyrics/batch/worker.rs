//! The selection lives independently of the job that is currently processing it.
use super::super::{LyricsService, LyricsStatus, provider_lines, read};
use super::{KIND, LyricsMode, queue, settings};
use melodico_core::{
    access::Role,
    jobs::{Job, JobFn},
    library::{
        Error,
        lyrics::{
            ResultKind, Source,
            batch::{LyricsProgress, Outcome},
        },
    },
    metrics::providers::{Call, Operation, lyrics_checkpoint},
    settings::storage::Destination,
    users,
};
use melodico_providers::lrclib::{Record, Unavailable};
use std::{sync::Arc, time::Duration};
use tokio::time::{self, Instant};

/// These errors go to all signed-in clients. Do not include an upstream error,
/// a path, a title or a user in the message.
enum Failure {
    Internal,
    Disabled,
    Offline,
    Access,
}

impl From<Error> for Failure {
    fn from(_: Error) -> Self {
        Self::Internal
    }
}

impl Failure {
    fn message(self) -> String {
        match self {
            Self::Internal => "Could not save lyrics progress",
            Self::Disabled => "LRCLIB disabled",
            Self::Offline => "LRCLIB unavailable",
            Self::Access => "Music administrator required",
        }
        .into()
    }
}

fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

impl LyricsService {
    pub fn job(&self) -> (&'static str, JobFn) {
        let service = self.clone();
        (
            KIND,
            Arc::new(move |job| {
                let service = service.clone();
                Box::pin(async move { service.run(&job).await.map_err(Failure::message) })
            }),
        )
    }

    async fn run(&self, job: &Job) -> Result<(), Failure> {
        let user = job.params()["user"].as_i64().ok_or(Failure::Access)?;
        queue::begin(&self.db, job.id(), job.params()["tracks"].as_str()).await?;
        let mut counters = queue::status(&self.db)
            .await?
            .ok_or(Failure::Internal)?
            .counters;
        job.report(counters.report());
        let mut call = Call::new(Operation::Lyrics);
        let mut cooldown = None;
        while !job.is_cancelled() {
            if counters.retry_at > 0 {
                let ms = u64::try_from(counters.retry_at - now()).unwrap_or_default();
                if ms > 0 {
                    cooldown.get_or_insert_with(|| Operation::Lyrics.throttle());
                    tokio::select! {
                        ()=job.cancelled()=>break,
                        ()=time::sleep(Duration::from_millis(ms.min(1000)))=>{}
                    }
                    self.ensure_enabled(user).await?;
                    continue;
                }
                cooldown = None;
                counters.retry_at = 0;
                queue::defer(&self.db, 0).await?;
                job.report(counters.report());
            }
            let Some((id, version)) = queue::next(&self.db).await? else {
                break;
            };
            let guard = tokio::select! {
                ()=job.cancelled()=>break,
                lock=self.fetch.lock()=>lock,
            };
            let ready = self.lrclib.ready_at().await;
            if ready > Instant::now() {
                drop(guard);
                if ready > Instant::now() + Duration::from_secs(1) {
                    self.defer(job, &mut counters, ready).await?;
                } else {
                    let _wait = Operation::Lyrics.throttle();
                    tokio::select! {
                        ()=job.cancelled()=>break,
                        ()=time::sleep_until(ready)=>{}
                    }
                }
                continue;
            }
            let outcome = self
                .search(job, user, id, &version, &mut counters, &mut call)
                .await?;
            drop(guard);
            if let Some(result) = outcome {
                call = Call::new(Operation::Lyrics);
                counters.advance(result);
                job.report(counters.report());
            }
        }
        Ok(())
    }

    async fn defer(
        &self,
        job: &Job,
        counters: &mut LyricsProgress,
        until: Instant,
    ) -> Result<(), Failure> {
        let delay = until.saturating_duration_since(Instant::now());
        counters.retry_at =
            now() + i64::try_from(delay.as_millis()).map_err(|_| Failure::Internal)? + 1;
        queue::defer(&self.db, counters.retry_at).await?;
        job.report(counters.report());
        Ok(())
    }

    async fn ensure_enabled(&self, user: i64) -> Result<(), Failure> {
        if !users::by_id(&self.db, user)
            .await
            .map_err(|_| Failure::Internal)?
            .is_some_and(|u| {
                !u.disabled && u.access.role == Role::Admin && u.access.libraries.music
            })
        {
            return Err(Failure::Access);
        }
        if settings::lyrics_mode(&self.db)
            .await
            .map_err(|_| Failure::Internal)?
            == LyricsMode::Off
        {
            return Err(Failure::Disabled);
        }
        Ok(())
    }

    async fn candidate(&self, id: i64, version: &str) -> Result<Result<Source, Outcome>, Failure> {
        let kept = match read(self, id, LyricsMode::OnDemand).await {
            Ok((item, current)) if current.recording.as_deref() == Some(version) => {
                return Ok(Ok(item));
            }
            Ok((_, current)) => matches!(
                current.status,
                LyricsStatus::Found | LyricsStatus::Instrumental
            ),
            Err(Error::NotFound) => false,
            Err(e) => return Err(e.into()),
        };
        let outcome = if kept {
            Outcome::Kept
        } else {
            Outcome::Skipped
        };
        Ok(Err(self.skip(id, outcome).await?))
    }

    async fn search(
        &self,
        job: &Job,
        user: i64,
        id: i64,
        version: &str,
        counters: &mut LyricsProgress,
        call: &mut Call,
    ) -> Result<Option<Outcome>, Failure> {
        let item = match self.candidate(id, version).await? {
            Ok(item) => item,
            Err(outcome) => return Ok(Some(outcome)),
        };
        self.ensure_enabled(user).await?;
        if job.is_cancelled() {
            return Ok(None);
        }
        // Finish a request already sent, including its checkpoint and any
        // Retry-After, before honoring a stop. A resume must never replay it.
        let response = self
            .lrclib
            .lookup_attempt(
                item.artist.as_deref().ok_or(Failure::Internal)?,
                item.title.as_deref().ok_or(Failure::Internal)?,
                item.album.as_deref(),
                (item.duration_ms + 500) / 1000,
                call,
            )
            .await;
        if let Err(Unavailable::Retry(until)) = response {
            call.backoff();
            self.defer(job, counters, until).await?;
            return Ok(None);
        }
        let _album = melodico_scanner::sync::lock(item.album_id).await;
        let current = match self.candidate(id, version).await? {
            Ok(item) => item,
            Err(outcome) => return Ok(Some(outcome)),
        };
        if current.album_id != item.album_id || current.path != item.path {
            return Ok(Some(self.skip(id, Outcome::Skipped).await?));
        }
        let record = response.map_err(|_| Failure::Offline)?;
        let outcome = self.save(&current, record, counters).await?;
        Ok(Some(outcome))
    }

    async fn skip(&self, id: i64, outcome: Outcome) -> Result<Outcome, Failure> {
        let skipped = queue::skip(&self.db, id, outcome).await?;
        lyrics_checkpoint(skipped);
        Ok(skipped)
    }

    async fn save(
        &self,
        item: &Source,
        record: Option<Record>,
        counters: &mut LyricsProgress,
    ) -> Result<Outcome, Failure> {
        let mut synced = false;
        let encoded;
        let result = match record {
            None => ResultKind::Missing,
            Some(rec) if rec.instrumental => ResultKind::Instrumental,
            Some(rec) => {
                let Some(lines) = provider_lines(rec) else {
                    // A valid record with no usable text says nothing about
                    // provider availability. Only 404 is a cached absence.
                    return self.skip(item.id, Outcome::Unusable).await;
                };
                synced = lines.first().is_some_and(|line| line.start.is_some());
                encoded = serde_json::to_string(&lines).map_err(|_| Failure::Internal)?;
                ResultKind::Found(&encoded)
            }
        };
        let folder = settings::lyrics(&self.db)
            .await
            .map_err(|_| Failure::Internal)?
            .storage
            == Destination::Album;
        let outcome = queue::save(&self.db, item, result, folder, synced).await?;
        lyrics_checkpoint(outcome);
        if folder && !matches!(outcome, Outcome::Skipped | Outcome::Missing) {
            let root = self.music_dir.as_deref().ok_or(Failure::Internal)?;
            melodico_scanner::lyrics::flush(&self.db, root, item.id)
                .await
                .map_err(|_| Failure::Internal)?;
            if queue::pending(&self.db, item.id).await? {
                counters.pending += 1;
            }
        }
        Ok(outcome)
    }
}
