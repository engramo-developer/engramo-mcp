//! MCP Resources — static URI handles that expose live Engramo data as context.
//!
//! Resources are read by URI; the server fetches the relevant data from the API
//! and returns it as plain JSON text so the LLM can inject it into context.
//!
//! Available resources:
//!   engramo://card-schema           — CardContent JSON schema, validation rules, annotated examples
//!   engramo://catalogs              — all catalogs (id, name, card_count)
//!   engramo://learning/due          — due cards for today (card_id, face_text)
//!   engramo://learning/stats        — learning stats (due_count, total_count)
//!   engramo://learning-paths        — all learning paths (id, name)
//!   engramo://subscription          — userId, plan, limits and usage (= get_subscription_usage)
//!   engramo://catalog-filters       — allowed topics, levels, language codes and limits for
//!                                     catalog front/back languages (static view, no counts)

use rmcp::model::{
    ListResourcesResult, ReadResourceRequestParams, ReadResourceResult, Resource, ResourceContents,
};

use std::time::Duration;

use crate::client::{EngramoClient, MAX_PAGE_LIMIT};
use crate::dto::{
    CatalogFilter, CatalogSummary, DueCardSummary, LearningPathSummary, LearningStats,
    PagedResponse,
};
use crate::error::ApiError;

// ── URI constants ─────────────────────────────────────────────────────────────

pub const URI_CARD_SCHEMA: &str = "engramo://card-schema";
pub const URI_CATALOGS: &str = "engramo://catalogs";
pub const URI_DUE: &str = "engramo://learning/due";
pub const URI_STATS: &str = "engramo://learning/stats";
pub const URI_LEARNING_PATHS: &str = "engramo://learning-paths";
pub const URI_SUBSCRIPTION: &str = "engramo://subscription";
pub const URI_CATALOG_FILTERS: &str = "engramo://catalog-filters";

// ── Card schema document ──────────────────────────────────────────────────────

const CARD_SCHEMA_DOC: &str = "\
=== Engramo CardContent — Schema & Examples ===

CardContent fields:
  text         String     REQUIRED. The full plain text. This is the validation anchor.
  richText     Span[]     Optional. Styled segments. MUST concatenate to `text` exactly — the
                          server validates this and silently discards richText on mismatch.
  dictionary   {str:str}  Optional. Word-level translation map (face only). Keys: lowercase
                          source word. Values: primary translation; append \"; (here) X\" if
                          contextual meaning differs from the most common meaning.
  style        CardStyle  Optional. Card-level default style (font, color, alignment).
  audioId      UUID       Optional. A media_id from the `upload_media` tool (e.g. the user's own
                          voice recording). Never fabricate a UUID here.
  visualId     UUID       Optional. A media_id from `upload_media` for an image/video. Requires
                          `visualType` alongside it. Never fabricate a UUID here.
  visualType   String     Required if `visualId` is set. \"image\" or \"video\".
  youtube      Clip       Optional. A YouTube clip played for this side (language cards: put it
                          on the face). Shape: {\"videoId\": \"<11 chars>\", \"startMs\": int,
                          \"endMs\": int}. Rules: videoId is exactly 11 chars of A-Z a-z 0-9 _ -;
                          0 <= startMs < endMs; 500 <= endMs - startMs <= 30000 (ms); a side with
                          `youtube` must NOT also have `visualId`. The times must come from real
                          captions (the video's SRT/VTT/transcript) - never invent them.
                          Catalogs holding a clip count against the `youtube_catalogs_total` quota.
  youtubeStatus String    RESPONSE-ONLY (\"ok\" | \"unavailable\"), returned with a clip by
                          get_card. Never send it; it is ignored and cleared before any write.

Updating a card (update_card): face/back are per-key patches. Omitted keys keep their stored
value; `null` clears a key (audioId, visualId+visualType together, dictionary, richText, style,
youtube);
a value replaces it. Changing `text` without `richText` drops the stored formatting.
visualId and visualType must be set together or cleared together.

RichTextSpan fields:
  text         String     REQUIRED. A VERBATIM contiguous slice of the parent `text`.
                          Never insert extra characters, markers, or spaces not in the original.
  style        SpanStyle  Optional.

SpanStyle fields:
  fontColor     String     CSS color. \"#27AE60\" = green (correct/highlight), \"#E74C3C\" = red (warning).
  fontSize      int        Font size in points.
  bold          bool
  italic        bool
  underline     bool
  strikethrough bool
  superscript   bool
  subscript     bool
  fontFamily    String     Use \"monospace\" for code.

Rich-text validation rules (CRITICAL):
  R1. Set `text` to the complete original sentence first.
  R2. Every span.text must be a verbatim substring of `text`.
  R3. Spans must cover ALL of `text` — no gaps, no extra characters.
  R4. Concatenation of all span.text values must equal `text` exactly (character-for-character).
  R5. If no styling is needed, omit `richText` entirely.

=== Markup (Markdown) — structured card sides ===
Use `markup` (instead of `richText`) when a side needs STRUCTURE: code blocks, lists, tables,
headings, media links. Use `richText` when it needs colour or font size. One format per side.

Envelope (face and back each take one):
  \"markup\": { \"format\": \"markdown\", \"formatVersion\": 1, \"source\": \"<the Markdown>\" }
  format         String  lowercase id. Today ONLY \"markdown\" is accepted on write; any other
                         value is rejected with UNSUPPORTED_FORMAT. (Cards you read may carry
                         other formats; pass them through unchanged.)
  formatVersion  int     1 for markdown (defaults to 1 when omitted). Version 2 is not accepted yet.
  source         String  the Markdown text, <= 16 KB.
`markup` is replaced or cleared as a whole object, never merged field by field. The server
derives `text` (plain and speech version) from it and returns it.

Markdown v1 cheat-sheet (supported):
  - paragraphs (blank line); a single newline is a line break
  - *italic*, _italic_, **bold**, ~~strike~~, `inline code`
  - fenced code blocks (```lang) and indented code blocks
  - headings # ## ### (#### to ###### render as ###)
  - lists with -, * or 1. (nesting <= 4 levels; [ ] task lists are plain text); blockquotes with >
  - GFM tables (<= 20 rows x 6 columns); horizontal rule ---
  - links [text](https://...), autolinks and bare https URLs (<= 2048 bytes): tappable, open in the
    system browser; media links (R9) play instead; http:, mailto: and # links stay plain text
  - images ![alt](media:<uuid>) of the user's own uploaded images: an image chip, tap = full screen (R10)
  - CommonMark escapes (\\*, \\#, ...)
  - HTML formatting tags, attribute-free and properly closed: <b> <strong> <i> <em> <u> <s>
    <del> <sub> <sup> <mark> <small> <br>
Code-fence languages (anything else = plain monospace, no highlighting): bash (sh, shell, zsh),
c, cpp (c++), csharp (cs, c#), css, dart, go, java, javascript (js, jsx), json, kotlin (kt),
php, python (py), ruby (rb), rust (rs), sql, swift, typescript (ts, tsx), xml (html), yaml (yml).
Not supported (shown literally as typed): any other raw HTML (<script>, <div>, <span>, <a>,
<img>), tags with attributes, remote images ![alt](https://...) (only the alt text shows), math $...$ (plain
text for now), footnotes, front matter, emoji shortcodes (Unicode emoji work).

Markup rules:
  R6. ALWAYS tag code fences with a language from the list above (```python, never a bare ```).
  R7. NEVER send `richText` together with `markup` (the API answers CONTENT_FORMAT_CONFLICT).
      ALWAYS send `text` too, any value (e.g. a short plain version): the server derives the
      real `text` from `markup`.
  R8. No HTML beyond the tags listed, no remote images (only `media:` images, R10), math is not
      supported yet. An `https:` link (not a media link, R9) is tappable and opens in the system
      browser without confirmation: use descriptive link text that matches the destination and
      link only to trustworthy pages.
  R9. Media links: an `https:` link to an audio file (.mp3 .m4a .aac .ogg .oga .opus .wav .flac)
      plays on the card; a video file (.mp4 .m4v .mov; prefer .mp4 H.264, never .webm) or a
      YouTube link opens a player. At most 10 per side. Give each a short label:
      [Madrid](https://example.org/a.mp3). YouTube `t=` (or `start=`) and `end=` set the range:
      https://youtu.be/<11-char-id>?t=42&end=50. Only link to media the user may share.
      Any other https: link is a tappable link; http:, mailto: and # links are shown as their text.
  R10. Images: upload the image first with `upload_media`, take the returned media id and write
      ![short alt](media:<id>) (the 36-char hyphenated uuid, any case). ALWAYS give a meaningful
      alt: it is the chip label (empty alt shows \"Image\") and the plain text/search text. Tapping
      opens the image full screen. Any number of images (they do not count toward the 10 media
      links), also inside lists, tables and quotes. `media:` is valid ONLY as an image
      destination: [label](media:<id>) or a malformed uuid -> MARKUP_UNSAFE_URL. Any other image
      destination (https:, relative) shows only its alt text. Never send `markup.mediaIds`: the
      API derives it (output only).

Updating markup (update_card): send only the changed `markup` for that side. Sending a changed
`text` (or `richText`) WITHOUT `markup` drops the stored markup (plain edit); echoing the
unchanged `markup` keeps it; `\"markup\": null` clears it (the stored plain `text` stays).

Markup validation errors (HTTP 400, the code is in the message; the message names face/back):
  UNSUPPORTED_FORMAT       format/formatVersion not accepted (use markdown, version 1)
  CONTENT_FORMAT_CONFLICT  `markup` together with `richText` on the same side
  MARKUP_TOO_LARGE         source over 16 KB (Markdown) or 64 KB (any format)
  MARKUP_TOO_COMPLEX       nesting over 4 levels, or a table over 20 rows x 6 columns
  MARKUP_TOO_MANY_MEDIA    more than 10 media links on one side
  MARKUP_URL_TOO_LONG      a link URL over 2048 bytes
  MARKUP_UNSAFE_URL        a link with an unsafe scheme (javascript:, data:, ...); use https:; also
                           `media:` used as a link, or a malformed media uuid
  MARKUP_MEDIA_NOT_FOUND   a `media:` image id that does not exist or is not the caller's
  MARKUP_MEDIA_NOT_IMAGE   a `media:` image id whose media item is not an image
Fix the source and retry; do not retry the same payload.

=== Example 1: Simple card (no richText) ===
{
  \"face\": { \"text\": \"What is the capital of France?\" },
  \"back\": { \"text\": \"Paris.\" }
}

=== Example 2: Card with styled spans ===
Sentence: \"The quick brown fox jumps over the lazy dog.\"
Highlight \"quick brown fox\" in green:

{
  \"face\": {
    \"text\": \"The quick brown fox jumps over the lazy dog.\",
    \"richText\": [
      { \"text\": \"The \" },
      { \"text\": \"quick brown fox\", \"style\": { \"fontColor\": \"#27AE60\", \"bold\": true } },
      { \"text\": \" jumps over the lazy dog.\" }
    ]
  },
  \"back\": { \"text\": \"An English pangram.\" }
}

Span check: \"The \" + \"quick brown fox\" + \" jumps over the lazy dog.\" = face.text ✓

=== Example 3: Language-learning card with dictionary and back-side verb reference ===
Source sentence (es): \"He hablado con mi madre esta mañana por teléfono.\"
Grammar highlight: pretérito perfecto compuesto form \"He hablado\" in green.
Back: Ukrainian translation + (infinitive - participle) in green.

{
  \"face\": {
    \"text\": \"He hablado con mi madre esta mañana por teléfono.\",
    \"richText\": [
      { \"text\": \"He hablado\", \"style\": { \"fontColor\": \"#27AE60\", \"bold\": true } },
      { \"text\": \" con mi madre esta mañana por teléfono.\" }
    ],
    \"dictionary\": {
      \"hablado\":   \"розмовляв/розмовляла; (тут) поговорив/поговорила\",
      \"madre\":     \"мати\",
      \"mañana\":    \"ранок; (тут) сьогодні вранці\",
      \"teléfono\":  \"телефон\"
    }
  },
  \"back\": {
    \"text\": \"Я поговорив з мамою цього ранку по телефону. (hablar - hablado)\",
    \"richText\": [
      { \"text\": \"Я поговорив з мамою цього ранку по телефону. (\" },
      { \"text\": \"hablar - hablado\", \"style\": { \"fontColor\": \"#27AE60\" } },
      { \"text\": \")\" }
    ]
  }
}

Span checks:
  face: \"He hablado\" + \" con mi madre esta mañana por teléfono.\" = face.text ✓
  back: \"Я поговорив з мамою цього ранку по телефону. (\" + \"hablar - hablado\" + \")\" = back.text ✓

=== Example 4: Card with user-supplied audio (BYO audio, no server-side TTS) ===
The user already recorded their own voice for this card's face and gave you the file. You called
`upload_media` first (content_base64 of the recording, content_type=\"audio/mpeg\") and got back
media_id \"3fa85f64-5717-4562-b3fc-2c963f66afa6\" — use that value for `audioId` below. Never
invent a UUID; only use one actually returned by `upload_media`.

{
  \"face\": {
    \"text\": \"¿Me puede traer un café con leche, por favor?\",
    \"audioId\": \"3fa85f64-5717-4562-b3fc-2c963f66afa6\"
  },
  \"back\": { \"text\": \"Could you bring me a coffee with milk, please?\" }
}

=== Example 5: Language card with a YouTube clip ===
The face plays the 3.7 s clip of the video where this line is spoken. startMs/endMs come from
the video's captions, never guessed. The clip is on the face only; the back is plain text.

{
  \"face\": {
    \"text\": \"¿Me puede traer la cuenta, por favor?\",
    \"youtube\": { \"videoId\": \"M7lc1UVf-VE\", \"startMs\": 83200, \"endMs\": 86900 },
    \"dictionary\": { \"cuenta\": \"рахунок\", \"traer\": \"принести\" }
  },
  \"back\": { \"text\": \"Could you bring me the bill, please?\" }
}

To remove a clip later: update_card with face {\"youtube\": null}.

=== Example 6: Markdown code card (R6: language-tagged fence; R7: text sent, no richText) ===
{
  \"face\": { \"text\": \"Build a list of squares\", \"markup\": { \"format\": \"markdown\", \"formatVersion\": 1,
    \"source\": \"**List comprehension**: squares of 0..9?\" } },
  \"back\": { \"text\": \"squares\", \"markup\": { \"format\": \"markdown\", \"formatVersion\": 1,
    \"source\": \"```python\\nsquares = [x * x for x in range(10)]\\n```\\n\\nReads left to right: *expression*, then `for`.\" } }
}

=== Example 7: Markdown list card ===
{
  \"face\": { \"text\": \"Rust ownership rules\" },
  \"back\": { \"text\": \"rules\", \"markup\": { \"format\": \"markdown\", \"formatVersion\": 1,
    \"source\": \"**Ownership rules**\\n\\n- each value has one owner\\n- one owner at a time\\n- the value is dropped when the owner goes out of scope\" } }
}

=== Example 8: Markdown table card ===
{
  \"face\": { \"text\": \"Ser vs estar\" },
  \"back\": { \"text\": \"table\", \"markup\": { \"format\": \"markdown\", \"formatVersion\": 1,
    \"source\": \"| | ser | estar |\\n|---|---|---|\\n| use | identity, origin | state, location |\\n| example | Soy de Kyiv | Estoy en casa |\" } }
}

=== Example 9: Markdown card with media links (R9) ===
Audio files play on the card; the YouTube link opens a player on seconds 42-50.
{
  \"face\": { \"text\": \"¿Qué tal?\" },
  \"back\": { \"text\": \"media\", \"markup\": { \"format\": \"markdown\", \"formatVersion\": 1,
    \"source\": \"**¿Qué tal?**\\n\\n- [Madrid](https://example.org/audio/que-tal-es.mp3)\\n- [Mexico City](https://example.org/audio/que-tal-mx.m4a)\\n\\nIn a film scene: [watch](https://youtu.be/aBcDeFgHiJk?t=42&end=50)\" } }
}

=== Example 10: Markdown card with an uploaded image and a link (R10) ===
upload_media returned the id; the image shows as a chip, the https link is tappable.
{
  \"face\": { \"text\": \"Sagrada Familia\" },
  \"back\": { \"text\": \"image\", \"markup\": { \"format\": \"markdown\", \"formatVersion\": 1,
    \"source\": \"![Sagrada Familia facade](media:3f2b8c1e-9a4d-4e57-8b21-6c0d5e7f1a90)\\n\\nMore: [Sagrada Familia, official site](https://sagradafamilia.org)\" } }
}

=== Author quizzes (the card's own questions) ===
A card can carry `quizzes`: questions you write for it. When a card has an author quiz of one of these three types, the
learner gets it INSTEAD of the automatic quiz of that type (author quiz replaces automatic quiz):
  single_choice  replaces the automatic \"pick the meaning\"
  order          replaces the automatic \"build the phrase\"
  typed_answer   replaces the automatic \"translate and type\"
Four more types are AUTHOR-ONLY: they have no automatic twin, so they never replace anything; they
are added to the card's rotation next to the automatic quizzes (and next to the three above):
  multi_choice   \"select all that apply\"
  true_false     a statement the learner marks true or false
  cloze          fill in the blanks of a text (gaps written in the prompt)
  match          pair up the left and right sides
Any other `type` is rejected (400 QUIZ_INVALID).

Where: `quizzes` is a list on generate_card, generate_cards (per card), generate_catalog_with_cards
(per card) and update_card; get_card and list_cards return it. Send it next to `face` and `back`.
Update (update_card): `quizzes` absent = keep the stored list; [] = remove all; a list = REPLACE the
whole list. So to add one quiz, get_card first and send the existing quizzes back (each with its
`id`, which keeps it) plus the new one without an id. Ids are assigned by the server.

Quiz fields (JSON, camelCase):
  id            UUID      Optional. Send back an existing quiz's id to keep it; omit it for a new quiz.
  type          String    REQUIRED. \"single_choice\" | \"multi_choice\" | \"true_false\" |
                          \"typed_answer\" | \"cloze\" | \"order\" | \"match\".
  formatVersion int       Optional, default 1 (Markdown version of every text field).
  prompt        String    REQUIRED. The question, Markdown, never empty, at most 8 KiB. For true_false
                          it is the statement; for cloze it is the text with its gaps.
  explanation   String    Optional but recommended. Shown after the answer, Markdown, at most 4 KiB.
  options       [{text, correct}]  single_choice ONLY. 2 to 6 options, exactly one `correct: true`,
                          texts distinct, each at most 2 KiB.
  options       [{text, correct}]  multi_choice ONLY (same field). 2 to 6 options, AT LEAST ONE
                          `correct: true` (several allowed), texts distinct, each at most 2 KiB.
  answer        bool      true_false ONLY. REQUIRED: true when the statement in `prompt` is true.
  pairs         [{left, right}]  match ONLY. 2 to 6 pairs, one line each (at most 300 bytes);
                          the lefts are distinct and the rights are distinct.
  (cloze has no gap field: the gaps are in `prompt`, written {{c1::answer}} or
                          {{c1::answer::hint}}; see the cloze rules below. Its extra tiles are `decoys`.)
  answers       String[]  typed_answer ONLY. 1 to 5 accepted answers, one line each, at most 200
                          characters (and 300 bytes) each.
  caseSensitive bool      typed_answer ONLY. Default false.
  items         String[]  order ONLY. 2 to 12 items in the RIGHT order (repeats allowed), one line
                          each, at most 300 bytes.
  decoys        String[]  order AND cloze only. Optional, one line each, distinct. order: at most 4
                          decoys, never equal to an item. cloze: at most 6 decoys, never equal to a gap
                          answer (case-insensitive); they join the level-1 word bank.
  audio         String    Optional, every type: \"face\" or \"back\". Plays that side's audio (what its
                          speaker plays) once when the quiz opens and from a play button. The prompt never
                          shows the face, so with `audio: \"face\"` the learner HEARS it: do not also write
                          the face text in the prompt.
All text is Markdown (no images, no `media:` links); items, decoys, answers and pair sides are
single lines.

Cloze gaps: `{{cN::answer}}` or `{{cN::answer::hint}}` in the prompt, also inside code fences.
N is 1 to 99 (use c1, c2, c3 ...; every gap is asked). The answer is one line of at most 100
characters, no `::` and no `}}`; the hint is optional, one line of at most 60 characters, no `::`.
A gap cannot hold another gap. A prompt needs 1 to 10 gaps. A literal `{{c1::` cannot be written
in a cloze quiz (there is no escape). A malformed gap is a 400 QUIZ_INVALID on quizzes[i].prompt.

Limits per card: at most 10 quizzes and 64 KiB of quizzes in total (a plan may set other limits;
the error names them). A violation is a 400 QUIZ_INVALID whose message starts with the path of the
bad field, e.g. quizzes[1].options. Fix that field and retry; do not retry the same payload.

How the learner sees it (verified in the app):
  - The learner NEVER sees the card face or back during an author quiz: only the prompt (with its
    options, tiles or fields), then the explanation and a \"Show card\" button after answering. So every
    prompt is self-contained: never \"this phrase/line/word\", \"above\", \"the card\". Put the material in the
    prompt, or use `audio`.
  - Levels 1 to 3 get harder as the card matures. single_choice: level 1 with more than 3 options shows the
    right one + 2 random wrong ones (write 4 to 6 options, ALL plausible); higher levels show all.
    cloze: level 1 = word bank (the gap answers + `decoys`, shuffled tiles); level 2 = typed, the answer's
    first letters shown; level 3 = typed. A cloze hint is shown inside the gap's box. order: shuffled tiles
    dragged into place (level 1 pre-places the first item; decoys join at level 3). match: lefts in your
    order, rights shuffled. multi_choice: checkboxes. true_false: True/False buttons. typed_answer: a text
    field. Options are always shuffled: the right one is never \"first\".
  - With `audio` a play button sits in the prompt and the side plays once when the quiz opens.

Which quiz for which goal (a card's quizzes should cover different facts):
  | Card teaches                          | Use                                                        |
  | decisions, scenarios (sales, triage)  | single_choice, 4 to 6 plausible options; multi_choice \"spot all valid/wrong\" |
  | procedures, workflows, code           | order with decoys from wrong steps; match                   |
  | terms, concepts                       | match, typed_answer, multi_choice                           |
  | exact phrases, syntax                 | typed_answer, order of tokens, cloze WITH 3 to 4 same-category decoys |
  | listening, reacting (language, calls) | any type with `audio: \"face\"`, face text NOT in the prompt |
  true_false only for one real misconception (a false statement a learner believes).

Rubric: write a quiz ONLY if it passes R1 to R6. Zero author quizzes is fine: a short language card is
often covered by the automatic quizzes.
Before saving call check_quizzes; preview_quizzes shows saved quizzes; the review_quizzes prompt runs a full review.
  R1 What does it test? One thing from this card. Pointless: delete.
  R2 Answerable without knowing the card (common sense, odd one out, longest option, grammar, word bank)?
     Guessable: rewrite.
  R3 Is every wrong option a real learner mistake, same length and tone? Weak distractors: rewrite.
  R4 Does it add something the automatic quizzes and the card's other quizzes do not? Duplicate: delete or merge.
  R5 Exactly one right answer (multi_choice: exactly the marked ones)? Ambiguous: fix.
  R6 Self-contained (the face is hidden) and still matching the card's face and back? Broken or stale: rewrite.

Anti-patterns:
  - A deictic prompt (\"this line\", \"above\", \"the card\"): the learner has nothing to look at.
  - A cloze without decoys, or whose gaps differ in part of speech: the word bank solves itself by grammar.
  - A hint that names or narrows to the answer (it sits inside the gap, next to the bank).
  - Distractors that differ in length, tone or register from the right answer; jokes, absurd options.
  - Repeating what an automatic quiz (meaning, build the phrase, translate and type) or another quiz asks.
  - A prompt that mentions decoys or their count (\"discard the 3 extras\"): order decoys appear only at
    level 3 and cloze decoys only in the level-1 word bank, so on the other levels the prompt is wrong.
  - On a non-language deck (front and back in the same language), an order quiz that cuts one sentence
    of the face into chunks: it tests word order, not the steps. Order real steps or ideas. Never put
    `audio: \"face\"` on an order quiz whose items are the spoken sentence: listening solves it.

Writing rules:
  1. Wrong options use the same language, register, length (within 25 %) and punctuation as the right
     answer. Never a sentence about something else.
  2. A wrong option changes ONE thing a learner of this card must know: a content word (hermano ->
     hermana), the verb, the person or number, a negation, a false friend.
  3. NEVER a correct answer. A tense swap the other language cannot tell apart is a correct
     translation, not a distractor: Ukrainian \"написав\" covers \"ha escrito\", \"escribió\" and
     \"había escrito\"; in a typed_answer it goes into `answers`. Synonyms and paraphrases of the right
     answer are correct answers too.
  4. Decoys (order, cloze) are words a learner confuses with the real ones (\"escribido\", \"hermana\",
     \"leído\"), same category as the answers, never a word of the face. No \"all of the above\", no jokes,
     no notes in parentheses.
  5. order: exactly ONE valid order, because the learner is graded against `items` as written. If two
     items can swap and still be right, make one depend on the other, merge them or drop one. The prompt
     states the criterion (\"so it compiles and prints `3`\", \"from first to last\"). Decoys must be wrong
     in every position. Never mention decoys in the prompt.
  6. When a card's face or back changes, rewrite its quizzes in the same update_card call: they copy the sides.
  7. Prompt = a short instruction, then the material on its own line in **bold**, so the learner tells
     the task from the content: \"Що означає це речення?\\n\\n**Mi hermano ha escrito...**\". Write the
     instruction and the `explanation` in the learner's language (the catalog's back language, e.g.
     Ukrainian for a Spanish-Ukrainian deck), never in English unless the back language is English.
  8. Always an `explanation`; code in fenced blocks (language-tagged); typed answers short; blank the word
     that carries the meaning in a cloze (1 to 3 gaps).
Knowledge cards (facts, concepts, code): only the facts worth testing, at most 4, one fact each.
Short language cards: the automatic quizzes already cover meaning, phrase building and typing; add a quiz
only when it is harder or different (a listening quiz, a cloze with decoys, a match).

Author-only quiz examples (knowledge card about Rust threads):
[
  { \"type\": \"multi_choice\",
    \"prompt\": \"Select all that apply: which types let two threads share a counter?\\n\\n**Share a counter between threads**\",
    \"options\": [
      { \"text\": \"`Arc<Mutex<i32>>`\", \"correct\": true },
      { \"text\": \"`Arc<AtomicI32>`\", \"correct\": true },
      { \"text\": \"`Rc<RefCell<i32>>`\", \"correct\": false },
      { \"text\": \"`&mut i32` moved into both closures\", \"correct\": false } ],
    \"explanation\": \"`Rc` and `RefCell` are not thread-safe.\" },
  { \"type\": \"true_false\",
    \"prompt\": \"True or false?\\n\\n**When `main` returns, spawned threads keep running until they finish.**\",
    \"answer\": false,
    \"explanation\": \"The process ends with `main`, killing the spawned threads.\" },
  { \"type\": \"cloze\",
    \"prompt\": \"Fill in the blanks:\\n\\n```rust\\nlet h = thread::{{c1::spawn}}(|| work());\\nh.{{c2::join::waits}}().unwrap();\\n```\",
    \"decoys\": [\"scope\", \"detach\", \"park\"],
    \"explanation\": \"`join` blocks until the thread ends.\" },
  { \"type\": \"match\",
    \"prompt\": \"Match each type with its job:\",
    \"pairs\": [
      { \"left\": \"`Mutex`\", \"right\": \"one thread at a time\" },
      { \"left\": \"`Arc`\", \"right\": \"shared ownership across threads\" },
      { \"left\": \"`mpsc`\", \"right\": \"message passing\" } ] }
]

Listening quiz (face \"Could you send me the invoice by Friday?\", the learner hears it, the face text is NOT in the prompt):
{ \"type\": \"single_choice\", \"audio\": \"face\",
  \"prompt\": \"Клієнт щойно це сказав. Найкраща відповідь?\",
  \"options\": [
    { \"text\": \"Sure, I'll send it before Friday.\", \"correct\": true },
    { \"text\": \"Sure, I'll send it after Friday.\", \"correct\": false },
    { \"text\": \"Sorry, I don't have an invoice for you.\", \"correct\": false },
    { \"text\": \"Sure, you can send it to me by Friday.\", \"correct\": false } ] }

Author quizzes for the card of Example 3's kind (face \"Mi hermano ha escrito un correo muy largo
para explicarlo todo.\", back \"Мій брат написав дуже довгий лист, щоб усе пояснити.\"):
[
  { \"type\": \"single_choice\",
    \"prompt\": \"Що означає це речення?\\n\\n**Mi hermano ha escrito un correo muy largo para explicarlo todo.**\",
    \"options\": [
      { \"text\": \"Мій брат написав дуже довгий лист, щоб усе пояснити.\", \"correct\": true },
      { \"text\": \"Моя сестра написала дуже довгий лист, щоб усе пояснити.\", \"correct\": false },
      { \"text\": \"Мій брат прочитав дуже довгий лист, щоб усе пояснити.\", \"correct\": false },
      { \"text\": \"Мій брат написав дуже короткий лист, щоб нічого не пояснювати.\", \"correct\": false } ],
    \"explanation\": \"*ha escrito* = написав: pretérito perfecto від *escribir*, дієприкметник неправильний.\" },
  { \"type\": \"order\",
    \"prompt\": \"Складіть речення іспанською:\\n\\n**Мій брат написав дуже довгий лист, щоб усе пояснити.**\",
    \"items\": [\"Mi\", \"hermano\", \"ha\", \"escrito\", \"un\", \"correo\", \"muy\", \"largo\", \"para\", \"explicarlo\", \"todo\"],
    \"decoys\": [\"escribido\", \"hermana\", \"corto\", \"leído\"] },
  { \"type\": \"typed_answer\",
    \"prompt\": \"Перекладіть іспанською:\\n\\n**Мій брат написав дуже довгий лист, щоб усе пояснити.**\",
    \"answers\": [\"Mi hermano ha escrito un correo muy largo para explicarlo todo.\",
                \"Mi hermano escribió un correo muy largo para explicarlo todo.\"] }
]\
";

// ── Resource list ─────────────────────────────────────────────────────────────

fn make_resource(uri: &str, name: &str, description: &str, mime_type: &str) -> Resource {
    Resource::new(uri, name)
        .with_description(description)
        .with_mime_type(mime_type)
}

pub fn list_all() -> ListResourcesResult {
    ListResourcesResult::with_all_items(vec![
        make_resource(
            URI_CARD_SCHEMA,
            "Card Schema & Examples",
            "CardContent JSON schema with validation rules (richText R1-R5, Markdown markup R6-R10 \
             and its error codes) and 10 annotated examples (simple, rich-text styled, \
             language-learning with dictionary, user-supplied audio, YouTube clip, Markdown \
             code/list/table/media/image) and the author `quizzes` (single_choice, multi_choice, \
             true_false, typed_answer, cloze, order, match: shapes, limits, how to write hard options). \
             Read this before creating cards to avoid richText validation failures.",
            "text/plain",
        ),
        make_resource(
            URI_CATALOGS,
            "My Catalogs",
            "All flashcard catalogs (id, name, card_count).",
            "application/json",
        ),
        make_resource(
            URI_DUE,
            "Due Cards",
            "Cards due for review today (card_id, face_text).",
            "application/json",
        ),
        make_resource(
            URI_STATS,
            "Learning Stats",
            "Spaced-repetition stats: due_count and total_count.",
            "application/json",
        ),
        make_resource(
            URI_LEARNING_PATHS,
            "Learning Paths",
            "All learning paths (id, name).",
            "application/json",
        ),
        make_resource(
            URI_SUBSCRIPTION,
            "Subscription",
            "Your userId, plan and features, and every limit with used / remaining and when it resets \
             (same view as the get_subscription_usage tool).",
            "application/json",
        ),
        make_resource(
            URI_CATALOG_FILTERS,
            "Catalog Filter Options",
            "Allowed values for catalog front_languages, back_languages, topics and levels, plus the \
             per-catalog and search limits. Static: no counts (call get_catalog_filter_options for \
             live counts).",
            "application/json",
        ),
    ])
}

// ── Read dispatch ─────────────────────────────────────────────────────────────

pub async fn read(
    client: &EngramoClient,
    params: ReadResourceRequestParams,
) -> Result<ReadResourceResult, rmcp::model::ErrorData> {
    match params.uri.as_str() {
        URI_CARD_SCHEMA => Ok(read_card_schema()),
        URI_CATALOGS => fetch_as_result(read_catalogs(client).await, params.uri),
        URI_DUE => fetch_as_result(read_due(client).await, params.uri),
        URI_STATS => fetch_as_result(read_stats(client).await, params.uri),
        URI_LEARNING_PATHS => fetch_as_result(read_learning_paths(client).await, params.uri),
        URI_SUBSCRIPTION => fetch_as_result(read_subscription(client).await, params.uri),
        URI_CATALOG_FILTERS => fetch_as_result(read_catalog_filters(client).await, params.uri),
        other => Err(rmcp::model::ErrorData::invalid_params(
            format!("Unknown resource URI: {other}"),
            None,
        )),
    }
}

fn fetch_as_result(
    result: Result<String, ApiError>,
    uri: String,
) -> Result<ReadResourceResult, rmcp::model::ErrorData> {
    let text = result.map_err(|e| rmcp::model::ErrorData::internal_error(e.to_string(), None))?;
    Ok(ReadResourceResult::new(vec![ResourceContents::text(
        text, uri,
    )]))
}

// ── Per-resource fetchers ─────────────────────────────────────────────────────

/// Page cap so a misbehaving upstream that keeps returning a cursor can't loop forever.
const RESOURCE_MAX_PAGES: usize = 20;
/// Hard cap on items one resource read aggregates (20 pages x 50 is the honest maximum). The
/// upstream's per-page limit isn't enforced on our side, so this bounds memory too.
const RESOURCE_MAX_ITEMS: usize = RESOURCE_MAX_PAGES * MAX_PAGE_LIMIT as usize;
/// Overall deadline for one paginated resource read; the page cap bounds iterations, not time.
const RESOURCE_READ_DEADLINE: Duration = Duration::from_secs(60);

/// Follows `nextCursor` until the data ends, aggregating every page into `S` summaries.
/// Stops (and logs a warning) when the page cap, the item cap or a non-advancing cursor is
/// hit, and fails the whole read if the overall deadline passes or any page errors — a later
/// page's error must not be papered over by returning a partial result as if complete.
async fn collect_pages<D, S, F, Fut>(fetch: F) -> Result<Vec<S>, ApiError>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<PagedResponse<D>, ApiError>>,
    S: From<D>,
{
    with_read_deadline(collect_pages_capped(
        RESOURCE_MAX_ITEMS,
        RESOURCE_MAX_PAGES,
        fetch,
    ))
    .await?
    .map(|(out, _)| out)
}

/// Applies [`RESOURCE_READ_DEADLINE`] to a paginated read.
async fn with_read_deadline<T>(fut: impl std::future::Future<Output = T>) -> Result<T, ApiError> {
    tokio::time::timeout(RESOURCE_READ_DEADLINE, fut)
        .await
        .map_err(|_| {
            tracing::error!(
                deadline_secs = RESOURCE_READ_DEADLINE.as_secs(),
                "resource read deadline exceeded"
            );
            ApiError::Timeout("resource read; use the list tools with a cursor instead")
        })
}

/// [`collect_pages`] without its own deadline, bounded by the caller's remaining `max_items`
/// and `max_pages`. Returns the items and the number of pages fetched.
async fn collect_pages_capped<D, S, F, Fut>(
    max_items: usize,
    max_pages: usize,
    mut fetch: F,
) -> Result<(Vec<S>, usize), ApiError>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<PagedResponse<D>, ApiError>>,
    S: From<D>,
{
    let mut out: Vec<S> = Vec::new();
    let mut cursor: Option<String> = None;
    for pages in 1..=max_pages {
        let resp = fetch(cursor.clone()).await?;
        let room = max_items.saturating_sub(out.len());
        let over_item_cap = resp.data.len() > room;
        out.extend(resp.data.into_iter().take(room).map(S::from));
        if over_item_cap || out.len() >= max_items {
            if resp.cursor.is_some() || over_item_cap {
                tracing::warn!(max_items, "resource item cap reached; result truncated");
            }
            return Ok((out, pages));
        }
        let Some(next) = resp.cursor else {
            return Ok((out, pages));
        };
        if cursor.as_deref() == Some(next.as_str()) {
            tracing::warn!("upstream returned a non-advancing cursor; result truncated");
            return Ok((out, pages));
        }
        cursor = Some(next);
    }
    tracing::warn!(
        max_pages,
        "resource pagination cap reached; result truncated"
    );
    Ok((out, max_pages))
}

async fn read_catalogs(client: &EngramoClient) -> Result<String, ApiError> {
    // Own + shared only: an unfiltered listing also returns every public catalog, whose
    // names are other users' text and don't belong in "my catalogs". One deadline, item
    // budget and page budget cover both passes.
    let summaries = with_read_deadline(async {
        let mut summaries: Vec<CatalogSummary> = Vec::new();
        let mut pages_left = RESOURCE_MAX_PAGES;
        for filter in [CatalogFilter::Own, CatalogFilter::Shared] {
            let room = RESOURCE_MAX_ITEMS.saturating_sub(summaries.len());
            if room == 0 || pages_left == 0 {
                tracing::warn!(
                    ?filter,
                    "resource budget exhausted; remaining catalog filters skipped"
                );
                break;
            }
            let (items, used) = collect_pages_capped(room, pages_left, |c| async move {
                client
                    .list_catalogs_filtered(Some(MAX_PAGE_LIMIT), c.as_deref(), false, Some(filter))
                    .await
            })
            .await?;
            summaries.extend(items);
            pages_left = pages_left.saturating_sub(used);
        }
        Ok::<_, ApiError>(summaries)
    })
    .await??;
    Ok(serde_json::to_string(&summaries).unwrap_or_default())
}

async fn read_due(client: &EngramoClient) -> Result<String, ApiError> {
    let resp = client.get_due_cards(Some(MAX_PAGE_LIMIT), None).await?;
    let summaries: Vec<DueCardSummary> = resp.data.into_iter().map(Into::into).collect();
    Ok(serde_json::to_string(&summaries).unwrap_or_default())
}

async fn read_stats(client: &EngramoClient) -> Result<String, ApiError> {
    let (due, total) =
        tokio::try_join!(client.learning_cards_count(), client.learning_cards_total())?;
    let stats = LearningStats {
        due_count: due,
        total_count: total,
    };
    Ok(serde_json::to_string(&stats).unwrap_or_default())
}

async fn read_learning_paths(client: &EngramoClient) -> Result<String, ApiError> {
    let summaries: Vec<LearningPathSummary> = collect_pages(|c| async move {
        client
            .list_learning_paths(Some(MAX_PAGE_LIMIT), c.as_deref())
            .await
    })
    .await?;
    Ok(serde_json::to_string(&summaries).unwrap_or_default())
}

async fn read_subscription(client: &EngramoClient) -> Result<String, ApiError> {
    let view = crate::subscription::subscription_usage(client).await?;
    Ok(serde_json::to_string(&view).unwrap_or_default())
}

async fn read_catalog_filters(client: &EngramoClient) -> Result<String, ApiError> {
    let schema = client.get_catalog_filter_schema().await?;
    let view = crate::catalog_filters::filter_options_view(schema);
    Ok(serde_json::to_string(&view).unwrap_or_default())
}

fn read_card_schema() -> ReadResourceResult {
    ReadResourceResult::new(vec![ResourceContents::text(
        CARD_SCHEMA_DOC,
        URI_CARD_SCHEMA,
    )])
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn test_collect_pages_deadline_returns_timeout() {
        let result: Result<Vec<CatalogSummary>, ApiError> = collect_pages(|_c| async {
            std::future::pending::<Result<PagedResponse<crate::dto::CatalogDto>, ApiError>>().await
        })
        .await;
        match result {
            Err(ApiError::Timeout(msg)) => assert!(msg.contains("resource read"), "{msg}"),
            other => panic!("expected Timeout, got {other:?}"),
        }
    }

    #[test]
    fn test_list_all_returns_seven_resources() {
        let result = list_all();
        assert_eq!(result.resources.len(), 7);
        assert!(
            result
                .resources
                .iter()
                .any(|r| r.uri == URI_CATALOG_FILTERS)
        );
        let uris: Vec<&str> = result.resources.iter().map(|r| r.uri.as_str()).collect();
        assert!(uris.contains(&URI_CARD_SCHEMA));
        assert!(uris.contains(&URI_CATALOGS));
        assert!(uris.contains(&URI_DUE));
        assert!(uris.contains(&URI_STATS));
        assert!(uris.contains(&URI_LEARNING_PATHS));
        assert!(uris.contains(&URI_SUBSCRIPTION));
    }

    #[test]
    fn test_list_all_data_resources_have_json_mime_type() {
        let result = list_all();
        for r in &result.resources {
            let expected = if r.uri == URI_CARD_SCHEMA {
                "text/plain"
            } else {
                "application/json"
            };
            assert_eq!(
                r.mime_type.as_deref(),
                Some(expected),
                "resource {} has wrong mime type",
                r.uri
            );
        }
    }

    #[test]
    fn test_card_schema_documents_youtube_clip() {
        for needle in [
            "youtube",
            "videoId",
            "startMs",
            "endMs",
            "youtubeStatus",
            "RESPONSE-ONLY",
            "never invent",
            "500 <= endMs - startMs <= 30000",
        ] {
            assert!(CARD_SCHEMA_DOC.contains(needle), "missing {needle}");
        }
    }

    #[tokio::test]
    async fn test_read_card_schema_contains_examples() {
        let client = EngramoClient::new("http://localhost:9999", "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CARD_SCHEMA))
            .await
            .unwrap();
        assert_eq!(result.contents.len(), 1);
        if let ResourceContents::TextResourceContents { text, .. } = &result.contents[0] {
            assert!(text.contains("richText"), "{text}");
            assert!(text.contains("dictionary"), "{text}");
            assert!(text.contains("#27AE60"), "{text}");
            assert!(text.contains("R4"), "{text}");
            assert!(text.contains("upload_media"), "{text}");
            assert!(text.contains("visualId"), "{text}");
            assert!(!text.contains("audio_id"), "{text}");
            assert!(!text.contains("rich_text"), "{text}");
            assert!(!text.contains("generate_card_audio"), "{text}");
            assert!(!text.contains("prompt-examples"), "{text}");
        } else {
            panic!("expected text resource contents");
        }
    }

    #[tokio::test]
    async fn test_read_card_schema_documents_update_patch_semantics() {
        let client = EngramoClient::new("http://localhost:9999", "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CARD_SCHEMA))
            .await
            .unwrap();
        if let ResourceContents::TextResourceContents { text, .. } = &result.contents[0] {
            assert!(text.contains("update_card"), "{text}");
            assert!(text.contains("Omitted keys keep"), "{text}");
            assert!(text.contains("`null` clears"), "{text}");
            assert!(
                text.contains("visualId and visualType must be set together"),
                "{text}"
            );
        } else {
            panic!("expected text resource contents");
        }
    }

    #[tokio::test]
    async fn test_read_card_schema_documents_markup_rules_and_examples() {
        let client = EngramoClient::new("http://localhost:9999", "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CARD_SCHEMA))
            .await
            .unwrap();
        let ResourceContents::TextResourceContents { text, .. } = &result.contents[0] else {
            panic!("expected text resource contents");
        };
        // Envelope.
        assert!(text.contains("\"formatVersion\": 1"), "{text}");
        assert!(text.contains("ONLY \"markdown\""), "{text}");
        // R6-R10.
        assert!(text.contains("R6. ALWAYS tag code fences"), "{text}");
        assert!(
            text.contains("R7. NEVER send `richText` together with `markup`"),
            "{text}"
        );
        assert!(text.contains("ALWAYS send `text` too"), "{text}");
        assert!(text.contains("R8. No HTML"), "{text}");
        assert!(text.contains("R10. Images"), "{text}");
        assert!(text.contains("![short alt](media:<id>)"), "{text}");
        assert!(text.contains("tappable"), "{text}");
        assert!(!text.contains("not tappable"), "{text}");
        assert!(text.contains("R9. Media links"), "{text}");
        assert!(text.contains("end="), "{text}");
        // HTML allow-list and fence languages.
        for t in [
            "<b>",
            "<sup>",
            "<br>",
            "typescript (ts, tsx)",
            "python (py)",
        ] {
            assert!(text.contains(t), "{t} missing: {text}");
        }
        // Error codes.
        for code in [
            "UNSUPPORTED_FORMAT",
            "CONTENT_FORMAT_CONFLICT",
            "MARKUP_TOO_LARGE",
            "MARKUP_TOO_COMPLEX",
            "MARKUP_TOO_MANY_MEDIA",
            "MARKUP_URL_TOO_LONG",
            "MARKUP_UNSAFE_URL",
            "MARKUP_MEDIA_NOT_FOUND",
            "MARKUP_MEDIA_NOT_IMAGE",
        ] {
            assert!(text.contains(code), "{code} missing: {text}");
        }
        // Five markup examples: code, list, table, media, image.
        for n in 6..=10 {
            assert!(
                text.contains(&format!("=== Example {n}: Markdown")),
                "{n}: {text}"
            );
        }
        assert!(text.contains("```python"), "{text}");
        assert!(text.contains("|---|---|---|"), "{text}");
        assert!(text.contains("https://youtu.be/"), "{text}");
        assert!(
            text.contains("](media:3f2b8c1e-9a4d-4e57-8b21-6c0d5e7f1a90)"),
            "{text}"
        );
        assert!(!text.contains("rich_text"), "{text}");
    }

    #[test]
    fn test_card_schema_description_matches_doc_example_count_and_rules() {
        let result = list_all();
        let r = result
            .resources
            .iter()
            .find(|r| r.uri == URI_CARD_SCHEMA)
            .unwrap();
        let desc = r.description.as_deref().unwrap_or("");
        let n = CARD_SCHEMA_DOC.matches("=== Example ").count();
        assert!(
            desc.contains(&format!("{n} annotated examples")),
            "{n} examples vs: {desc}"
        );
        assert!(desc.contains("R6-R10"), "{desc}");
        assert!(
            CARD_SCHEMA_DOC.contains("R10. "),
            "doc must define the last rule named in the description"
        );
        assert!(
            !CARD_SCHEMA_DOC.contains("R11. "),
            "description rule range is stale"
        );
    }

    #[tokio::test]
    async fn test_read_card_schema_lists_all_span_style_fields() {
        let client = EngramoClient::new("http://localhost:9999", "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CARD_SCHEMA))
            .await
            .unwrap();
        if let ResourceContents::TextResourceContents { text, .. } = &result.contents[0] {
            for f in [
                "bold",
                "italic",
                "underline",
                "strikethrough",
                "superscript",
                "subscript",
                "fontSize",
                "fontColor",
                "fontFamily",
            ] {
                assert!(text.contains(f), "{f} missing from card-schema doc: {text}");
            }
            // Nested-`style` guidance (issue #37): styling shown nested under `style`, not flat.
            assert!(text.contains("\"style\": { \"fontColor\""), "{text}");
        } else {
            panic!("expected text resource contents");
        }
    }

    const FILTER_SCHEMA_JSON: &str = r#"{"schemaVersion":2,
        "languages":[{"key":"en","label":"English"},{"key":"es","label":"Spanish"}],
        "subjects":[{"key":"medicine","label":"Medicine"}],
        "levels":[{"key":"A1","label":"A1","bucket":"beginner"}],
        "buckets":[{"key":"beginner","label":"Beginner","levels":["A1","A2"]}],
        "limits":{"speak":2,"learn":3,"tagsPerCatalog":20,"searchSpeak":2,"searchLearn":8}}"#;

    #[tokio::test]
    async fn test_read_catalog_filters_returns_static_view_without_counts() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/catalogs/facets/schema"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(FILTER_SCHEMA_JSON, "application/json"),
            )
            .expect(1)
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CATALOG_FILTERS))
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_str(resource_text(&result)).unwrap();
        assert_eq!(v["topics"][0]["key"], "medicine");
        assert!(v["topics"][0].get("count").is_none(), "{v}");
        assert!(v.get("facets").is_none(), "{v}");
        assert_eq!(v["languages"]["es"], "Spanish");
        assert_eq!(v["no_language_code"], "zxx");
        assert_eq!(
            v["level_groups"]["beginner"],
            serde_json::json!(["A1", "A2"])
        );
    }

    #[tokio::test]
    async fn test_read_catalog_filters_api_error_returns_internal_error() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/catalogs/facets/schema"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let err = read(&client, ReadResourceRequestParams::new(URI_CATALOG_FILTERS))
            .await
            .unwrap_err();
        assert_eq!(err.code, rmcp::model::ErrorCode::INTERNAL_ERROR);
    }

    #[tokio::test]
    async fn test_read_unknown_uri_returns_invalid_params() {
        let client = EngramoClient::new("http://localhost:9999", "tok");
        let params = ReadResourceRequestParams::new("engramo://unknown");
        let err = read(&client, params).await.unwrap_err();
        assert_eq!(err.code, rmcp::model::ErrorCode::INVALID_PARAMS);
    }

    #[tokio::test]
    async fn test_read_catalogs_does_not_filter_by_speaking_only() {
        use serde_json::json;
        use wiremock::matchers::{method, path, query_param_is_missing};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/catalogs"))
            .and(query_param_is_missing("speakingOnly"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"id": "00000000-0000-0000-0000-000000000001", "name": "Rust", "version": 1}],
                "nextCursor": null
            })))
            .expect(2)
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CATALOGS))
            .await
            .unwrap();
        if let ResourceContents::TextResourceContents { text, .. } = &result.contents[0] {
            assert!(text.contains("Rust"), "{text}");
        } else {
            panic!("expected text resource contents");
        }
    }

    #[tokio::test]
    async fn test_read_catalogs_requests_only_own_and_shared() {
        use serde_json::json;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/catalogs"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [], "nextCursor": null
            })))
            .mount(&server)
            .await;
        let client = EngramoClient::new(server.uri(), "tok");
        read(&client, ReadResourceRequestParams::new(URI_CATALOGS))
            .await
            .unwrap();
        let mut filters: Vec<String> = server
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .filter_map(|r| {
                r.url
                    .query_pairs()
                    .find(|(k, _)| k == "filter")
                    .map(|(_, v)| v.into_owned())
            })
            .collect();
        filters.sort();
        assert_eq!(filters, ["own", "shared"]);
    }

    #[tokio::test]
    async fn test_read_catalogs_ok() {
        use serde_json::json;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/catalogs"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"id": "00000000-0000-0000-0000-000000000001", "name": "Rust", "version": 1, "card_count": 5}],
                "nextCursor": null
            })))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CATALOGS))
            .await
            .unwrap();
        assert_eq!(result.contents.len(), 1);
        if let ResourceContents::TextResourceContents { text, .. } = &result.contents[0] {
            assert!(text.contains("Rust"), "{text}");
        } else {
            panic!("expected text resource contents");
        }
    }

    #[tokio::test]
    async fn test_read_stats_ok() {
        use serde_json::json;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/learning/cards/count"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!(7)))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/learning/cards/total"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!(42)))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_STATS))
            .await
            .unwrap();
        if let ResourceContents::TextResourceContents { text, .. } = &result.contents[0] {
            assert!(text.contains("7"), "{text}");
            assert!(text.contains("42"), "{text}");
        } else {
            panic!("expected text resource contents");
        }
    }

    #[tokio::test]
    async fn test_read_due_api_error_returns_internal_error() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/learning/cards"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let err = read(&client, ReadResourceRequestParams::new(URI_DUE))
            .await
            .unwrap_err();
        assert_eq!(err.code, rmcp::model::ErrorCode::INTERNAL_ERROR);
    }

    fn resource_text(result: &ReadResourceResult) -> &str {
        match &result.contents[0] {
            ResourceContents::TextResourceContents { text, .. } => text.as_str(),
            _ => panic!("expected text resource contents"),
        }
    }

    #[tokio::test]
    async fn test_read_catalogs_follows_cursor_across_pages() {
        use serde_json::json;
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/catalogs"))
            .and(query_param("limit", "50"))
            .and(query_param("cursor", "c1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"id": "00000000-0000-0000-0000-000000000002", "name": "SecondPage", "version": 1}],
                "nextCursor": null
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/catalogs"))
            .and(query_param("limit", "50"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"id": "00000000-0000-0000-0000-000000000001", "name": "FirstPage", "version": 1}],
                "nextCursor": "c1"
            })))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CATALOGS))
            .await
            .unwrap();
        let text = resource_text(&result);
        assert!(text.contains("FirstPage"), "{text}");
        assert!(text.contains("SecondPage"), "{text}");
    }

    /// Responds with an empty page and a fresh cursor every time (`c0`, `c1`, ...), i.e. an
    /// upstream that never ends but whose cursor does advance.
    struct EndlessPages(std::sync::atomic::AtomicUsize);

    impl wiremock::Respond for EndlessPages {
        fn respond(&self, _: &wiremock::Request) -> wiremock::ResponseTemplate {
            let n = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [], "nextCursor": format!("c{n}")
            }))
        }
    }

    #[tokio::test]
    async fn test_read_catalogs_stops_at_page_cap_when_cursor_never_ends() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/catalogs"))
            .respond_with(EndlessPages(Default::default()))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CATALOGS))
            .await
            .unwrap();
        assert_eq!(resource_text(&result), "[]");
        let requests = server.received_requests().await.unwrap_or_default();
        // The page budget is shared: `own` exhausts it, so `shared` is never requested.
        assert_eq!(requests.len(), RESOURCE_MAX_PAGES);
    }

    #[tokio::test]
    async fn test_read_catalogs_stops_when_cursor_does_not_advance() {
        use serde_json::json;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/catalogs"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [], "nextCursor": "again"
            })))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CATALOGS))
            .await
            .unwrap();
        assert_eq!(resource_text(&result), "[]");
        // Per filter (own, shared): page 1 (no cursor) yields "again"; page 2 sends it and gets
        // "again" back -> stop.
        let requests = server.received_requests().await.unwrap_or_default();
        assert_eq!(requests.len(), 4);
    }

    #[tokio::test]
    async fn test_read_catalogs_caps_total_items() {
        use serde_json::json;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        let data: Vec<_> = (0..RESOURCE_MAX_ITEMS + 1)
            .map(|i| {
                json!({
                    "id": format!("00000000-0000-0000-0000-{i:012}"),
                    "name": format!("Cat{i}"),
                    "version": 1
                })
            })
            .collect();
        Mock::given(method("GET"))
            .and(path("/catalogs"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": data, "nextCursor": "more"
            })))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_CATALOGS))
            .await
            .unwrap();
        let items: Vec<serde_json::Value> = serde_json::from_str(resource_text(&result)).unwrap();
        assert_eq!(items.len(), RESOURCE_MAX_ITEMS);
        let requests = server.received_requests().await.unwrap_or_default();
        assert_eq!(requests.len(), 1, "must stop once the item cap is reached");
    }

    #[tokio::test]
    async fn test_read_catalogs_error_on_second_page_returns_internal_error() {
        use serde_json::json;
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/catalogs"))
            .and(query_param("cursor", "c1"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/catalogs"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"id": "00000000-0000-0000-0000-000000000001", "name": "FirstPage", "version": 1}],
                "nextCursor": "c1"
            })))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let err = read(&client, ReadResourceRequestParams::new(URI_CATALOGS))
            .await
            .unwrap_err();
        assert_eq!(err.code, rmcp::model::ErrorCode::INTERNAL_ERROR);
    }

    #[tokio::test]
    async fn test_read_learning_paths_follows_cursor_across_pages() {
        use serde_json::json;
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/learning-paths"))
            .and(query_param("limit", "50"))
            .and(query_param("cursor", "c1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"id": "00000000-0000-0000-0000-000000000002", "name": "SecondPath", "version": 1}],
                "nextCursor": null
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/learning-paths"))
            .and(query_param("limit", "50"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"id": "00000000-0000-0000-0000-000000000001", "name": "FirstPath", "version": 1}],
                "nextCursor": "c1"
            })))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_LEARNING_PATHS))
            .await
            .unwrap();
        let text = resource_text(&result);
        assert!(text.contains("FirstPath"), "{text}");
        assert!(text.contains("SecondPath"), "{text}");
        let requests = server.received_requests().await.unwrap_or_default();
        assert_eq!(requests.len(), 2);
    }

    #[tokio::test]
    async fn test_read_learning_paths_stops_at_page_cap() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/learning-paths"))
            .respond_with(EndlessPages(Default::default()))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_LEARNING_PATHS))
            .await
            .unwrap();
        assert_eq!(resource_text(&result), "[]");
        let requests = server.received_requests().await.unwrap_or_default();
        assert_eq!(requests.len(), RESOURCE_MAX_PAGES);
    }

    #[tokio::test]
    async fn test_read_due_ok_with_real_wire_shape() {
        use serde_json::json;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/learning/cards"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{
                    "id": "00000000-0000-0000-0000-000000000001",
                    "face": {"text": "Q"},
                    "back": {"text": "A"},
                    "nextReview": "2026-09-26T00:00:00Z"
                }],
                "nextCursor": null,
                "total": 1
            })))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_DUE))
            .await
            .unwrap();
        let text = resource_text(&result);
        assert!(text.contains("\"face_text\":\"Q\""), "{text}");
        assert!(
            text.contains("00000000-0000-0000-0000-000000000001"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn test_read_due_decode_error_returns_internal_error_with_field_name() {
        use serde_json::json;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/learning/cards"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [],
                "nextCursor": null
            })))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let err = read(&client, ReadResourceRequestParams::new(URI_DUE))
            .await
            .unwrap_err();
        assert_eq!(err.code, rmcp::model::ErrorCode::INTERNAL_ERROR);
        assert!(err.message.contains("total"), "{}", err.message);
    }

    #[tokio::test]
    async fn test_read_learning_paths_ok() {
        use serde_json::json;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/learning-paths"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"id": "00000000-0000-0000-0000-000000000001", "name": "Path 1", "version": 1}],
                "nextCursor": null
            })))
            .mount(&server)
            .await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_LEARNING_PATHS))
            .await
            .unwrap();
        assert_eq!(result.contents.len(), 1);
        let text = resource_text(&result);
        assert!(text.contains("Path 1"), "{text}");
    }

    #[tokio::test]
    async fn test_read_subscription_ok() {
        let server = wiremock::MockServer::start().await;
        crate::subscription::fixtures::mount_account(&server).await;

        let client = EngramoClient::new(server.uri(), "tok");
        let result = read(&client, ReadResourceRequestParams::new(URI_SUBSCRIPTION))
            .await
            .unwrap();
        assert_eq!(result.contents.len(), 1);
        let v: serde_json::Value = serde_json::from_str(resource_text(&result)).unwrap();
        // Same normalized view as the get_subscription_usage tool.
        let tool = crate::subscription::subscription_usage(&client)
            .await
            .unwrap();
        assert_eq!(v, serde_json::to_value(tool).unwrap());
        assert_eq!(v["userId"], crate::subscription::fixtures::USER_ID);
        assert_eq!(v["plan"]["id"], "free");
    }

    #[tokio::test]
    async fn test_read_subscription_api_error_returns_internal_error() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/me/subscription"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        crate::subscription::fixtures::mount_account(&server).await;
        let client = EngramoClient::new(server.uri(), "tok");
        let err = read(&client, ReadResourceRequestParams::new(URI_SUBSCRIPTION))
            .await
            .unwrap_err();
        assert_eq!(err.code, rmcp::model::ErrorCode::INTERNAL_ERROR);
    }

    // ── Author quizzes: the doc must match the constants in code (drift test) ─

    #[test]
    fn test_card_schema_author_quizzes_documents_exactly_the_supported_types() {
        use crate::dto::QUIZ_TYPES;
        for t in QUIZ_TYPES {
            assert!(
                CARD_SCHEMA_DOC.contains(&format!("\"{t}\"")),
                "type {t} undocumented"
            );
        }
        assert_eq!(QUIZ_TYPES.len(), 7);
        // The four author-only types say so, and a replaced type is not claimed for them.
        for needle in [
            "AUTHOR-ONLY",
            "they never replace anything",
            "{{c1::answer::hint}}",
            "AT LEAST ONE",
            "true_false ONLY",
            "match ONLY",
            "no escape",
        ] {
            assert!(CARD_SCHEMA_DOC.contains(needle), "missing {needle}");
        }
        assert!(CARD_SCHEMA_DOC.contains("Author quizzes"));
        assert!(CARD_SCHEMA_DOC.contains("QUIZ_INVALID"));
    }

    #[test]
    fn test_card_schema_author_quizzes_limits_match_constants() {
        use crate::dto::*;
        let doc = CARD_SCHEMA_DOC;
        let kib = |b: usize| format!("{} KiB", b / 1024);
        let expected = [
            format!(
                "at most {QUIZ_MAX_PER_CARD} quizzes and {} of quizzes",
                kib(QUIZ_MAX_BYTES_PER_CARD)
            ),
            format!("{QUIZ_OPTIONS_MIN} to {QUIZ_OPTIONS_MAX} options"),
            format!("{QUIZ_TYPED_ANSWERS_MIN} to {QUIZ_TYPED_ANSWERS_MAX} accepted answers"),
            format!("at most {QUIZ_TYPED_ANSWER_MAX_CHARS}\n                          characters"),
            format!("{QUIZ_ORDER_ITEMS_MIN} to {QUIZ_ORDER_ITEMS_MAX} items"),
            format!("order: at most {QUIZ_ORDER_DECOYS_MAX} decoys"),
            format!("at most {QUIZ_CLOZE_DECOYS_MAX} decoys"),
            format!("{QUIZ_MATCH_PAIRS_MIN} to {QUIZ_MATCH_PAIRS_MAX} pairs"),
            format!("{QUIZ_CLOZE_GAPS_MIN} to {QUIZ_CLOZE_GAPS_MAX} gaps"),
            format!("N is {QUIZ_CLOZE_NUMBER_MIN} to {QUIZ_CLOZE_NUMBER_MAX}"),
            format!("at most {QUIZ_CLOZE_ANSWER_MAX_CHARS}\ncharacters"),
            format!("at most {QUIZ_CLOZE_HINT_MAX_CHARS} characters"),
            format!("at most {}.", kib(QUIZ_PROMPT_MAX_BYTES)),
            format!("at most {}.", kib(QUIZ_EXPLANATION_MAX_BYTES)),
            format!("each at most {}", kib(QUIZ_OPTION_MAX_BYTES)),
            format!("{QUIZ_LINE_MAX_BYTES} bytes"),
        ];
        let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let flat_doc = flat(doc);
        for e in expected {
            assert!(flat_doc.contains(&flat(&e)), "doc lacks: {e}");
        }
    }

    #[test]
    fn test_card_schema_author_quizzes_has_the_hard_distractor_guidance() {
        for needle in [
            "author quiz replaces automatic quiz",
            "NEVER a correct answer",
            "Never a sentence about something else",
            "within 25 %",
            "ONE thing",
            "rewrite its quizzes in the same update_card call",
            "REPLACE the\nwhole list",
            "get_card first",
            "the material on its own line in **bold**",
            "in the learner's language",
        ] {
            assert!(CARD_SCHEMA_DOC.contains(needle), "missing {needle}");
        }
    }

    #[test]
    fn test_card_schema_author_quizzes_has_rubric_audio_and_render_facts() {
        for needle in [
            "NEVER sees the card face",
            "decoys",
            "audio",
            "R1 ",
            "R2 ",
            "R3 ",
            "R4 ",
            "R5 ",
            "R6 ",
            "Zero author quizzes is fine",
            "Anti-patterns",
            "Show card",
            "only the facts worth testing, at most 4",
            "check_quizzes",
            "preview_quizzes",
            "review_quizzes",
        ] {
            assert!(CARD_SCHEMA_DOC.contains(needle), "missing {needle}");
        }
    }

    #[test]
    fn test_card_schema_forbids_decoy_mentions_and_sentence_slicing() {
        assert!(CARD_SCHEMA_DOC.contains("Never mention decoys in the prompt"));
        assert!(CARD_SCHEMA_DOC.contains("cuts one sentence"));
        assert!(CARD_SCHEMA_DOC.contains("listening solves it"));
    }
}
