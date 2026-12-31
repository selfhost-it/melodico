# Streaming

How the tracks of the music library reach the player, and how users download them. This page covers
the original files, transcoding with ffmpeg, the quality policy, downloads
and the audio engine of the web player.

## Original files

`GET /api/tracks/{id}/stream` can send the file of the track as it is on disk. The route is declared in
`crates/melodico-server/src/routes/library.rs`, the handler is
`crates/melodico-server/src/library/stream.rs`, and the ranges, validators and media types are in
`melodico_media::original`.

Who may listen:

- a signed-in user (401 `unauthorized` without one) with the music library (403
  `forbidden_library` without it), as for the rest of the [library API](library-api.md);
- a track that is unknown, missing for the scan, or whose file went before the scan saw it is
  404 `not_found`;
- a track the user disabled ("Disattiva") still plays when asked for: disabling acts on the queues.

The [quality policy](#quality-policy) decides whether the track plays as this file or as a
transcode ([Transcoding](#transcoding)). Every answer tells which in `X-Melodico-Stream`: `original`,
`mp3_320`, `mp3_128` or `opus_128`; `X-Melodico-Duration` gives the duration of the whole track in
seconds, as the scan read it (`540.000`).

### Ranges

The original file carries `Accept-Ranges: bytes`, so the browser can seek.

| Request | Answer |
| --- | --- |
| No `Range` | 200 with the whole file |
| `Range: bytes=500-999`, `bytes=500-` or `bytes=-500` (the last 500 bytes) | 206 with `Content-Range: bytes <first>-<last>/<size>`; an end past the file stops at its last byte |
| A range that starts past the file, or that is not a range (`bytes=9-3`, `bytes=abc`) | 416 `range_not_satisfiable` with `Content-Range: bytes */<size>` |
| Several ranges, or a unit other than `bytes` | 200 with the whole file |
| `If-Range` that is not the current `ETag` or `Last-Modified` | 200 with the whole file |
| `If-None-Match` with the current `ETag` (or `*`) | 304 |

`ETag` comes from the size and the time of the last change of the file, `Last-Modified` from that
time; a file that changes on disk gets a new `ETag`. `Cache-Control: private, no-cache` keeps shared
caches from storing it and makes the browser ask again each time (a 304 while the file is the same):
the same URL can play as a transcode once the user's maximum quality changes.

The file is read in chunks of 64 KiB as the client takes them: it never sits whole in memory. The
stream has no API timeout; it ends when the client leaves or the server shuts down.

### Media types

The type comes from the container the scan found, not from the name of the file:

| Container | `Content-Type` |
| --- | --- |
| FLAC | `audio/flac` |
| MP3 | `audio/mpeg` |
| MP4 (AAC, ALAC) | `audio/mp4` |
| AAC (ADTS) | `audio/aac` |
| Ogg (Vorbis, Opus) | `audio/ogg` |
| WAV | `audio/wav` |
| AIFF | `audio/aiff` |
| WavPack | `audio/x-wavpack` |
| Monkey's Audio | `audio/x-ape` |
| Another | `application/octet-stream` |

The metric `melodico_streams_active` counts the streams being sent, downloads included
([metrics.md](metrics.md)).

## Track waveforms

Opening the music panel requests the current track's waveform. Each of the 56 bars covers
one equal part of the track duration in the library. While the request is pending, the bars
stay uniformly low. They grow to the measured levels when the response arrives, instantly
with reduced motion. If the waveform is unavailable they stay low. Dragging the slider
updates the accent and elapsed time as the pointer moves. Releasing it seeks to that time.
The 56 bars fit even at a viewport width of 320 px. Radio and audiobooks have their own
progress indicators. After a scan, the panel cancels any pending waveform read and hides
the previous levels until the new response arrives.

The server checks the cache against the track fingerprint. On a miss it waits for the
single waveform worker, then checks again in case another listener has requested the same
track. A calculation already running can finish after the panel closes. It has a five-minute
timeout, outside the API's 30-second limit and independent of the transcode slots.

The external ffmpeg process uses one decoder thread and one filter thread. It resamples
the first audio stream to 48 kHz and measures RMS levels with `astats`. Each frame covers at
most one second to bound memory use even for long tracks. The server sums the powers of
the frames in each bar, takes the square root, and scales the loudest bar to 100. Silence
gives zero throughout. Only successful results enter the cache.

## Transcoding

melodico transcodes with the external `ffmpeg` program; the code
is in `melodico_media::transcode`.

### ffmpeg

At start melodico runs `ffmpeg -version` and `ffprobe -version` (the programs of `ffmpeg_path` and
`ffprobe_path`, [configuration.md](configuration.md#ffmpeg_path)) and checks that `ffmpeg -encoders` lists
`libmp3lame` and `libopus`. If a program is missing, fails, takes over 10 seconds or lacks an encoder,
transcoding is off until the next start:

- tracks within the user’s maximum quality play as originals. Others return 503 `transcode_unavailable`.
- the log has a warning with the reason;
- `GET /api/server/info` gives `transcoding: false`, so the UI can tell the admin.

### Profiles

An example request is `GET /api/tracks/{id}/stream?quality=128&opus=ogg&offset=60`.
`quality` sets the highest quality requested (`auto`, `original`, `320` or `128`). The default, `auto`,
keeps the user’s maximum. The player uses `canPlayType` to choose an Opus container
(`opus=ogg` or `opus=webm`, default `none`). The server decides the profile with the [quality policy](#quality-policy):
the query can only lower the user's maximum quality.

| Profile | ffmpeg encoder and container | `Content-Type` |
| --- | --- | --- |
| `mp3_320` | `-c:a libmp3lame -b:a 320k -f mp3` | `audio/mpeg` |
| `mp3_128` | `-c:a libmp3lame -b:a 128k -f mp3` | `audio/mpeg` |
| `opus_128` with `opus=ogg` | `-c:a libopus -b:a 128k -f ogg` | `audio/ogg` |
| `opus_128` with `opus=webm` (Safari) | `-c:a libopus -b:a 128k -f webm` | `audio/webm` |

Another value of `quality` or `opus` is 400 `bad_request`. Without ffmpeg the original file plays
if the user's maximum quality allows it, whatever the query asks; else the track is 503
`transcode_unavailable`.

Every transcode runs `ffmpeg -nostdin -hide_banner -loglevel error -i <file> -map 0:a:0 -vn
-map_metadata -1 -fflags +bitexact` with the arguments of its profile, and writes to stdout: only the
first audio stream, without tags, covers or video, and with the same bytes at each run ([The end of a
transcode](#the-end-of-a-transcode)).

MP3 also takes `-af aformat=sample_rates=44100|48000|32000`: a source below 32 kHz, as many
audiobooks are, plays at 32 kHz. Below it the encoder has at most 160 kbit/s, and 64 below 16 kHz.

A transcoded answer is 200 with `Accept-Ranges: none` and `Cache-Control: no-store`, without
`Content-Length`: its size is known only at the end. `X-Melodico-Duration` gives the duration of the
whole track, which the length of a transcode does not tell.

### Seeking

A transcode has no ranges: to seek, the player opens the stream again with `offset`, in seconds from
the start of the track (`?quality=320&offset=61.5`). ffmpeg gets it as `-ss <offset>` before `-i`, so
it seeks in the input and the audio starts there, within half a second. For a transcode an offset that is
negative, infinite or `NaN` is 422 `invalid_request`. One past the end gives an empty stream. An offset that
is not a number at all (`offset=abc`) is 400 `bad_request`, like another value of `quality`, the
original file included. The original file ignores a parsed `offset`: there the player seeks with
`Range`.

The web player and the `timeOffset` of Subsonic (extension `transcodeOffset`) use
this offset.

### Processes

- ffmpeg runs with `tokio::process`; its output goes to the client in chunks of up to 64 KiB, as the
  client takes them, so a paused player holds ffmpeg back.
- If the client takes nothing for 5 minutes, as a paused player or a stalled connection, ffmpeg is
  killed, its slot freed and the stream ends with an error: a client cannot keep a slot without
  reading. On resume the player opens the stream again with `offset`. The limit is long because a
  client that plays takes the audio in steps: the socket accepts more only once a third of its buffer is
  free, up to 1.4 MB, and a browser reads about 1 MB at a time. Chromium and Firefox, on the machine of
  the server, played at 128 kbit/s and took nothing for up to 206 seconds.
- When the client leaves, the server drops the stream and ffmpeg is killed (`kill_on_drop`): no
  process outlives its client by more than a second.
- At most `transcode.max_concurrent` transcodes run at once (default: the number of cores). A request
  beyond it waits up to 2 seconds for a slot, then gets 503 `transcode_busy` with `Retry-After: 5`.
  The per-user limit is half the configured slots rounded down, with a minimum of two for a
  track and the next preload. The global limit still applies, even when set to one.
  A `HEAD` request, of the web player or of an app, gets the headers of the transcode without
  ffmpeg and without a slot.
- If ffmpeg sends nothing for 30 seconds, it is killed and the stream ends with an error.
- If ffmpeg fails, the stream ends with an error. The log keeps up to 4 KiB from the start of
  stderr, giving priority to a line that reports a read failure even if it comes later.
- When a read of the file fails halfway, as on a network disk that drops, ffmpeg stops as at the end of the
  file and exits well. The stream ends with an error all the same, and the log has a warning with the
  cause, such as `Input/output error`. The server finds it in the stderr of ffmpeg. When that says
  something that can also be of a damaged file, the server reads the file again: a read that fails is the
  cause, and a file that is only damaged or cut short plays to its end. If the client disconnects
  during this check, the server releases the slot and requests no further reads.
- When the server shuts down, ffmpeg is killed and the stream ends with an error. A client that reads
  nothing cannot see it: its ffmpeg ends with the server, which waits up to 8 seconds for the requests
  in flight.

The metric `melodico_transcodes_active` counts the transcodes running; they also count in
`melodico_streams_active` ([metrics.md](metrics.md)).

### The end of a transcode

Without a `Content-Length`, the client knows that it has the whole track only from how the answer ends.
It ends well when ffmpeg exits well and could read the whole file, and in no other case: a stream that
ends with an error closes the connection before the end of the answer. Over HTTP/1.1 that is a network
error for the client. Over HTTP/1.0 every answer without a length ends when the connection closes, so a
cut stream looks whole: a reverse proxy must speak HTTP/1.1 to melodico
([deployment/reverse-proxy.md](deployment/reverse-proxy.md#another-proxy)).

After a network error the web player waits for the network and reopens the track or audiobook
where it was ([Web player](#web-player)).

Chromium first asks for the rest, for about 30 seconds. A transcode has no ranges, so the answer is the
whole stream again: Chromium skips the bytes it already has, joins the others to them and plays on.
`-fflags +bitexact` gives both answers the same bytes. Without it each Ogg stream has a random serial
number, and at the join Chromium fired `ended`.

## Quality policy

One function, `melodico_media::policy::decide`, decides what a track plays as: its original
file or a transcode profile ([Profiles](#profiles)). It combines the maximum quality of the user
([permissions.md](permissions.md)) with what the client asks for and supports. The client can only
lower the quality, never raise it above the user's maximum or above a lossy file.

What the client sends:

- the web player: `quality` (`auto`, `original`, `320` or `128`), whether it plays Opus
  (`opus`), and the formats of the scan its browser cannot decode (`unplayable`, from
  `canPlayType`: for example `alac,aiff,wavpack,ape` in Chrome and Firefox);
- a Subsonic app (`/rest/stream`, [subsonic.md](subsonic.md#streams-and-downloads)): `maxBitRate` in
  kbit/s (0: no limit) and `format` (`mp3`, `opus` or `raw`); an app plays Opus only when it asks
  for `format=opus`, in Ogg.

The rules, in order:

1. `format=raw` sends the original file, and needs the maximum quality `original`; any other is
   refused (`RawNeedsOriginal`).
2. The limit is the lowest of the user's maximum (`320` or `128`; `original` has none), the
   `quality` of the web player and `maxBitRate`.
3. The original file plays when it fits the limit, is in the format asked for (`mp3` or
   `opus`, if any) and the client can decode its format (not in `unplayable`). It fits when there is no limit, or when it is lossy with a known bit rate not
   above the limit. A lossless file, or a lossy one of unknown bit rate, fits no limit.
4. Else a transcode: `opus_128` when the client asks for `format=opus`; `mp3_320` when neither
   the limit nor a lossy file is below 320; else `mp3_128` when the client asks for `format=mp3`
   or does not play Opus, `opus_128` when it does.
5. Without ffmpeg a transcode is impossible: the original file plays if it fits the user's maximum
   alone, whatever the client asks for (limit or format); else the track is refused
   (`NoTranscoding`).

`GET /api/tracks/{id}/stream` answers `NoTranscoding` with 503 `transcode_unavailable`;
`RawNeedsOriginal` comes only from Subsonic, as error 50.

Every case, as `crates/melodico-media/src/policy/tests.rs` tests it, in the same order. FLAC and ALAC are
lossless; the other files are lossy, with their bit rate in kbit/s; "Vorbis ?" has an unknown bit
rate. "Web" is the web player, with `quality` and its Opus container; "App" is a Subsonic app.

| # | File | User's maximum | Client asks | ffmpeg | Plays |
| --- | --- | --- | --- | --- | --- |
| 1 | FLAC | original | nothing, no Opus | yes | original |
| 2 | FLAC | original | web `original`, Ogg | yes | original |
| 3 | FLAC | original | web `320`, Ogg | yes | `mp3_320` |
| 4 | FLAC | original | web `128`, Ogg | yes | `opus_128` (Ogg) |
| 5 | FLAC | original | web `128`, no Opus | yes | `mp3_128` |
| 6 | MP3 256 | original | web `320`, no Opus | yes | original |
| 7 | FLAC | original | app `format=mp3` | yes | `mp3_320` |
| 8 | MP3 320 | original | app `format=mp3` | yes | original |
| 9 | AAC 256 | original | app `format=mp3` | yes | `mp3_128` |
| 10 | FLAC | original | app `format=opus` | yes | `opus_128` (Ogg) |
| 11 | Opus 96 | original | app `format=opus` | yes | original |
| 12 | FLAC | original | app `maxBitRate=320` | yes | `mp3_320` |
| 13 | MP3 256 | original | app `maxBitRate=192` | yes | `mp3_128` |
| 14 | AAC 256 | original | app `maxBitRate=256` | yes | original |
| 15 | FLAC | original | app `maxBitRate=0` | yes | original |
| 16 | FLAC | original | app `maxBitRate=128&format=raw` | yes | original |
| 17 | FLAC | original | web `128`, Ogg | no | original |
| 18 | FLAC | 320 | nothing, no Opus | yes | `mp3_320` |
| 19 | Vorbis ? | 320 | nothing, no Opus | yes | `mp3_320` |
| 20 | MP3 320 | 320 | nothing, no Opus | yes | original |
| 21 | AAC 256 | 320 | web `auto`, Ogg | yes | original |
| 22 | FLAC | 320 | web `original`, Ogg | yes | `mp3_320` |
| 23 | FLAC | 320 | web `128`, WebM | yes | `opus_128` (WebM) |
| 24 | FLAC | 320 | app `maxBitRate=1000` | yes | `mp3_320` |
| 25 | FLAC | 320 | app `format=opus` | yes | `opus_128` (Ogg) |
| 26 | FLAC | 320 | app `format=raw` | yes | refused: `RawNeedsOriginal` |
| 27 | MP3 256 | 320 | nothing, no Opus | no | original |
| 28 | FLAC | 320 | nothing, no Opus | no | refused: `NoTranscoding` |
| 29 | MP3 256 | 320 | web `128`, Ogg | no | original |
| 30 | AAC 256 | 320 | app `maxBitRate=128&format=mp3` | no | original |
| 31 | FLAC | 128 | web `auto`, WebM | yes | `opus_128` (WebM) |
| 32 | FLAC | 128 | web `auto`, Ogg | yes | `opus_128` (Ogg) |
| 33 | FLAC | 128 | web `auto`, no Opus | yes | `mp3_128` |
| 34 | MP3 320 | 128 | web `auto`, Ogg | yes | `opus_128` (Ogg) |
| 35 | MP3 128 | 128 | web `auto`, Ogg | yes | original |
| 36 | AAC 96 | 128 | nothing, no Opus | yes | original |
| 37 | FLAC | 128 | web `320`, no Opus | yes | `mp3_128` |
| 38 | FLAC | 128 | app `maxBitRate=320` | yes | `mp3_128` |
| 39 | FLAC | 128 | app `format=mp3` | yes | `mp3_128` |
| 40 | MP3 128 | 128 | app `format=opus` | yes | `opus_128` (Ogg) |
| 41 | AAC 96 | 128 | nothing, no Opus | no | original |
| 42 | FLAC | 128 | nothing, no Opus | no | refused: `NoTranscoding` |
| 43 | MP3 320 | 128 | app `maxBitRate=64` | no | refused: `NoTranscoding` |
| 44 | FLAC | 128 | app `format=raw` | yes | refused: `RawNeedsOriginal` |
| 45 | ALAC | original | web `auto`, Ogg, cannot decode ALAC | yes | `mp3_320` |
| 46 | MP3 256 | original | web `auto`, no Opus, cannot decode MP3 | yes | `mp3_128` |
| 47 | ALAC | 128 | web `auto`, Ogg, cannot decode ALAC | yes | `opus_128` (Ogg) |
| 48 | ALAC | original | web `auto`, Ogg, cannot decode ALAC | no | original |

A further test checks, for every file and maximum, that no `quality` of the web player gives more
than asking for nothing.

## Web player

The web player coordinates transitions in `AudioEngine` (`web/src/lib/player/engine.svelte.ts`).
Its `Transport` base (`transport.svelte.ts`) manages playback state and controls, and `Recovery`
(`recovery.ts`) waits for the server when a stream breaks.
`Elements` (`elements.ts`) manages two reusable `HTMLAudioElement`s. Each slot
(`slot.ts`) pairs a streaming element or decoded voice with its track and stream details.

- The music player reads playback preferences from the settings cache. When any of volume
  normalization, gapless playback or crossfade is enabled, the next play or resume gesture
  opens a Web Audio context. Once running it routes each element through a separate gain
  node to a common volume and mute control. Until then the elements play directly.
  The context closes on sign-out. The player requests the playback audio session where
  available. For decoded music an unmuted element loops locally generated silence to
  retain audio focus and lock-screen controls. The real playback position and metadata
  drive the Media Session. Pausing also pauses the loop. If the loop cannot start, the
  player uses the streaming elements.
- Volume normalization applies ReplayGain in album or track mode, falling back to the other
  if the selected gain is missing. The multiplier is `10^(dB/20)`, capped at the reciprocal of the matching peak (1 if missing). Without gain tags, or
  with normalization off, it is 1. Mode changes take effect smoothly on the next position update.
- The streaming quality in Settings › Preferences applies from the next music track. The player
  requests `quality=auto` for Original, or `quality=320` or `quality=128` for a lower rate.
  The server applies the account limit. Seeks and retries keep the current track's quality.
  The player also sends the container of Opus the browser plays, which `canPlayType` finds (`ogg`, else `webm`, else `none`),
  and `unplayable`: the formats of the scan (`flac`, `alac`, `aac`, `mp3`, `opus`, `vorbis`, `wav`,
  `aiff`, `wavpack`, `ape`; PCM is named by its container) for which `canPlayType` answers
  nothing, so the server transcodes them. Chrome and Firefox play neither ALAC, AIFF,
  WavPack nor APE.
- For gapless playback the first track starts streaming immediately. If the next track
  exceeds ten minutes, the player uses the media elements and skips both
  decoder downloads for that transition. Editing the queue can cancel a pending download
  or make the pair eligible again. A short track after a long one can still use its
  decoded audio for the following transition. For eligible pairs the player also
  fetches the current URL for decoding. With more than three seconds left, it aligns the
  decoded audio with the stream and switches at a quiet point in the next five seconds.
  A linear 30 ms overlap keeps the two gains at a constant sum for the same recording.
  Playback controls work on either source. Seeking in a buffer needs no network request.
  The player skips decoding above ten minutes or 256 MiB of download and keeps streaming
  on network or decode failure. Decoded PCM requires about 20 MiB per minute at 44.1 kHz
  in stereo. The cache holds the current and next tracks. A fading voice keeps its own
  buffer until the overlap ends. A shared stream URL (including its quality) uses
  one buffer even when repeated. Two distinct ten-minute stereo tracks require
  about 439 MiB at 48 kHz, before compressed input and browser copies.
  At the end of the queue the player immediately releases the decoded voice
  and clears the decoder cache. The selection, metadata and final position
  remain available for the queue save. Replaying a finished decoded track
  opens a fresh stream from the start or from a position chosen after the
  track ended. If the quality changed or the stream type is unknown,
  replay at a nonzero position obtains the new type with HEAD before
  opening the stream. The Play gesture activates audio focus while the
  request is pending. A released element has no duration to fall back on.
  A HEAD without a stream type is a stream that breaks (see below). After
  a playback error at queue end, the chosen position remains available
  for a new Play attempt.
  A pause keeps the buffer for resume. Repeat transitions continue to use
  the scheduled source.
- Crossfade overlaps tracks from different known albums at a natural boundary. Equal-power
  curves scale each track’s gain for the selected time, capped at half of each track.
  Repeat-one and tracks on the same album play without overlap. Playback commands end an
  overlap immediately. When the current track plays from a buffer, the player decodes the
  next one in advance and schedules both ramps on the audio clock. The queue moves at the
  start of the overlap. If the next track needs an element, a timer starts it and the
  outgoing buffer fades on the audio clock. With two elements, the ramps start when the
  new element plays. The player adds the fade duration to the preload time.
- States: `idle`, `loading`, `playing`, `paused`, `buffering` (the element waits for data) and
  `error`. The position moves in steps of a quarter second, at each `timeupdate`; the duration comes
  from the metadata of the track (`duration_ms`). `Player.playing` uses `isPlaybackActive`
  in `playback.ts`. During `loading`, `buffering` and `playing`, the controls offer Pause and
  the player saves the position on page hide and sign-out. Only the first two states show
  a loading indicator. The engine schedules audio transitions while `playing` and counts
  listening time from changes in the track position.
- For a gapless transition the player queues a download of the next track with 60 seconds
  left. Only one decoder download runs at once. Once both buffers are ready the player
  schedules the next source at the exact end of the current one on the audio clock.
  The queue advances on `ended` without restarting the source. Repeat-one uses the same buffer.
  A queue change, pause or seek cancels a scheduled start. A manual selection can play a
  cached track immediately. A queue edit discards obsolete downloads and preloaded
  elements. The player rechecks the preferred quality on playback updates and
  before promotion. It keeps the current stream at its original selection.
  If a quality change invalidates the incoming source at crossfade start,
  the outgoing track keeps playing. A replacement that becomes ready
  during the overlap fades in over the remaining time. Otherwise the player
  waits for the outgoing track to end. The timer checks for future data
  before starting a fade to an element. If playback then stalls through
  the end of the outgoing buffer, the incoming element regains its normal level.
  An ongoing native decode cannot be interrupted. The player discards its result
  if no longer needed and waits for it to finish before the next download.
- When Web Audio is unavailable, gapless is off or decoding fails, the usual element
  transition can leave a short gap. The second element normally preloads about 15 seconds
  before the end. If still streaming at that deadline, the player gives the spare element
  the decoder's server slot. For tracks of 15 seconds or less, the spare element preloads
  the next track from the first playback update.
  For these tracks, the decoder starts at the first idle interval in the playing
  element's download if more than three seconds remain.
  If that element resumes downloading, the decoder keeps running. The playing element,
  the spare and the decoder can then download at the same time. Before starting
  a new decode of the next track, the player checks both elements again.
  If both are loading or the spare needs to reload while the first element
  downloads, decoding waits for an idle interval or the switch to PCM.
  When a queue edit or quality change needs a fresh spare during an active
  stream download, the player cancels a pending decode before starting
  that spare. After a seek back outside the preload window, the player
  releases an active spare download before restarting the decoder.
  With the current track already decoded, the spare preloads alongside a pending
  download and is released if scheduling succeeds.
  A streaming track uses the next element even if the decoder has cached that track. A late buffer
  can also start on `ended` if the current track already plays from a buffer.
  `onadvance` tells the queue to select the following track.
- When decoding an original MP3, the player reads the frame count and LAME delay and
  padding from Xing or Info with a LAME, Lavf or Lavc encoder ID. It trims only if the
  decoded duration still includes the full frames. For MP3 transcoded through a pipe,
  it skips 1,105 samples at the encoded rate
  and plays the duration in `X-Melodico-Duration`. The streaming element also plays that
  delay, so the two clocks align before trimming. MP3 without gapless metadata and some
  AAC files can retain a short pause. Decoder delay can vary slightly across browsers.
- For a seek on an element the engine asks once per track what the stream is, with `HEAD` on the same URL and
  its `X-Melodico-Stream`; the server answers a `HEAD` of a transcode without starting ffmpeg, so it
  needs no slot. The original file seeks in the element, with `Range` requests, once the element has
  the metadata (before them WebKit drops the move and starts at 0); opened again at a position (a
  restored queue, a stream that broke), it starts there with a media fragment (`#t=30.000`). A
  transcode has no ranges, so the element opens the stream again with `offset` (seconds, three
  decimals), playing or paused as it is when the answer comes; the position is then `offset` plus the time of the element.
  Without an answer to `HEAD`, a stream of unknown length (`duration` Infinity) counts as a
  transcode. Until the answer comes, `timeupdate` leaves the position where the seek put it: the
  element still has its old time, and Chromium can fire the `timeupdate` of a pause that late, so
  the next arrow key would seek from the old time. Only the last seek counts, and a new
  track drops it, so a slow `HEAD` holds back no other track.
- A stream that breaks changes neither the track nor the position. It broke when the audio element fires
  `error`, or when neither its data nor its position move for 10 seconds: WebKit does not tell that a
  connection has ended. Before the metadata the limit is 30 seconds, as for the first data of ffmpeg, unless
  the browser is offline: Safari does not tell of data that come before them. After each silent stream in a
  row the limit of the next one doubles, so a slow start is not cut for ever.
  The element does not say why the stream broke, so the player asks the server with a `GET` that ends at the
  headers: the `HEAD` of a transcode answers well even with every slot taken.
  - No answer within 10 seconds, one above 500 that is not `transcode_unavailable`, or an error without the
    `code` that every error of melodico has, such as the 502 or the plain-text 404 of a proxy while the
    server starts again: it waits `loading` and asks again after 1, 2, 4, 8 and 16 seconds, then every 30,
    and at once when the browser says that the network is back (`online`). There is no last attempt.
  - 503 `transcode_busy` makes the player wait the seconds of `Retry-After`, even if the browser
    comes back online sooner.
  - A stream: it opens where the music was (a transcode with `offset`).
  - On any other answer, the player shows "Brano non riproducibile" and advances to the next
    track (`onfailed` lets the queue choose it). The same happens on a second break before
    playback or a decoding error if the server responds immediately with a stream. After an
    error of decoding (`MEDIA_ERR_DECODE`) the player asks the server first, as after the others: once it has
    the metadata, Safari gives that error for a lost network too.

  Pause, Next and any other track end the wait; a seek moves the position in it. While paused an error
  changes nothing: Play opens the stream again. `web/tests/player-network.spec.ts` cuts the network in
  the three browsers.
- The volume, from 0 to 1, stays in the browser (`localStorage`, key `melodico.volume`).
- The player of the signed-in app (`appPlayer` in `web/src/lib/player/app.ts`) has both of the next
  two.
- Plays: `PlayCounter` (`web/src/lib/player/plays.ts`), given to the engine as `plays`,
  adds up the time actually listened: only steps of the position of at most 2 seconds count, so a
  seek adds nothing and a pause stops the count. At half of the track or 4 minutes (only 4 minutes
  for a track of unknown duration, `duration_ms` 0) it sends `POST /api/plays` for that play
  ([library-api.md](library-api.md#plays)); playing the track again is a new play. The count goes on:
  on a pause, at the end of the queue, when the page closes or hides, and when the next play starts,
  it sends the same play again with the time listened so far, and the server keeps the longest.
A play that fails for the network, a server error, 408 or 429 waits in memory
  and goes again 30 seconds later, in order; one the server refuses is dropped. Signing out sends
  at once the plays waiting to go again and waits for their answer, then drops those that failed
  again, so none goes after the session has ended or under the session of the next user of the tab.
- Now playing: `NowPlayingReporter` (`web/src/lib/player/now-playing.ts`), given to the
  engine through `onchange`, sends `PUT /api/me/now-playing` at each change of the track or of the
  state (`loading` and `buffering` count as `playing`, `idle` and `error` as `stopped`), and
  every 30 seconds while a track plays or waits paused ([library-api.md](library-api.md#now-playing)).
  It reports where a call of the engine ended, not its steps (a new track still `paused`, then
  `loading`), and sends the updates one after the other, each once the one before has its answer
  or after 10 seconds, so the server applies them in order. Signing out stops the player and
  waits for its last update before the session ends: the other devices see the user stop
  listening, and no update gets a 401. A server that does not answer holds the sign-out 10 seconds
  at most: the session still ends.
- A browser that refuses to start without a gesture of the user leaves the engine `paused`. Safari
  lets an element play without a gesture only once it played with one, so the first `play` (or
  `resume`) also starts and stops the second element: it can then play the next track by itself.

`/dev/player?tracks=ID,ID` (development only) plays tracks of the server through the queue;
`web/tests/player.spec.ts` drives it on Chromium, Firefox and WebKit against the test server. With
`?sync` the page also keeps its queue on the server (`web/tests/queue.spec.ts`).

## Queue

The queue of the web player is `Queue` in `web/src/lib/player/queue.svelte.ts`, and `Player`
(`player.svelte.ts`) connects it to the engine: after each change the engine gets the track to
preload as `next`.

- Play now (an album, a playlist, an artist, a mix or tracks, from an index) replaces the queue, in order,
  and turns shuffle off. "Casuale" replaces it with the tracks shuffled, from a playable one at random, and
  turns shuffle on; with nothing to play it says so. The button of the player mixes the queue as it is.
- On Tracks, and on a smart playlist longer than its page, the server draws the tracks of "Casuale"
  (`random=true`). They come in the order of the list, which turning shuffle off gives back.
- "Riproduci" and "Casuale" wait when only the server knows the tracks (`web/src/lib/player/start.ts`). The
  last gesture wins: the tracks are dropped if the user started something meanwhile, a station or a book
  too, paused the music or pressed one of the two again. If the server does not give them, a toast says so
  and the music goes on. "Riproduci dopo" and "Aggiungi alla coda" have the same toast.
  Pending additions, including folders, belong to the account that requested them. Signing out
  cancels their requests and the next account sees neither their tracks nor their notifications.
- "Riproduci dopo" puts tracks right after the current one, "Aggiungi alla coda" at the end, each with
  its toast ("Dopo questo brano: …", "Aggiunto alla coda: …"). Entries can be removed, moved and cleared;
  a track can be in the queue twice.
- A track the user disabled stays in a list played now but is skipped; "Riproduci dopo" and
  "Aggiungi alla coda" leave it out. The event `userdata.changed` disables or enables it again in an
  open queue.
- Shuffle keeps the current track first and mixes all the others after it, the ones already played too
  (Fisher-Yates); turning it off gives back the order the queue had, with the changes made meanwhile.
- One more pass of the shuffle keeps the artists apart: a track that follows one of the same artist swaps
  places with the next track of another artist. The first main artist counts, guests do not, and two
  tracks without an artist are never alike. When only one artist is left its tracks play in a row, so an
  album or an artist is mixed as before. Disabled tracks go last. The pass takes linear time and no
  request: the artists come with the tracks. In 1,000 shuffles of 10 artists with 10 tracks each, 0.1 tracks
  on average follow one of the same artist, against 9 without the pass; 10,000 tracks take 1 to 2 ms.
- Repeat: `off`, `all` (after the last track the first), `one` (the track again at its end; Next
  still moves on).
- A track that fails moves on as Next does, so "ripeti uno" does not play it again; once every playable
  track of the queue failed in a row, the player stops there.
- Play now with no playable track at or after the chosen one, or "Casuale" with none at all, leaves the
  queue, shuffle and the music as they are.
- Shift+Enter in the search palette plays the result (`web/src/lib/player/app.ts`).

The server keeps the queue of each user, so another browser or device finds it again:

- `GET /api/me/queue` answers `tracks` (as `GET /api/tracks` shows them to the user, in order),
  `current_index`, `position_ms`, `updated_at` and `changed_by`; an empty queue if never saved. A track
  gone from the library is left out; if it was the current one, the next is current, from its start.
- `PUT /api/me/queue` replaces it with `track_ids`, `current_index` and `position_ms` (204);
  `POST` does the same for `navigator.sendBeacon`. A `current_index` outside the tracks or a negative
  position is a 422. Shuffle and repeat stay in the page: the server keeps the play order.
- On two devices the last one where the user changed something counts. Each page picks a random
  `client_id` and increases `sequence` for every save, including beacons. The server ignores a save
  with an old or repeated sequence for the eight most recently used pages. An automatic save
  (`automatic: true`) also yields to a change on another page or in an app. Ignored saves return 204.
  Clients without these fields still replace the queue as before.
  Play, also after a pause, a jump, a seek, shuffle and an edit of the queue always count.
  The end or failure of a track, a pause, a change of repeat and the page closing or hidden are automatic.
  The music goes on while its saves are ignored. As for a [book](#audiobook-playback), only the first
  request for a choice can claim the queue.
- The page (`sync.ts`) sends a choice at the end of the action, before a page can sleep with it pending.
  The seek slider commits on release. Automatic changes wait 2 s after the last change. A pause saves
  at once. If it overlaps a pending choice, the page saves again automatically after the choice settles.
  When the page closes or goes to the background it uses `sendBeacon` for unsaved changes or
  a track playing. If the browser refuses the beacon, the page tries a PUT immediately. Queue PUTs
  use HTTP keepalive up to a total of 64 KiB in flight. A larger queue uses a normal request, which
  the browser can cancel if the page closes before delivery.
- On opening, the saved queue comes back in the order it played, with shuffle off, as only that order is
  saved. It is paused at its position. Before Play, only a nonzero position needs a `HEAD` to
  identify a transcode (the stream then opens at its offset). A current track disabled since gives its place to the
  next playable one, from its start.
- Signing out first saves what changed, or the position of a track playing, and waits for the
  saves on their way, so none goes after the session has ended; a save that fails is
  dropped, not sent again without a session. It then stops the music,
  and the next user of the tab gets an empty player: nothing of the queue of one user is saved to
  the queue of another.
- The Subsonic `getPlayQueue` and `savePlayQueue` (and their `ByIndex` forms) share the same
  queue, with `changed_by` the name of the app ([subsonic.md](subsonic.md#queue)).

## Player island

The pill on the right of the top bar shows the current audiobook, radio station or music track.
It disappears when there is nothing to control. The implementation lives in
`web/src/lib/player/island/`.

- For music the pill shows a spinning record, track title and artists, three moving bars and a
  separate Play/Pause button. The accent fades from 3% to 20% behind the portion already played.
  Pausing freezes the record, bars and fill. Hovering over the part that opens the panel enlarges
  the pill by 3%. It measures up to 440 × 44 px. On phones only the artwork and action button remain.
- Click the artwork or text, or press Enter or Space on the opener. The panel appears 8 px below
  the pill. Both stay aligned on the right as the page scrolls. A short window lets the panel
  scroll internally. Escape inside the panel or the collapse button returns focus to the opener.
  The opener also closes the panel, as do an outside click, navigation and switching source. An
  outside click on the row of a track does no more than that: the row plays at the next click.
- From the top right the panel fades in, moves down 8 px and scales from 98% to full size in
  200 ms (`cubic-bezier(.2,.8,.2,1)`). Closing reverses the motion in 160 ms
  (`cubic-bezier(.4,0,1,1)`), then removes the panel. Reduced motion skips both animations
  and stops the record and equalizer.
- With ambient backgrounds enabled, the panel mixes the album's `ambient_color` at 55% over
  #15151b and fades to #15151b at 70% of its height. A track change updates the background in
  place. `panelTint` darkens the color in 2% steps until muted text (#a1a1aa) has at least 4.5:1
  contrast at the top. With no color or with the preference off, the background is solid #15151b.
- For station logos (including generated initials) and audiobook covers the browser samples the
  same-origin image on a 16 × 16 canvas. It averages RGB channels of pixels with alpha at least
  128, caches the result by image URL and applies the same contrast check. Unavailable or fully
  transparent images leave the panel solid.
- Full (`Panel.svelte`): the cover with the record turning behind it, the state ("In riproduzione",
  "In pausa", "Caricamento"), the title (two lines at most, then "…"; the tooltip shows it whole),
  artists and album as links on one line, format and year ("FLAC 24/96 ·
  2024", from the `quality` of the track, as the server writes the format of an album), the times and
  the progress as 56 bars, in the accent up to the position, with the
  slider over them, seen only with the keyboard focus, Shuffle, Previous, Play/Pause, Next, Repeat (off, all, one), Mute and the
  volume (`Controls.svelte`). There is no lyrics view: the "Testo" button stays hidden.
- "Prossimi" (`UpNext.svelte`): the next five playable tracks; a row plays its track, its buttons
  move it past the previous or next row shown (the disabled tracks it hides stay where they are) and
  remove it from the queue.
- Shuffle, Repeat and Mute expose their state with `aria-pressed`. Sliders use `aria-valuetext`
  ("1:36 di 4:12", "70%").

`web/tests/island.spec.ts` checks it with axe in each state (no queue, compact and full, paused and
playing) on Chromium, Firefox and WebKit; `web/tests/island-frame.spec.ts` checks the width, the
alignment, the long title and the closing animation.

### Shortcuts and Media Session

The keyboard shortcuts of the player (`shortcuts.ts` and `Shortcuts.svelte` in the top
bar) work on every page, outside text fields and without Ctrl, Cmd or Alt:

| Key | Action |
| --- | --- |
| Space | Play/Pause, unless the focus is on a control that Space presses |
| ← / → | Back or forward 5 seconds |
| Shift + ← / → | Previous or next track |
| ↑ / ↓ | Volume up or down by 10%; turns the sound on again when muted |
| M | Mute |
| ? | The "Scorciatoie" dialog, which lists them |

A key the focused control uses itself (a slider moves with the arrows) is not a shortcut. The buttons
name theirs with `aria-keyshortcuts`.

`media-session.svelte.ts` gives the browser's Media Session the current track (title, artists,
album, covers of 256 and 512 px), the state and the position (`setPositionState`), so the lock
screen, the media keys and headsets show and drive the player: play, pause, previous and next track,
seek to a point, back and forward (10 s unless the system says). An action the browser does not know
is skipped. `web/tests/shortcuts.spec.ts` checks the shortcuts and the metadata.

WebKit also sets the state itself: "playing" once it admits the play of an audio element, which
comes a task or more after `play()`, and "paused" on a pause. A station stopped before its play was
admitted would leave the system "playing" with nothing on air, so the radio tells the Media Session
when the stop has emptied its element (`emptied`, which comes after the admission), and the state is
written again. `web/tests/radio-live.spec.ts` stops a station as it starts.

## Downloads

Users with the permission `download_originals` ([permissions.md](permissions.md)) and access to the
corresponding library can download original files. The music routes are declared in
`crates/melodico-server/src/routes/library.rs`, the handlers are in
`crates/melodico-server/src/library/download.rs`, and the names and the ZIP are in
`melodico_media::download`. The Subsonic `download` uses the same code
([subsonic.md](subsonic.md#streams-and-downloads)).

| Request | Answer |
| --- | --- |
| `GET /api/tracks/{id}/download` | The original file, as `GET /api/tracks/{id}/stream` sends it (ranges included, so a download can resume), with `Content-Disposition: attachment` |
| `GET /api/albums/{id}/download` | A ZIP of the tracks of the album that are not missing, disabled ones included: `application/zip`, `Content-Disposition: attachment` |
| `GET /api/audiobooks/{id}/download` | Original with range support for a single file, otherwise a ZIP in playback order |

Audiobook downloads require the Audiobooks library and a configured audiobook folder.
The server opens each file beneath that folder without following symlinks.

Without a session the answer is 401 `unauthorized`; without the requested library 403
`forbidden_library`; without the permission 403 `forbidden_permission`. An unknown track, or an
album that is unknown or has no track left, is 404 `not_found`.

### Names

| What | Name |
| --- | --- |
| A track | `NN - Title.ext`: the number on its disc with two digits at least, the title, the extension of the file |
| A track without a number | `Title.ext` |
| A track of an album of several discs, in the ZIP | `D-NN - Title.ext` |
| An audiobook | `Author - Title.ext` or `Author - Title.zip` with the original file names under `Author - Title/`. Without an author use the title alone. |
| The album ZIP | `Artist - Album.zip`, or `Album.zip` without an album artist |
| A track in the ZIP | `Artist - Album/NN - Title.ext` |

Each name is cleaned so Windows, macOS and Linux all take it: `< > : " / \ | ? *` and control
characters become `_`; dots and spaces at the ends go; a device name of Windows (`CON`, `PRN`,
`AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, with any extension) gets a leading `_`; a name
stops at 200 bytes; an empty name becomes `_`. Two tracks of a ZIP with the same name, also
ignoring case, become `NN - Title.ext` and `NN - Title (2).ext`. `Content-Disposition` gives the
name in ASCII in `filename` (other characters as `_`) and whole in `filename*` (RFC 6266).

### The ZIP

The ZIP is written while it is sent, without temporary files: a task reads each file in chunks of
64 KiB and writes it in the ZIP, and the answer sends what the task wrote. The task waits while the
client is slow, so the memory stays that of a few chunks, whatever the size of the album
(`crates/melodico-server/tests/download_memory.rs` sends 2 GiB and checks the peak RSS).

- Files are stored, not compressed: audio does not compress, and a stored ZIP opens fast.
- The ZIP is zip64, so a file or the whole ZIP can pass 4 GiB, and names are UTF-8. The writer is
  the streaming writer of `async_zip` 0.0.19. The CRC and size of a file are known
  only after its bytes: its local header has a zip64 extra field and the flag of a data descriptor,
  and a 16-byte data descriptor follows its bytes with the CRC and `0xFFFFFFFF` in both 4-byte
  sizes, not the 8-byte sizes of a zip64 descriptor (APPNOTE 4.3.9). The central directory holds the
  real CRC and sizes, so a reader of the central directory (`unzip`, 7-Zip, Explorer) opens the ZIP;
  a reader that reads the ZIP as a stream from its local headers (`bsdtar`, libarchive) finds no
  valid end of each file.
- Each entry has the modification time of its file, in the server's local time to 2 seconds, as
  MS-DOS dates are; a file dated before 1980 keeps the ZIP default.
- The size is not known in advance: the answer has no `Content-Length` and no ranges.
- Albums skip files gone since the scan. A missing or unreadable book file, any other error or shutdown of the
  server, ends the answer with an error, so the client sees a failed download, never a cut ZIP that
  looks whole.
- The download has no API timeout; it ends when the client leaves or the server shuts down.

## Audiobook playback

The web app pauses music and keeps its queue and position when a book starts. A separate audio
element shares the volume and mute settings. Starting music or radio releases the book.

Book positions are absolute milliseconds. Within a chapter the file position is the book position
minus the chapter start plus its file offset. At an exact boundary the next chapter owns the
position. An internal chapter uses the same stream. At the end of a file playback opens the next
file at its first chapter. Seeking uses the same stream negotiation as music.

A failed stream or a failed stream type check uses the [same recovery as music](#web-player),
including detection of silent streams and the server's `Retry-After` delay. The last position
in the file survives a browser reset to zero. Playback resumes automatically from there, with
the same speed and without a new Play taking over from another device. Pause, a jump or another
source cancels the wait. If the file cannot play, the book pauses with an error message.

The player keeps the chapters and times the book had at Play. A scan can find or lose files before the
one that plays, so each save also names that file and the point in it, and the server works out the
place in the book as it is by then.

The browser writes changed progress every 15 seconds, on pause and on completion. Each PUT uses
HTTP keepalive so it can finish during a reload. Normal writes run in order and update the
catalogue and detail cache. When the page hides, the browser sends any remaining positions
immediately and skips cache updates for those requests. A per-page sequence number lets the
server ignore late writes. Resuming waits for pending saves and reads the latest position from
the server, including changes made on another device. Viewing a book leaves progress unchanged.

On two devices the last one where the user pressed Play counts. Each save tells whether the user
chose the point or the page saved on its own (`automatic`):

| On the page | Save | After a choice on another device |
| --- | --- | --- |
| Play, also after a pause or from the start | when the audio starts | counts, also further back |
| A skip, a chapter, a bookmark or its undo | when the audio starts, or at once if paused | counts, also further back |
| Mark as finished, reset progress | at once | counts |
| 15 seconds of playback, a pause of the user or of the browser | automatic, if the position changed | ignored |
| Page hidden or closed, another source, sign-out | automatic, if the position changed | ignored |
| The end of the book | automatic | ignored |
| Paused, or only open | none | the other device keeps the book |

When the server ignores a save, playback here pauses without saving and a message says why. Play then
continues from the place of the other device. If the book was finished there, Play shows the end and
plays nothing: only the next Play starts the book over.

A chapter, a bookmark or a restart chosen at the end of a book saves nothing for the first 7 seconds.
**Go back** is there for 6 of them, and a place in missing files comes back only if no save has replaced
it. A book closed sooner saves nothing. For an open book the position of the player decides, so the
chapters chosen while a finished book is heard again are saved at once.

For both books and music, while the first save of a choice waits for its answer, a pause or the
page closing sends an automatic save. Only a new choice can take over from another device.
A retry is automatic too. If the first response was lost after the server saved the choice, the retry
must leave a more recent choice on another device intact.
A failed save of a pause is tried again every 15 seconds while the book stays open, and before Play
reads the position. A save the server refuses (a 4xx but 429) is not.

The pill shows a portrait cover, chapter title, book title and chapter number with the total.
Its fill tracks the current chapter. Open the panel to see the authors, narrator and format,
seek between elapsed and remaining chapter time, add a bookmark or adjust the volume.
The chapter list shows the previous chapter, the current one with a progress bar and up to two
more. Choosing one starts it from the beginning and saves that position when playback starts.
The panel stays open. The time left for the whole book reflects the reading speed.

Left and Right skip across chapter and file boundaries. Settings › Preferences controls the
intervals for both the buttons and the arrow keys (15 seconds back and 30 forward by default).
Shift with those arrows selects the previous or next chapter. Space toggles playback outside
controls. The player panel offers five reading speeds (0.8×, 1×, 1.2×, 1.5× and 2×).
The browser preserves pitch and remembers the speed for each account and
book on this device. A browser without a saved speed uses the account default even when resuming
a book started elsewhere. Music and radio keep their normal speed.

On browsers with Media Session, the chapter is the track, the book is the album and the authors
are the artists. The system timeline seeks within the chapter. The system skip and chapter buttons
follow the same rules as the keyboard. Close audiobook saves the position and removes the
book pill. If music was queued, its pill returns and Play resumes the paused queue.
Losing access to Audiobooks releases a buffered book too.

## Playback measurements

Run `pnpm exec vitest run src/lib/diagnostics` in `web` to repeat the synthetic clock tests.
The meter follows one active timeline. Each duration with a count and sum uses real seconds.
Divide the sum by the count only when the count is positive. Start attempts run from the
player command to the first sample beyond the requested position. They include resumes
and automatic transitions, reported separately too. If the browser denies a play request,
the active attempt fails. A late refusal of a replaced source does not affect the current
one. Cancellation, failure, interruption and
no progress within 30 seconds give separate outcomes. A seek has its own delay. It never
contributes a start. A source change closes the previous measurement.

Samples normally arrive every 250 ms. After progress begins, a second without movement
counts as one stall from the last progress through the first moving sample or termination.
A stream retry or stall begins a recovery. Repeated probes during the same wait count once.
A single browser event cannot establish a stall. Paused time is excluded. Sample gaps
over 1.25 seconds interrupt measurements and are reported separately. Rates per hour
use observed time between moving samples outside stalls. Without such time they are null.
Short interruptions can be missed and boundaries are approximate to a sampling interval.
A moving timeline cannot prove sound reached the speakers.

For music run `pnpm exec vitest run src/lib/player/diagnostics.test.ts`. Samples use the
active element or decoded voice, including any transcode offset. The handover to decoded
audio preserves the same start. The next track takes ownership at promotion, even during
a fade. The interval to its first progress is a transition delay, with no inference about
audible silence. Counts distinguish streaming, decoded and suspended Web Audio samples.
After a decoded track ends, replay starts at the selected cue even when the queue still
shows the final position. The focus loop, spare element and decoder fetch never drive the clock. A failed decode
that falls back to streaming adds no fatal error. Network waits and server backoff can
span several probes inside one recovery.

For audiobooks run `pnpm exec vitest run src/lib/audiobooks/diagnostics.test.ts`. Book
starts include a pending book detail lookup. The same 30-second deadline applies during
the lookup. A late response cannot replace a timeout or add a second attempt. When a
lookup predates the session, only subsequent progress counts. An unavailable bookmark
can fail to start while the current book continues playing. A saved position or bookmark away from the
beginning is a resume. Its absolute error compares the first advancing sample in book
seconds with the requested point plus elapsed time since the playing event multiplied
by playback speed. This estimate includes seek precision and event delivery delays.
Chapter delay spans the samples on either side of an internal boundary. File delay
runs from the end of one file to movement in the next. Source opens include retries and
manual jumps. The tests check saves and updated positions separately from the report.

For live radio run `pnpm exec vitest run src/lib/radio/diagnostics.test.ts`. Tune time
starts with the instruction to play the station. Switching away from a live station to
another measures retune time. Metadata is optional. Unexpected ends are a subset of
fatal errors. A new play of the same failed station counts as a manual retry. A stop
measures local release of the element, without waiting for the server. Cross-player
delays belong to the incoming medium. The old book and radio streams are released,
while paused music can stay buffered for a later resume.

### Run a local session

Open your account menu and choose **Playback diagnostics**. Select **Start diagnostics**
to observe playback in this tab. The activity button in the top bar shows the session
status. On narrow screens the pulse icon means recording is active and a document icon
means the report is ready. Play music, an audiobook or radio, then open the activity button and select
**Stop diagnostics**. The session stops automatically after 30 minutes, including
time spent with the tab suspended. Reloading, leaving the page or signing out clears
the session. Changing pages within the web app keeps it running. The server requires
no configuration. Prometheus can stay off.

Open the report to inspect the totals and the underlying JSON. The file from
**Download report** contains exactly this preview. Durations are rounded to milliseconds.
You choose whether to share the file yourself. **Discard report** removes the in-memory
copy and makes another session possible. The report covers one tab and one observation
window. It cannot describe other listeners, third-party players or production-wide rates.

To repeat the checks with the synthetic library, use the normal web test build and run
the following commands in `web`. The last run enables a private metrics listener on
a temporary loopback port. Both runs check the same local-only behavior.

```sh
pnpm exec vitest run diagnostics
pnpm exec playwright test playback-diagnostics.spec.ts
E2E_METRICS=1 pnpm exec playwright test playback-diagnostics.spec.ts
```
