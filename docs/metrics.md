# Metrics

melodico can serve metrics for Prometheus. They are off by default. The code is in
`crates/melodico-core/src/metrics.rs` and `crates/melodico-server/src/metrics.rs`.

## Serving

- With `metrics.enabled = true` (see [configuration.md](configuration.md#metrics)), `GET /metrics` answers
  on `metrics.listen` (default `127.0.0.1:9747`). That address serves nothing else, and the main port
  never serves `/metrics`.
- The metrics need no sign-in. Keep `metrics.listen` on loopback or on a network only Prometheus reaches.
- The format is the OpenMetrics text format (`application/openmetrics-text; version=1.0.0`), which
  Prometheus reads.
- Prometheus pulls the metrics. melodico never pushes them to a monitoring service. A test checks that the default setup opens no connection
  to the outside at start. Configured services such as OIDC can connect at startup.

## Metrics

| Metric | Type | Labels | What |
| --- | --- | --- | --- |
| `melodico_http_requests_total` | counter | `method`, `route`, `status` | HTTP requests |
| `melodico_http_request_duration_seconds` | histogram | `method`, `route` | Time until the response starts, from 1 ms to 16 s |
| `melodico_jobs_failed_total` | counter | `kind` | Jobs that ended failed since the start |
| `melodico_db_connections` | gauge | `pool` (`read`, `write`), `state` (`busy`, `idle`) | Open database connections |
| `melodico_db_connections_max` | gauge | `pool` | The most connections of the pool |
| `melodico_scan_duration_seconds` | histogram | `scope` (`full`, `partial`) | Successful music scans, from 0.1 s to about 27 minutes |
| `melodico_scan_tracks_total` | counter | `change` (`added`, `changed`, `moved`, `missing`, `removed`, `failed`) | Changes and read failures in successful music scans ([scan.md](scan.md)) |
| `melodico_streams_active` | gauge | | Active music and audiobook streams, original or transcoded, including track and album downloads ([streaming.md](streaming.md)) |
| `melodico_transcodes_active` | gauge | | ffmpeg transcodes running now ([streaming.md](streaming.md#transcoding)) |
| `melodico_cache_bytes` | gauge | `cache` (`images`) | Bytes the cache takes on disk ([images.md](images.md)) |

- `route` is the route template, such as `/api/admin/export`, or `unmatched` for a path no route
  matches. It is never the path, so names and ids from users stay out and the series stay few.
- `method` is `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE`, `OPTIONS`, or `other` for any other
  method a client sends.
- For a stream (events, a download) the duration ends when the response starts, not when the stream
  ends.
- The database driver measures no waits. When `busy` reaches `melodico_db_connections_max`, queries wait
  for a connection: the write pool has one, so a long write makes the others wait.

## Adding a metric

Add it to `Metrics` in `crates/melodico-core/src/metrics.rs` with a method that records it, and document
it here. Label values come from a short fixed set: never a path, a name or an id.
