# Metrics

melodico can serve metrics for Prometheus. The listener is off by default. The code is in
`crates/melodico-core/src/metrics.rs` and `crates/melodico-server/src/metrics.rs`.

## Serving

- Set `MELODICO_METRICS__ENABLED=true` or `false` and restart to override the file setting.
  The switch controls the listener. In-memory counters still update when it is off.
- With `metrics.enabled = true` (see [configuration.md](configuration.md#metrics)), `GET /metrics` answers
  on `metrics.listen` (default `127.0.0.1:9747`). That address serves nothing else, and the main port
  never serves `/metrics`.
- The metrics need no sign-in. Keep `metrics.listen` on loopback or on a network only Prometheus reaches.
- The format is the OpenMetrics text format (`application/openmetrics-text; version=1.0.0`), which
  Prometheus reads.
- Prometheus pulls the metrics. melodico never pushes them to a monitoring service. A test checks that the default setup opens no connection
  to the outside at start. Configured services such as OIDC can connect at startup.

## Enable and verify

To use the default loopback listener, set the following in the environment
file of the service and restart the process.

```sh
MELODICO_METRICS__ENABLED=true
MELODICO_METRICS__LISTEN=127.0.0.1:9747
```

With the supplied systemd unit run `sudo systemctl restart melodico` after
editing its environment file. With Compose use `docker compose up -d` so
the container picks up the changed environment. Container loopback reaches
only processes inside that network namespace. A collector in a separate
container needs a reachable address on a restricted private network. Do
not publish this unauthenticated listener on a public interface.

From the same network namespace as melodico, check the response and version.

```sh
curl -fsS http://127.0.0.1:9747/metrics | grep '^melodico_build_info'
```

For a collector sharing this loopback address, add a job under
`scrape_configs` in its Prometheus configuration.

```yaml
scrape_configs:
  - job_name: melodico
    static_configs:
      - targets: ["127.0.0.1:9747"]
```

After reloading the collector, check the target and query
`up{job="melodico"}`. A value of 1 means the latest scrape succeeded.
A zero means a failed scrape, even if the application still serves
`/healthz` on its main port. A missing target provides no current evidence.

To turn the listener off, set `MELODICO_METRICS__ENABLED=false`, restart
and repeat the local check. The metrics port should no longer answer.
An empty variable leaves the TOML setting in force. Disabling the endpoint
does not delete previously stored samples. Remove or disable the associated
scrape job if the absence is intentional. The application opens no new
browser connection for metrics and sends no telemetry to Prometheus.

## Investigating a change

[Playback](#audio-delivery) · [Downloads](#downloads) · [FFmpeg](#transcode-admission) ·
[Radio](#radio-relay) · [Audiobooks](#audiobook-delivery) · [SQLite](#sqlite-files) ·
[Jobs](#background-jobs) · [Libraries](#library-scans) · [Services](#external-services) ·
[Caches](#cache-reuse)

Start with one target. Check `up`, scrape gaps and `melodico_build_info`.
Compare the same workload and hour across versions, avoiding windows that
straddle a restart. These examples assume a single server. Add job and
instance selectors when a collector scrapes multiple targets.

### Slower playback

Show audio bytes per second and terminal outcomes in separate panels.
For bits per second multiply the byte rate by eight. Keep downloads
separate. Range requests, retries and seeking can create many bodies
for one piece of audio.

```promql
sum by (medium, api, mode) (rate(melodico_audio_bytes_total[5m]))
```

```promql
sum by (medium, result) (increase(melodico_audio_streams_ended_total[1h]))
```

Check the number of observations before interpreting a percentile.
For a quiet library use longer windows, totals and the mean. Show an
empty panel when the denominator is zero or missing.

```promql
sum by (medium, mode) (increase(melodico_audio_first_chunk_seconds_count[1h]))
```

```promql
histogram_quantile(0.95, sum by (medium, mode, le) (rate(melodico_audio_first_chunk_seconds_bucket[1h])))
```

Correlate header latency, encoder waits and first output with these times.
The intervals can overlap. Adding their percentiles does not give a startup
time. For live streams compare upstream read time and downstream bytes.
A client can stop reading because it has enough buffered audio.

For HTTP/3, group protocol measurements at the public proxy by time
window. The server sees the proxy connection. A spike in early closes
alone cannot establish a protocol failure. Compare equivalent loads
over HTTP/2 and HTTP/3, including range mix, status, bytes and resets.
Client time to audible sound, rebuffering and completed listening need
independent player evidence. This listener collects no browser events.

### Storage pressure and scheduled work

Compare pool waits with selected query times, database growth and the
start of scan or backup jobs. Verify the age of the size sample before
interpreting a flat line. A growing WAL can be temporary.

```promql
histogram_quantile(0.95, sum by (pool, le) (rate(melodico_db_acquire_seconds_bucket[1h])))
```

```promql
histogram_quantile(0.95, sum by (operation, le) (rate(melodico_db_query_seconds_bucket[1h])))
```

```promql
sum by (kind, origin) (increase(melodico_job_starts_total[1h]))
```

```promql
sum by (cache, result) (increase(melodico_cache_lookups_total[1h]))
```

Plot CPU, resident memory, disk I/O, service limits, restarts and
out-of-memory events from the operating system or container alongside
application measures. Account for FFmpeg children once. Separate first
indexing from subsequent scans. In a weekly comparison, keep the sample
counts, scrape coverage, workload and version boundaries with each result.

## Metrics

| Metric | Type | Labels | What |
| --- | --- | --- | --- |
| `melodico_build_info` | gauge | `version` | Always 1 for the running public package version |
| `melodico_process_start_time_seconds` | gauge | | Process start at program entry in Unix seconds |
| `melodico_runtime_wakeup_delay_seconds` | histogram | | Time between a monotonic timer deadline and its actual wakeup |
| `melodico_runtime_missed_ticks_total` | counter | | Whole additional deadlines skipped during a delayed wakeup |
| `melodico_http_requests_total` | counter | `method`, `route`, `status` | HTTP requests |
| `melodico_http_request_duration_seconds` | histogram | `method`, `route` | Time until the response starts, from 1 ms to 16 s |
| `melodico_http_handlers_active` | gauge | `api` | Handlers still waiting to return headers |
| `melodico_http_handler_ends_total` | counter | `api`, `result` | One outcome per handler, including dropped futures |
| `melodico_subsonic_requests_total` | counter | `operation`, `result` | Logical Subsonic responses including errors under HTTP 200 |
| `melodico_sse_active` | gauge | | Open event subscriptions |
| `melodico_sse_connection_seconds` | histogram | | Time between subscription and end, buckets from 0.5 s to 4 h |
| `melodico_sse_ends_total` | counter | `reason` | One outcome per subscription |
| `melodico_sse_skipped_events_total` | counter | | Messages skipped due to receiver lag |
| `melodico_auth_attempts_total` | counter | `channel`, `result` | Sign-in decisions and session checks |
| `melodico_rate_limit_rejections_total` | counter | `scope` | Requests refused by a local access limiter |
| `melodico_music_sync_total` | counter | `operation`, `result` | Outcomes of music queue writes |
| `melodico_music_sync_seconds` | histogram | `operation` | Time in the queue save function, including lock waits |
| `melodico_jobs_failed_total` | counter | `kind` | Jobs that ended failed since the start |
| `melodico_db_connections` | gauge | `pool` (`read`, `write`), `state` (`busy`, `idle`) | Open database connections |
| `melodico_db_connections_max` | gauge | `pool` | The most connections of the pool |
| `melodico_scan_duration_seconds` | histogram | `scope` (`full`, `partial`) | Successful music scans, from 0.1 s to about 27 minutes |
| `melodico_scan_tracks_total` | counter | `change` (`added`, `changed`, `moved`, `missing`, `removed`, `failed`) | Changes and read failures in successful music scans ([scan.md](scan.md)) |
| `melodico_streams_active` | gauge | | Active music and audiobook streams, original or transcoded, including track and album downloads ([streaming.md](streaming.md)) |
| `melodico_transcodes_active` | gauge | | Active transcoded responses, until their body guard drops ([streaming.md](streaming.md#transcoding)) |
| `melodico_cache_bytes` | gauge | `cache` (`images`) | Bytes the cache takes on disk ([images.md](images.md)) |

- `api` groups paths into `rest` (/api), `subsonic` (/rest), `assets` (/_app and static icons
  and manifest) and `other`. This includes unknown paths within each prefix.
- Handler results are `timeout` for HTTP 408 or 504, `panic` for caught panics, `response` for any other
  response including ordinary HTTP errors, and `cancelled` when dropped before headers.
  Only returned responses contribute to route counts and times. The integration test
  `cargo test -p melodico-server --test metrics_handlers` exercises these cases.
- Subsonic groups calls into `catalog`, `search`, `audio` (including signed radio), `cover`, `sync`
  and `other`. Each logical reply counts once as `ok`, `auth`, `forbidden`, `missing`, `invalid`,
  `busy`, `internal` or `other`. Failures before method dispatch (e.g. form read timeout)
  appear only in HTTP metrics. A successful binary reply records headers, regardless of
  subsequent body delivery. A missing required encoder counts as `internal`,
  while exhausted playback capacity counts as `busy`. Run `cargo test -p melodico-server --test metrics_subsonic`.
- SSE outcomes distinguish `shutdown`, `session_ended`, `error` during session checks, `lagged`
  receivers, `unknown` channel closure and `client_left` for bodies dropped without an observed
  server cause. A new subscription alone cannot identify a reconnection. A lag count covers
  messages lost before audience filtering, so it cannot quantify visible updates lost by a user.
  Run `cargo test -p melodico-server --test metrics_events` for a deterministic slow reader.
- Authentication separates `web` password sign-in, `session` cookie validation, `app` key checks
  and `oidc` callbacks or failed starts. Missing cookies and successful OIDC starts do not count.
  Compare `denied` (credentials or policy), `limited`, `error` (including unavailable or failed
  OIDC flows) and `ok` within each channel. Session checks can occur on every signed-in request.
- Access limiter scopes are `login` for password sign-in, `app` for app credentials, `api` for
  password changes or links and `other` for setup. Delays alone and AI quotas are excluded.
  A throttled sign-in appears in both counters. Run `cargo test -p melodico-server --test metrics_access`.
- Music synchronization separates web choices (`queue`), automatic web saves (`progress`),
  and Subsonic queue saves (`app`). Count `accepted` after commit, `ignored` for repeated or
  superseded saves, `failed` for validation or storage failures and cancelled saves without
  a confirmed result. A dropped response after commit still counts as accepted. Requests that
  never reach queue storage are outside this metric, as are audiobook updates.
  Run `cargo test -p melodico-server --test metrics_sync` for a replay and cancellation.
- `route` is the route template, such as `/api/admin/export`, or `unmatched` for a path no route
  matches. It is never the path, so names and ids from users stay out and the series stay few.
- `method` is `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE`, `OPTIONS`, or `other` for any other
  method a client sends.
- For a stream (events, a download) the duration ends when the response starts, not when the stream
  ends.
- `busy` counts open connections away from the pool at scrape time. A long write
  can occupy the single writer and delay other writes.

## Runtime timer

Only the enabled metrics listener schedules a one-second timer. It observes one
delay on waking, skips missed deadlines and resumes on the original schedule.
A 2.3 second delay therefore adds one observation and two missed ticks.
A suspended monotonic clock may exclude machine sleep. A slow wakeup alone
cannot identify CPU contention, blocking work or host scheduling as the cause.

Compare a five-minute p95 to the sample count and missed ticks for each target.

```promql
histogram_quantile(0.95, rate(melodico_runtime_wakeup_delay_seconds_bucket[5m]))
increase(melodico_runtime_wakeup_delay_seconds_count[5m])
increase(melodico_runtime_missed_ticks_total[5m])
```

A continuously running timer normally has about 300 observations per five minutes.
A process restart, missing scrapes or a long stall can reduce coverage. Delays
above the last finite bucket (16.384 seconds) cannot be resolved by this percentile.

## SQLite files

With the listener enabled, startup and subsequent one-minute samples read metadata
only for the database and its two sidecars. No file reads run during scrapes.
`melodico_database_file_bytes{file="db|wal|shm"}` reports the latest logical length
for each file. An absent WAL or SHM counts as zero. A missing database or an
inspection failure increments `melodico_database_size_errors_total{file}` and
leaves the affected length unchanged (absent before the first good sample).
`melodico_database_size_last_success_timestamp_seconds` stays zero until all three
checks succeed. Compare it to the current time before interpreting growth over a
day. Sampling can miss transient peaks. Allocated WAL length does not reveal
how many pages still need a checkpoint.

## SQLite connection waits

`melodico_db_acquire_seconds{pool}` measures each `read` or `write` checkout,
including opening or testing the connection. `melodico_db_acquires_total{pool,result}`
counts `ok`, `timeout`, `closed`, `cancelled` (dropped while waiting) and `error`.
Both explicit and implicit application checkouts count, including streamed SQL
and transaction entry. The clock stops before the first statement, even for
`BEGIN IMMEDIATE`. A transaction or a streamed result pays once. Opening
the pools, running migrations, and standalone connections are outside this scope.

`melodico_db_contention_total{pool,reason}` counts connection timeouts (`timeout`)
and observed SQLite `busy` and `locked` errors (including extended codes)
on acquisition, transaction entry and statements run directly on a pool.
Errors within arbitrary caller-held connections and transactions can be missed.
Compare five-minute rates and wait histograms with sample counts. A successful
SQLite lock retry is invisible to the contention counter.

## Comparing runs

Use `melodico_build_info == 1` to identify a release and
`time() - melodico_process_start_time_seconds` for the process age in seconds.
Match the same target and time window. The version appears only on the build
gauge. Counters and histograms restart with the process. A family without
observations can be absent, including its type metadata.

## Adding a metric

Register it in its domain under `crates/melodico-core/src/metrics/`, add a
recording method to `Metrics` and document it here. Use only a short fixed
set of label values. Exclude request paths, names and identifiers. Exercise
every new family in the exposition contract test.

## Audio delivery

The following names use the `melodico_` prefix. The delivery labels are
`medium` (music, audiobook or radio), `api` (rest or subsonic) and `mode`
(original or transcode for files, live for radio).

| Metric | Type | Labels | Observation |
| --- | --- | --- | --- |
| `audio_streams_started_total` | counter | delivery | Playback bodies opened |
| `audio_streams_active` | gauge | delivery | Open bodies without a terminal result |
| `audio_bytes_total` | counter | delivery | Actual data offered to HTTP after filtering, padding or truncation |
| `audio_first_chunk_seconds` | histogram | medium, mode | Open to first nonempty body chunk, when present |
| `audio_stream_duration_seconds` | histogram | medium, mode | Open to the end of the body |
| `audio_streams_ended_total` | counter | delivery, result | One terminal result per body |

`complete` means the application supplied the expected bytes or reached clean EOF
on a file of unknown length. A complete range may cover only a few seconds.
`upstream_end` is EOF on a live relay. A premature EOF with known length is
`short_read`, an explicit body error is `io_error`, a dropped body is
`early_close`, server cancellation is `shutdown` and an inconsistent length
can give `unknown`. Early close can follow an intentional seek.

Bytes accumulate locally until a MiB, a chunk after one second or the end of
the body. A blocked stream may therefore have an unreported tail. Use
`sum by (medium, mode) (rate(melodico_audio_bytes_total[5m]))` for bytes
per second. These observations end at the application. Neither arrival at the
client nor successful listening follows from a completed body.

For file playback, `audio_range_requests_total{medium,api,result}` counts
`partial` (206), `not_modified` (304), `unsatisfiable` (416), and three
kinds of 200. A positive transcode `offset` takes precedence over an
`ignored` Range, which includes an If-Range mismatch. Other responses with
status 200 count as `full`. HEAD, 304, 416 and rejected requests never open
a playback body. Include both GET and POST when comparing Subsonic file
playback with proxy logs, including form submissions. No position or validator appears in a label.

## Downloads

Use `melodico_download_bytes_total`, `melodico_downloads_active` and
`melodico_download_duration_seconds` by `kind` (track_file, album_zip,
audiobook_file, audiobook_zip). `melodico_downloads_total` adds the same
terminal `result` as file playback. Measurement covers successful file
and ZIP bodies from both APIs, including range bytes and ZIP framing.
An archive can fail after HTTP 200. HEAD, permission failures and missing
files rejected before delivery do not contribute. The historical
`melodico_streams_active` still includes downloads. Playback metrics
exclude them.

## Transcode admission

`melodico_transcode_slots_max` is the available playback capacity after
encoder detection (zero when unavailable). `melodico_transcode_slots_in_use`
counts global permits until release, including startup and cleanup.
`melodico_transcode_waiting` counts unresolved attempts. Each attempt
observes `melodico_transcode_wait_seconds` for the user permit, then for
the global permit if reached, under one shared timeout. The `scope` label
is `user` or `global`, with no account identifier.

`melodico_transcode_admissions_total{result}` counts one decision per
attempt, including `cancelled`, `user_busy`, `global_busy` and `admitted`.
`unavailable` is a quality policy refusal when the required encoder is
unavailable. HEAD probes do not count as attempts. An admitted request may subsequently fail to launch.

## FFmpeg playback processes

Group these `melodico_` series by `profile` (mp3_128, mp3_320 or opus_128).
Analysis and waveform jobs are separate.

- `transcode_processes_active` and `transcode_process_seconds` run from a
  successful start until the child is reaped. This measures wall time.
  The permit can remain in use during the final input check.
- `transcode_first_output_seconds` ends at the first nonempty child output,
  before HTTP framing, truncation or padding. A silent child has no sample.
- `transcode_processes_total` records one `result`, including `spawn_error`
  for failed launch, `exit_error`, `read_error`, `no_output` for silence or
  an output timeout, `slow_consumer` on a blocked send timeout, `cancelled`
  for a dropped receiver, `shutdown` for server cancellation or `success`.
  Even a complete padded response can end the child early.

## Audiobook delivery

REST and Subsonic playback use the shared file observer. Multiple internal
chapters can belong to a single file request. The REST download observer
distinguishes single files and archives. `melodico_audiobook_media_errors_total`
counts a missing catalog selection (`missing`), a selected audio file that
cannot be opened (`unreadable`, including a file gone since the scan),
a rejected transcode `invalid_offset` or `other` selection errors.
A ZIP entry that fails to open can also terminate its download with an
I/O error. Cover requests are outside these counters.

## Resume reliability

`melodico_audiobook_progress_total{operation,result}` and
`melodico_audiobook_progress_seconds{operation}` cover REST book detail
reads including progress (`read`), reset and ordered writes. Write time
covers the database operation including lock acquisition and commit.
A save using the absolute position because the referenced file or
offset is no longer available counts as `file_fallback` if committed.
A repeated sequence stays `stale` even if a reset removed its result.
Other successful saves of a finished position count once under `finish`.
Otherwise distinguish `save_auto` and `save_explicit`. An accepted write,
a repeated or older sequence (`stale`) and an automatic save superseded
by another device (`other_device`) can all receive 2xx. Missing records
count as `missing`, other failures as `error`. No position is exported.

## Bookmarks

`melodico_bookmark_operations_total{api,operation,result}` covers REST
notes and Subsonic resume bookmarks. `melodico_bookmark_operation_seconds`
groups elapsed time by operation (read, create, update or delete). Totals
start after authorization and request parsing. Use API failure metrics for
earlier rejections. An application can receive success while a protected
position survives a conflicting Subsonic edit or a delayed delete for an
older file. These count as `conflict`. A repeated delete with no current
position is idempotent. Other results are `ok`, `missing` and `error`.

## Selected SQL operations

`melodico_db_query_seconds{operation}` times selected statements after checkout
through the final returned row, including driver work and row decoding.
`melodico_db_queries_total{operation,result}` distinguishes `ok`, `error` and
`cancelled`. These statements also contribute observed lock failures.
`melodico_db_operation_seconds{operation}` measures the surrounding operation,
including its own checkouts and processing, through early returns and cancellation.

| Operation | Selected statements | Surrounding operation |
| --- | --- | --- |
| `search` | Ranked hits per requested category | Search across categories |
| `tracks` | Track count and page rows | Page including credits |
| `books` | Audiobook count and cards | Audiobook page |
| `scan_write` | Insert or update of a track | Track write inside the scanner batch |
| `progress` | Replacement of audiobook progress | Save including ordering and transaction |
| `playlist` | Visible playlist summaries | Opening a playlist page |
| `radio_catalog` | Station list, totals and countries | Catalog overview |

Use five-minute histogram deltas with the corresponding counts. These groups
exclude other SQL, including generic metadata lookups, migrations and maintenance.
Some queries run in parallel or independently of a page request. Totals cannot
be subtracted to infer checkout time. No query text or parameters become labels.

## Background jobs

The `kind` values are `scan`, `backup`, `restore`, `export`, `radio_catalog`,
`lyrics_batch` and `library_transfer`. The latter writes the portable collection.

- `melodico_jobs_active{kind}` counts workers currently executing.
  `melodico_job_starts_total{kind,origin}` distinguishes `manual` (including a
  single folder), `watcher` and `scheduled` (including startup catch-up).
- `melodico_job_duration_seconds{kind}` and `melodico_job_runs_total{kind,result}`
  cover work through exit. Outcomes are `ok`, `failed`, `cancelled`, `panic` and
  `shutdown`. The existing failed-state counter overlaps these outcomes.
  A hard process kill can lose the final observation. The listener may close
  before shutdown. `melodico_job_interrupted_at_start{kind}` is 1 when the latest
  saved run at startup was interrupted, including unfinished jobs recovered
  during startup. This snapshot remains fixed until the next process start.
- `melodico_job_rejections_total{kind,reason}` counts refused requests for known
  kinds. Reasons are `duplicate`, `busy` (backup and restore exclude each other),
  `disabled` (unregistered) and `other` (database or preparation).
- `melodico_job_last_success_timestamp_seconds{kind}` reads the last saved
  success on startup, including partial scans, and refreshes after a successful
  save. Zero means no saved success. An unavailable startup history leaves the
  sample absent. Compare its age against the configured daily or weekly interval.
  `melodico_job_schedule_enabled{kind}` is 1 only for timed scan, backup and
  catalog schedules when enabled. Startup catch-up can run with timed jobs off.

## Archive availability and restore

The same one-minute sampler checks published files in the backup directory.
`melodico_backup_snapshots`, `melodico_backup_latest_timestamp_seconds` and
`melodico_backup_latest_bytes` show the count, UTC start time and size of the
newest readable snapshot (zero when none remain). The inventory checks names,
regular files, SQLite headers and declared lengths. It ignores partial files.
A directory read error retains the previous sample. Check age against the backup
schedule. These checks can miss internal corruption and cannot establish that
a restore will succeed.

`melodico_backup_verifications_total{result}` counts the existing validations
on creation and restore, including the safety backup. Results are `ok`, `missing`
(restore source), `corrupt` (format or integrity failure) and `error` (including
schema mismatch). `melodico_restore_applications_total{result}` counts `ok` or
`error` when startup attempts to replace the database. A successful restore job
only stages the file. `melodico_export_bytes{kind}` measures completed `backup`
and `export` files after rename when their size can be read. Interrupted output
and writes to the portable collection are excluded.

## Radio catalog publication

`melodico_radio_catalog_stations` reports the local count at startup and after
a successful table swap. Check the weekly schedule against the last successful
`radio_catalog` job. During refresh, counters include work on candidates even
if the old catalog remains published.

- `melodico_radio_catalog_pages_total{result}` counts each logical page as
  `ok`, `empty` (including a normal final page) or `error`.
- `melodico_radio_catalog_entries_total{result}` counts `accepted`, `duplicate`,
  `unsupported` (HLS) and `invalid` (failed check or missing identifier or URL).
- `melodico_radio_catalog_rejections_total{reason}` records `invalid` pages,
  `empty` candidates and excessive `shrink`. Job outcomes cover cancellation,
  network and storage errors.
- `melodico_radio_catalog_failovers_total{reason}` counts a switch to a further
  server after `timeout`, `network`, `invalid` (oversized reply) or `other`.
  An exhausted list has no further switch.

## Library scans

`melodico_library_scan_seconds{library,scope}` covers complete scan attempts for
`music` and `audiobook`, with `full` and `partial` scopes. Each started root
produces one `melodico_library_scan_runs_total{library,result}` outcome (`ok`,
`failed`, `cancelled` or `guard`). The historical music series still cover
successful jobs only. `melodico_scan_phase_seconds{library,phase}` samples
`walk`, `read`, `write` and `publish` individually. Music read and write samples
are per batch. Phases exclude some matching and preparation work.

`melodico_scan_files_total{library,result}` counts new reads, reused analyses,
updated files, newly missing files and failed file reads as `read`, `reused`,
`updated`, `missing` and `failed`. Music moves count as updates. An audiobook
cache miss on a known cached path counts as an update. File work can precede
a cancellation or refusal. Unreadable folders do not imply any file count.
`melodico_library_items{kind}` snapshots visible `track`, `album`, `artist`,
`audiobook` and `book_file` counts at startup and after successful publication.
Compare similar scan scopes and library sizes. Keep the first embedded-lyrics
index run separate from subsequent scans.

## Media access and watcher

`melodico_library_access{library,state}` is 1 for the latest observed state,
0 for the others. Configuration starts at `unconfigured` or `unknown`.
Scans report `unavailable`, `empty`, `too_many_missing`, `partial` (unreadable
paths) or `accessible`. Existing administrator checks can refresh the state,
including partial write failures. Readable, read-only media can be accessible.
No scrape probes a mount or tries a write.
`melodico_library_last_check_timestamp_seconds{library}` is zero until a check.
Review changes alongside `melodico_library_guard_stops_total{library,reason}`
to identify protection that blocked publication.

`melodico_watcher_batches_total{result}` counts dispatch attempts after debounce.
A batch may be `scheduled`, `merged` (retained for another attempt while a scan
runs), `ignored` (scan unavailable) or `error`. These counts measure attempts,
so retries may exceed distinct folder changes.

## Portable collection

With monitoring enabled, one read of the administrative save views runs at
startup and every five minutes. `melodico_collection_pending{library,kind}`
and `melodico_collection_conflicts{library,kind}` measure technical save slots
for `metadata`, `artwork` (cover or portrait), `lyrics` (music only) and `other`.
Dismissing a notice does not clear these values. An unsuccessful refresh keeps
the previous sample. Short-lived changes may fall between samples.

`melodico_collection_oldest_pending_timestamp_seconds{library}` is absent with
no pending saves. It uses the earliest observed time among pending slots,
including matching unresolved notifications when available. Without a persisted
observation, the estimate starts again after restart. A repair and recurrence
between samples can look like one long wait.

`melodico_collection_writes_total{library,result}` covers individual file
publication attempts reaching the atomic writer. Results are `ok`, `conflict`
(existing target or concurrent edit), `read_only` (permission or mount) and
`error`. It excludes skips, preflight failures and cover removal. Retries count
again. Compare counter increases with pending and conflict gauges over at
least two refresh intervals.

## External services

Compare `sum by (service, result) (increase(melodico_provider_attempts_total[1h]))`
with `sum by (service, operation, result) (increase(melodico_provider_operations_total[1h]))`.
One logical request can require multiple attempts. A radio catalog page fetched
on the second host contributes two attempts, one retry and one final result.
`melodico_provider_retries_total` records the cause only when another attempt
starts. A radio click with a negative acknowledgement counts as `other`, and
a missing or unreadable acknowledgement counts as `invalid`. Neither triggers
a retry. A drop in flight records cancellation. A drop in backoff cancels the
operation without adding an attempt.

`melodico_provider_request_seconds` measures each dispatch through the response
body and its immediate validation, excluding backoff. Each catalog page,
OIDC document, model list page, generation and metadata or image fetch is a
separate operation. OIDC discovery and model listing use `check`, OIDC sign-in
uses `other`. An Ollama fallback belongs to the original model list request.
The result describes the provider exchange. Later processing, local writes
and sign-in decisions are separate. A second generation after invalid text
counts as a retry of the same structured output request.
Deezer quota errors under HTTP 200 count as `rate_limit`. Expected misses,
including an absent recording, count as `empty`. Hosts, request data, user
identifiers, response text and model names never form labels. Missing series
may mean no dispatch or no scrape in the selected window. Check sample counts
before interpreting percentiles for infrequently used services.

### AI usage

`melodico_ai_rejections_total` counts local configuration or cost-consent
failures, quota refusals and other permission denials at the AI function
boundary. Provider responses such as HTTP 429 belong to the external request
metrics. `melodico_ai_images_total` counts dispatched image generations, with
generation failures and cancellations under `error`.

Use `sum by (provider, direction) (increase(melodico_ai_tokens_total[1h]))`
alongside `increase(melodico_ai_usage_reports_total[1h])`. Each generation
reply, including repeated calls or errors, contributes one report. Both token
fields present means `present`, one means `partial`, neither means `missing`.
Only declared nonnegative integer counts contribute. Zero is a reported value.
Model listing, connection errors and cancellations without a full reply provide
no usage report. These counts do not estimate prices or fill in missing tokens.

### Local waits and enrichment

`melodico_provider_inflight` counts outbound attempts until the response or
cancellation. `melodico_provider_throttle_seconds` measures each local limiter
acquisition and backoff separately, including immediate permits and waits
interrupted by cancellation. One request may encounter several waits.

`melodico_enrichment_items_total` counts interactive album and audiobook
metadata imports once each. Successful imports also record the cover choice,
including skipped or unavailable artwork. For batch lyrics, previews contribute
nothing. Each durable checkpoint counts once, even if publishing a sidecar
requires a later retry. Instrumental tracks count as successful, unusable
or missing lyrics as empty and kept or superseded recordings as skipped.
A provider failure or cancellation leaving an item resumable records no
terminal item. Compare job outcomes, attempts and final item counts over
the same window. Automatic retries belong to the same lookup within a run.
An explicit resume can start a new lookup for unfinished work.

## Cache reuse

`melodico_cache_lookups_total` records one decision per lookup, including
the final check after waiting for a shared variant. An HTTP 304 can bypass
the disk lookup entirely. For resized images the category follows the use
of the image, including `cover` for album and playlist covers, `book_cover`
for audiobook covers and `portrait` for artists and authors. `collage`
describes reuse of a playlist composition by its background worker.
`station_logo` distinguishes cached PNGs and recent failure markers
(`negative`). An expired marker or stale composition is `invalid`.
The same label covers a bad WebP, JPEG or PNG envelope. This constant-time
framing check neither decodes pixels nor changes what the cache serves.

`melodico_cache_evictions_total` counts actual removals for the image size
limit (`images`, shared across callers by content hash), and discarded or
replaced collage mappings. Expiry alone removes no logo file.
`melodico_cache_bytes{cache="images"}` retains its existing scope, excluding
station logos. Scraping makes no directory scans.

### Shared computations

`melodico_cache_builds_active` follows the actual worker. A request going
away leaves a detached computation active until it exits. Compare
`increase(melodico_cache_builds_total[1h])` and
`increase(melodico_cache_build_seconds_sum[1h])` with misses over the same
window. Image resizing, station logo fetching, collage rendering and waveform
calculation are measured independently of later use. A failed calculation
does not imply a failed audio stream. Waveform timing covers computation
through decoder exit, before storing the bars.

`melodico_cache_waiting` counts callers actually blocked on a variant, a
station logo or the global waveform lock. `melodico_cache_wait_seconds`
also includes waits interrupted by cancellation. A waveform wait may be
behind a different track. The second cache check can still find a hit.

### Lyrics and metadata

Each local check that reaches the saved lyrics contributes one `lyrics`
lookup, including reads, batch previews and revalidation after a provider
request. Embedded lyrics and preferred local sidecars bypass this count.
Saved text and instrumental results count as hits. A saved absence within
its retry period is `negative`. A miss can occur with network lookup disabled.

Two concurrent POSTs for the same track acquire the lookup lock before
reading. With no local result and a successful fetch into the database,
the first POST records two misses, one on entry and one when revalidating
before saving. The second POST records one hit. This gives three cache
checks and one provider request, with a positive hit ratio of one third.

`metadata` covers archived Deezer and Open Library JSON records and the
short-lived Open Library search queue. A reused empty search, an archived
rating with no votes or a saved page with no usable entries is `negative`.
Only actual removals from the queue count as size or expiry evictions.
Forced refreshes bypass reuse. Shared image files and original music files
are outside this category. For positive reuse, divide hits by hits plus
misses only when the denominator is positive and the inputs were observed.
Inspect negative results and errors separately. Compare against
`melodico_provider_attempts_total` for actual outbound requests.

## Radio relay

`melodico_radio_slots_max` shows the configured capacity at startup with
metrics enabled, refreshed on each admission. `melodico_radio_slots_in_use`
counts every held permit, including connection attempts and brief station
probes. Lowering the limit does not terminate existing connections.

`melodico_radio_opens_total` counts playback GET requests reaching the REST
or signed Subsonic handler. `melodico_radio_open_seconds` measures time through
the decision, including signature verification where applicable, redirects
and playlist resolution. Unsupported formats include HLS and non-audio
responses. Immediate policy refusals are denied. Connection timeouts count
as `timeout`, including on the second connection to a Shoutcast station.
Other DNS or upstream HTTP failures count as network errors. Missing stations
and invalid playlists are invalid sources.
Requests rejected before handler entry, HEAD and station probes are outside
these opening counts. A successful opening precedes the first audio chunk.

`melodico_radio_upstream_bytes_total` counts bytes read from the live response
before ICY filtering. Headers and playlist documents are outside this count.
The read histogram `melodico_radio_upstream_read_seconds` covers each requested
read to data, EOF or failure. There is no polling ahead while a client is
paused. Downstream `melodico_audio_bytes_total{medium="radio",mode="live"}`
counts only delivered audio. Metadata, buffering and different flush times
can account for differences. Neither metric confirms audible playback.

`melodico_radio_disconnects_total` records the first terminal cause once.
`eof` indicates a station ending its response, `idle` an upstream read timeout
and `error` another read failure. A dropped response is `shutdown` when the
server is stopping or `client_left` otherwise. A live station has no expected
last byte, so EOF cannot measure completion.

`melodico_radio_icy_blocks_total` counts zero-length and title-free blocks
as valid. A declared payload cut short upstream or a broken title field
counts as malformed without changing audio delivery. A client disconnect
in the middle of a block provides no such evidence. UTF-8 and Latin-1
remain supported. `melodico_radio_shoutcast_fallbacks_total` measures
whether the second, checked connection accepted Shoutcast headers,
before validating the audio type. Neither metric carries station details.
