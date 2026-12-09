# AI stories and narrative style

Every quest gets a short story: a quest title, two to four sentences and a line for when it is
done. The server writes it in the background in the language of the quest's creator. Without an
AI provider, or when the AI fails, the quest gets a template story instead; nothing else changes.

How it works is described in [ADR 0007](decisions/0007-ai-stories.md).

## Configuration

All variables are listed in [`server/.env.example`](../server/.env.example).

### Anthropic

```sh
QUESTHOLD_AI_API_KEY=sk-ant-...
# QUESTHOLD_AI_MODEL=claude-haiku-5-5  # default; fast and cheap
```

### OpenRouter

```sh
QUESTHOLD_AI_PROVIDER=openai
QUESTHOLD_AI_BASE_URL=https://openrouter.ai/api/v1
QUESTHOLD_AI_API_KEY=sk-or-...
QUESTHOLD_AI_MODEL=anthropic/claude-haiku-5-5
QUESTHOLD_AI_HTTP_REFERER=https://quest.example.org   # optional
QUESTHOLD_AI_TITLE=Questhold                          # optional
# Paints profile portraits from selfies; any image model OpenRouter offers
QUESTHOLD_AI_IMAGE_MODEL=google/gemini-nano-banana-3   # optional
```

### Ollama (local model)

```sh
QUESTHOLD_AI_PROVIDER=openai
QUESTHOLD_AI_BASE_URL=http://localhost:11434/v1
QUESTHOLD_AI_MODEL=llama3.2
```

llama.cpp (`llama-server`) and vLLM work the same way with their `/v1` base URL. Models without
JSON-schema support are detected automatically (`QUESTHOLD_AI_STRUCTURED_OUTPUT=auto`); the
server then asks for plain JSON and validates it.

### Costs

Each new quest, each change of a quest's title or description, each preview and each quest in
"retell open quests" is one AI request. Two daily limits (UTC days) cap the cost:

| Variable | Default |
|----------|---------|
| `QUESTHOLD_AI_DAILY_LIMIT_PER_PARTY` | 100 |
| `QUESTHOLD_AI_DAILY_LIMIT` (all parties) | 1000 |

On top of that a party can make at most 20 requests per minute. Over a limit, quests get template
stories and previews are refused until the limit resets.

## Nightly chronicle

Every evening at the party's `chronicle.time` (default 20:00, party time zone) the server writes
"the chronicle of the day": one or two sentences about what each hero finished, in the party's
narrative style, in every language spoken in the party. The prompt
([`server/prompts/chronicle.v1.md`](../server/prompts/chronicle.v1.md)) gets only a compact summary
(quest titles, XP, helping, streaks, level-ups), never the whole stories. All languages come from
one AI request (one object per language tag), so a two-language party pays the same as a one-language
party; without AI it is a template from `server/locales/*/stories.ftl`. On a day without
finished quests the party gets a playful sentence or, with `when_empty: skip`, nothing.

## Weekly review, boss and hero descriptions

On Sundays the chronicle is joined by a review of the week
([`weekly.v1.md`](../server/prompts/weekly.v1.md)): who earned how much, who helped most, the
chore that waited longest and the weekly boss. Each week's boss is invented once, in all
the party's languages in one request, from the open chores ([`boss.v1.md`](../server/prompts/boss.v1.md)). A hero's profile gets a short
description at most once a day per hero and language ([`hero.v1.md`](../server/prompts/hero.v1.md)),
built from their statistics, class and recent deeds. Quests nobody claimed for three days past their due date are
cursed and retold more dramatically. All of these count as AI requests and fall back to templates
from `server/locales/*/stories.ftl`.

The story prompt also sorts each quest into a category (kitchen, cleaning, laundry, …); the
categories decide the hero classes ([ADR 0014](decisions/0014-character.md)). From level 12 a
quest's creator can pick another preset for that one quest.

## Profile portraits

With `QUESTHOLD_AI_IMAGE_MODEL` set (OpenAI-compatible providers only), an uploaded selfie is sent
with a prompt in the party's narrative style to the provider's images API (`POST /images`), and the
painted portrait replaces the photo. At most three portraits per user and day; each counts as an
AI request. Without an image model, or if painting fails, the photo stays. See
[ADR 0012](decisions/0012-heroes.md).

## Narrative style

The prompt has a fixed part (output format, XP rules, language, lengths, safety rules) and a style
part. Only the style part can be changed, so a style can never break the output.

- **Presets** ship as files in [`server/styles/`](../server/styles/): Fantasy parody (default),
  Heroic epic, Silly, Sci-fi, Pirates and Cozy.
- **Own instructions** (up to 2000 characters, in any language) are added to a preset or replace
  its style. Stories are still written in the player's language.
- **Levels:** the server default comes from `QUESTHOLD_STYLE_PRESET`, `QUESTHOLD_STYLE_CUSTOM` and
  `QUESTHOLD_STYLE_CUSTOM_MODE`. Party admins can override it in the app; every change is kept as
  a version, and "reset" returns to the server default.
- **Preview** generates a sample quest with a style before saving it; it counts towards the limits.
- A new style applies to new stories. "Retell open quests" re-generates all open quests.

### Adding a preset

Create `<id>.toml` next to the other presets (or in the directory set by `QUESTHOLD_STYLES_DIR`,
no rebuild needed) with this structure:

```toml
[name]
en = "Detective noir"
de = "Detektiv-Noir"

[description]
en = "Rainy streets, a tired detective and the case of the missing socks."
de = "Verregnete Straßen, ein müder Detektiv und der Fall der verschwundenen Socken."

[style]
text = """
Written in English, describing tone, setting, perspective and humour.
"""

# Optional template texts for when the AI is unavailable; {task} is the chore.
[fallback.en]
titles = ["The Case of {task}"]
stories = ["..."]
completions = ["..."]
```

Without `[fallback.*]` the default style's templates are used. Restart the server to load it.
