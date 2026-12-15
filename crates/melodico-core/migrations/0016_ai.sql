-- The AI settings (LIR-304): the costs accepted for each provider and the model of each function.
-- The keys of the providers are never here: they live in the environment (ADR 0012). docs/ai.md.

-- The admin who ticked "the costs are charged to the key holder" for a provider, and when; the row
-- stays when that admin is deleted. No row: the provider is not used.
CREATE TABLE ai_cost_acks (
    provider TEXT PRIMARY KEY
        CHECK (provider IN ('openai', 'google', 'anthropic', 'xai', 'moonshot', 'ollama')),
    user_id  INTEGER REFERENCES users (id) ON DELETE SET NULL,
    at       INTEGER NOT NULL
) STRICT;

-- The provider and model of each AI function; no row: the function is off.
CREATE TABLE ai_functions (
    function TEXT PRIMARY KEY
        CHECK (function IN ('track_match', 'smart_from_text', 'cover_prompt', 'cover_image')),
    provider TEXT NOT NULL
        CHECK (provider IN ('openai', 'google', 'anthropic', 'xai', 'moonshot', 'ollama')),
    model    TEXT NOT NULL CHECK (model <> '' AND length(model) <= 200)
) STRICT;
