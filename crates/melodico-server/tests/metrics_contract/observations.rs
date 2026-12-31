use super::{Db, Duration, metrics};
use melodico_core::metrics::delivery::{Api, File, Playback};
pub(super) fn access_samples() {
    use melodico_core::metrics::{AuthChannel, AuthResult, RateLimit};
    metrics().authentication(AuthChannel::App, AuthResult::Limited);
    metrics().rate_limited(RateLimit::App);
    metrics()
        .music_sync(melodico_core::metrics::MusicUpdate::Queue)
        .accepted();
}

pub(super) fn http_samples() {
    metrics().subsonic("ping", melodico_core::metrics::SubsonicResult::Ok);
    drop(metrics().subscribe());
    drop(metrics().handler("/healthz"));
}

pub(super) async fn record_archives(db: &Db, dir: &std::path::Path) {
    use melodico_core::{
        backup,
        jobs::{Jobs, Trigger},
    };
    let jobs = Jobs::new(
        db.clone(),
        melodico_core::events::Events::default(),
        [("backup", backup::job(db.clone(), dir))],
    )
    .await
    .unwrap();
    jobs.start("backup", Trigger::Schedule).await.unwrap();
    let staged = tempfile::tempdir().unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let files = backup::snapshots(&dir.join("backups")).unwrap();
            if let Some(file) = files.last() {
                std::fs::copy(
                    dir.join("backups").join(&file.file),
                    staged.path().join(format!("restore-{}", file.file)),
                )
                .unwrap();
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    jobs.stop(Duration::from_secs(2)).await;
    assert!(backup::restore::apply_pending(staged.path()).is_some());
}

pub(super) async fn record_collection(db: &Db) {
    use melodico_core::metrics::{CollectionHistory, LibraryKind};
    sqlx::raw_sql(
        "INSERT INTO folders (id,path,name,mtime) VALUES (1,'example','example',0);
         INSERT INTO albums (id,folder_id,title,sort_title,track_count) VALUES (1,1,'example','example',1);
         INSERT INTO album_documents (album_id,state) VALUES (1,json_object('pending',1))"
    ).execute(db.write()).await.unwrap();
    CollectionHistory::default().refresh(db).await.unwrap();
    LibraryKind::Music.collection_write(None);
}

pub(super) async fn record_jobs(db: &Db) {
    use melodico_core::jobs::{JobFn, Jobs, Trigger};
    let wait: JobFn = std::sync::Arc::new(|job| {
        Box::pin(async move {
            job.cancelled().await;
            Ok(())
        })
    });
    let jobs = Jobs::new(
        db.clone(),
        melodico_core::events::Events::default(),
        [("backup", wait)],
    )
    .await
    .unwrap();
    jobs.start("backup", Trigger::Schedule).await.unwrap();
    assert!(jobs.start("backup", Trigger::Schedule).await.is_err());
    jobs.stop(Duration::from_secs(2)).await;
}

pub(super) fn exercise_providers() {
    use melodico_core::{
        ai::Function,
        metrics::providers::{Call, CoverChoice, Operation, Outcome, Rejection},
    };

    CoverChoice::Imported.record();
    drop(Operation::Lyrics.throttle());
    Rejection::Quota.record(Function::CoverPrompt);
    let mut image = Call::new(Operation::GoogleImage);
    image.start();
    image.operation().usage(Some(1), None);
    image.end(Outcome::Ok);

    let mut call = Call::new(Operation::BookSearch);
    call.start();
    call.end(Outcome::ServerError);
    call.start();
    call.end(Outcome::Ok);
}

pub(super) async fn exercise_caches() {
    use melodico_core::metrics::caches::{Cache, Reuse, image_evicted};
    Cache::BookCover.lookup(Reuse::Hit);
    image_evicted();
    drop(Cache::Waveform.build());
    let mut pending = std::pin::pin!(Cache::Waveform.wait_for(std::future::pending::<()>()));
    assert!(futures_util::poll!(&mut pending).is_pending());
}

pub(super) fn exercise_radio() {
    use melodico_core::metrics::radio::{Decision, Opening, Slot, capacity};
    let mut relay =
        melodico_core::metrics::radio::Relay::new(tokio_util::sync::CancellationToken::new());
    relay.read(Duration::ZERO, 10);
    relay.finish(melodico_core::metrics::radio::End::Eof);
    melodico_core::metrics::radio::icy_blocks(1, 1);
    melodico_core::metrics::radio::shoutcast_fallback(true);
    capacity(20);
    let _slot = Slot::acquired();
    let mut open = Opening::new(Api::Rest, true);
    open.result = Decision::Ok;
}

pub(super) fn record_playback() {
    let registry = metrics();
    registry.audio_range(
        File::Music,
        Api::Rest,
        melodico_core::metrics::ranges::Selection::Partial,
    );
    let mut transfer = registry.playback(
        Playback::Original(File::Music),
        Api::Rest,
        Some(42),
        tokio_util::sync::CancellationToken::new(),
    );
    transfer.chunk(42);
    registry
        .download(
            melodico_core::metrics::downloads::Download::Track,
            Some(12),
            tokio_util::sync::CancellationToken::new(),
        )
        .chunk(12);
    registry.playback_capacity(4);
    let mut admission = registry.admission();
    admission.global();
    drop(admission.admitted());
    {
        use melodico_core::metrics::encoder::{Encoding, Outcome};
        let mut process = registry.encoder(
            Encoding::Opus128,
            tokio_util::sync::CancellationToken::new(),
        );
        process.spawned();
        process.output();
        process.reaped();
        process.outcome(Outcome::Success);
    }
    registry.book_failure(melodico_core::metrics::book_media::FailureKind::Unreadable);
    {
        use melodico_core::metrics::book_progress::{Operation, Outcome};
        registry.book_progress(Operation::Auto, Outcome::Stale, Duration::ZERO);
    }
    {
        use melodico_core::metrics::bookmarks::{Operation, Outcome};
        registry.bookmark(
            Api::Subsonic,
            Operation::Create,
            Outcome::Conflict,
            Duration::ZERO,
        );
    }
}
