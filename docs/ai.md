# AI providers

`melodico_providers::ai` holds the clients of the AI providers. melodico calls them only when a
user with the AI permission uses an AI feature, and only if the admin configured a provider.
The keys are in the server's environment, one per provider, never in the database or in the UI;
Settings → AI and services → Monitoring checks a key by listing the
models of the provider.

## Settings

The keys are in the server's environment, one per provider with a fixed name, or in a file
([configuration.md](configuration.md#ai-providers)):

| Provider | Variable | Text | Images |
| --- | --- | --- | --- |
| `openai` | `MELODICO_AI__OPENAI__API_KEY` | yes | yes |
| `google` (Gemini) | `MELODICO_AI__GOOGLE__API_KEY` | yes | yes |
| `anthropic` | `MELODICO_AI__ANTHROPIC__API_KEY` | yes | no |
| `xai` (Grok) | `MELODICO_AI__XAI__API_KEY` | yes | no |
| `moonshot` (Kimi) | `MELODICO_AI__MOONSHOT__API_KEY` | yes | no |
| `ollama` | `MELODICO_AI__OLLAMA__URL`, with `…__TOKEN` or `…__USERNAME` and `…__PASSWORD` if a proxy asks | yes | no |

A provider is configured when its key is set (Ollama: its URL). `melodico_server::ai::Ai` holds the
configured ones and builds their clients; the keys never leave it.

In **AI providers**, turn on the provider, confirm that the key holder pays for every call and
choose **Turn on**. The server records the admin and time in `ai_cost_acks`. Switching the provider
off revokes this consent immediately, preserving the model choices. Under **AI features**, an
admin picks the provider and model of each function
(`ai_functions`). The API also keeps `track_match` and `smart_from_text`, but Settings → AI and services does not
show them and no feature calls them.

| Function | What it asks | Model |
| --- | --- | --- |
| `track_match` | Unused: match tracks with Deezer when title, file name and duration are not enough | text |
| `smart_from_text` | Unused: a smart playlist from a description | text |
| `cover_prompt` | The prompt of a generated playlist cover | text |
| `cover_image` | The generated playlist cover | image: `openai` or `google` |

The admin API ([settings.md](settings.md#ai)):

| Request | What it does |
| --- | --- |
| `GET /api/admin/ai` | Every provider (`configured`, `images`, `costs`: `{by, at}` or null) and every function (`provider` and `model`, or null) |
| `PUT /api/admin/ai/costs/{provider}` | `{"accepted": true}` records who accepts the costs of a configured provider and when; `false` takes it back |
| `GET /api/admin/ai/models/{provider}` | The models of the provider, read from it now; `?image=true` the image models. A failure is 502 `provider_error` with the reason |
| `PUT /api/admin/ai/functions/{function}` | `{"provider", "model"}`: the provider must be configured, its costs accepted, and make images for `cover_image`; else 422 `invalid_request` |
| `DELETE /api/admin/ai/functions/{function}` | Turns the function off |

`features.ai` of `GET /api/server/info` is true when at least one provider is configured and its costs
are accepted; `features.ai_cover` when `cover_image` has a provider, configured and with its costs
accepted.

## Calls and limits

Every feature calls a provider through `melodico_server::ai::call::call`, which checks in this order:

1. The user has the permission `use_ai` ("Use the AI features"; admins by default): else 403 `forbidden`.
2. The function has a provider, configured and with its costs accepted: else 409 `ai_unavailable`.
3. The call fits in the daily limits and counts in `ai_usage` (`user_id`, `function`, `day`, `count`)
   before it starts: else 429 `ai_user_limit` ("you reached today's limit for this function") or
   `ai_server_limit` ("the server reached today's limit").
4. A provider failure returns 502 `provider_error` with its code in `error.details.reason`.
   The server releases the reservation for that day from both limits, including for an unusable image.

The limits are calls a day, in the server's local time, set in Settings → AI and services (`ai` of
`/api/admin/settings`, key `ai.limits` in `settings`), each from 0 (off) to 100 000:

| Limit | Default | Counts |
| --- | --- | --- |
| `user_text` | 50 | Each text function, per user |
| `user_images` | 10 | `cover_image`, per user |
| `server_text` | 500 | Every text function of every user |
| `server_images` | 100 | `cover_image` of every user |

One statement checks both limits and counts the call, so concurrent calls never go over a limit. Each call
writes one log line `ai call` with the user id, the function, the provider, the model, the outcome (`ok`
or the error code, such as `invalid_key`) and the time it took: never the prompt, the answer or the key.

## Generated playlist covers

The playlist owner or an admin on a shared playlist can request an AI image with `use_ai`.

1. `POST /api/playlists/{id}/cover/prompt?lang=it` suggests a description in Italian. The default
   language is English (`lang=en`). Other values receive 422. The response is
   `{"prompt", "refined"}`. melodico drafts it from the name, the description and the three most
   frequent main genres of the available tracks (of a smart playlist, its first 500 tracks now),
   and asks for the mood of that music: the library has no mood of its own. When `cover_prompt`
   has a text model, the model writes the draft again (`refined: true`), as one call of that
   function; without one, the draft comes as it is (`refined: false`). Other errors are those of
   every call.
2. Whatever the user leaves in the prompt (1 to 2000 characters), melodico adds the fixed rules
   at its end, `COVER_RULES` of `melodico_core::playlists::prompt`: a square image of
   1024×1024, no text, letters, numbers, words or logos, no real people. The user cannot take them
   away; the web app shows them under the prompt.
3. `POST /api/playlists/{id}/covers/generate` with `{"description"}` generates the cover, as one call of
   `cover_image` (its daily limits: `user_images`, `server_images`). melodico checks permissions and
   the prompt first (an empty prompt is 422 and no call), then the image: it must decode as a JPEG,
   PNG or WebP of at most 10 MiB with each side from 256 to 4096 pixels, else 502
   `provider_error` (log outcome `invalid_output`). It cuts the central square and saves a new
   JPEG of 1024×1024 without metadata. The route runs without the
   API timeout of 30 s; the image model has 120 s.
4. Success returns 201 with the new history entry. The server stores its description, full prompt,
   provider and model. Only `PUT /api/playlists/{id}/cover` applies a saved image
   ([playlists.md](playlists.md#covers)).

In **Change cover**, choose **Generated with AI**. Without permission or a configured
image provider this option explains what is missing. Existing images are still available.
The cost notice explains who pays the provider and shows today's image usage and limit.
**Suggest** fills in the description in the interface language. You can also write your own
or reuse one from the history. **Generate** saves an image and updates the usage bar.
It is disabled with an empty description, while waiting or at the daily limit.

The web app distinguishes an invalid key, a refused description and a timeout by the
provider's error reason. It also distinguishes a user limit from a server limit.
A failed attempt leaves the description in place so you can edit it or retry.

Privacy: besides the genres, the name and description of the playlist go to the `cover_prompt` text
model, and the description the user submits goes to the image model; the note on privacy in Settings → AI and services
says so.

## Text models

The trait `TextModel` sends a `TextRequest` (system and user messages, the JSON Schema of the answer, a
token limit and a timeout) and lists the models of the key. `complete_json::<T>` parses the answer with
serde into `T`; an answer that is not valid JSON for `T` is asked for once more, then the call fails
with `invalid_output`.

The schema must suit strict structured output: an object at the root, every property in `required`,
and `"additionalProperties": false` on every object.

| Provider | Client | Structured output | Models |
| --- | --- | --- | --- |
| OpenAI | `OpenAiCompatible`, `Preset::OpenAi` | `response_format` `json_schema`, strict | `GET /models` |
| xAI (Grok) | `Preset::Xai` | `json_schema`, strict | `GET /models` |
| Moonshot (Kimi) | `Preset::Moonshot` | JSON mode (`json_object`), the schema in the system message | `GET /models` |
| Google Gemini | `Preset::Gemini` (OpenAI-compatible endpoint) | `json_schema`, strict | `GET /models` |
| Ollama | `Preset::Ollama`: the URL of the server, with no authentication, a token or user and password | `json_schema` | `GET /v1/models`, else `GET /api/tags` |
| Anthropic | `Anthropic` (Messages API, `anthropic-version: 2023-06-01`) | `output_config.format` `json_schema` | `GET /v1/models`, page by page |

OpenAI and xAI get the token limit as `max_completion_tokens`, the others as `max_tokens`.

## Image generators

The trait `ImageModel` generates one square image of 1024×1024 from a prompt and lists the image models
of the key. The image arrives in base64; melodico decodes it and checks that it is a whole PNG or JPEG with
a size (start, end and header of the file), else the call fails with `invalid_output`.

| Provider | Client | Request | Models |
| --- | --- | --- | --- |
| OpenAI | `OpenAiImages` | `POST /images/generations`, size `1024x1024`; `response_format: b64_json` for DALL·E only | `gpt-image-*` and `dall-e-*` of `GET /models` |
| Google | `GeminiImages` (Gemini API) | `POST /models/{model}:generateContent`, aspect ratio 1:1 | models of `generateContent` with `image` in their name |

A prompt or an image stopped by the safety filters fails with `refused`.

## Errors

A failed generation or suggestion reports the provider code below in `error.details.reason`
and does not consume a daily allowance.


Every failure is an `AiError`, with a stable `code()` for the web app and an English message:

| Code | When |
| --- | --- |
| `invalid_key` | 401 or 403, or a provider that says the key is not valid |
| `quota` | 402, an `insufficient_quota` or billing error, or a used-up credit (a 429 only with such a code) |
| `rate_limited` | 429 otherwise, Google's `RESOURCE_EXHAUSTED` included, with the wait of `Retry-After` or of Google's `RetryInfo` |
| `timeout` | No answer within the timeout of the request (30 s for model lists), or 408 and 504 |
| `refused` | Refused by the safety filters |
| `invalid_output` | Invalid JSON twice, or a broken image |
| `unavailable` | No connection, or 5xx |
| `provider` | Any other error: the status and the first 300 characters of the provider's message |

Keys never appear in errors, in `Debug` output or in logs: header values carrying them are marked
sensitive.

## HTTP and TLS

One reqwest client serves every provider: rustls with the ring crypto provider and the certificates of
the system (`rustls-platform-verifier`); connection timeout 10 s.

reqwest's default crypto provider, aws-lc-rs, carries the OpenSSL license, which `deny.toml` does not
allow, so the workspace builds reqwest with `rustls-no-provider`. Cargo unifies features, so every reqwest
client of the workspace, tests included, panics when it is built unless a process-wide provider is
installed first: `melodico_providers::install_crypto_provider()` installs ring. `melodico_providers::ai` calls
it before its client, as the Deezer client does; the tests of `melodico-server` call it before theirs (in
`common::client()`, `client.rs` and `shutdown.rs`). ring lacks post-quantum key exchange, hence the
`deprecated` warning that the function allows.

## Tests

Contract tests in `crates/melodico-providers/tests/` run each provider against a fake server
(`tests/common`): the request (path, headers, body), the parsing of the answer and the errors. No test
calls a real provider: real providers are tried by hand, with a key of one's own.
