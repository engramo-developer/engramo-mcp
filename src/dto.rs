/// Lightweight DTOs for the Engramo API responses.
/// These mirror the API's JSON shapes but only include fields the MCP server actually uses.
/// They have NO dependency on the `db` crate.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::catalog_filters::split_learn;

// ── Pagination ────────────────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize)]
pub struct PagedResponse<T> {
    pub data: Vec<T>,
    /// The API sends this field as `nextCursor`, not `cursor` (issue #34) — only that key
    /// populates `Some(_)`. Serialized output keeps the key `cursor`, matching the tools'
    /// `cursor` input parameter. Note this is `Option<String>`, so an old mock still using
    /// the wrong key `cursor` won't error — it just deserializes to `None`, the same silent
    /// failure mode that caused #34 in the first place; correctness here relies on every
    /// mock actually using `nextCursor`, not on serde rejecting the old key.
    #[serde(rename(deserialize = "nextCursor"))]
    pub cursor: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PagedResponseWithCount<T> {
    pub data: Vec<T>,
    /// See `PagedResponse::cursor` — same rename from the wire's `nextCursor`, same caveat
    /// about `Option` fields not turning a stale key into a hard error.
    #[serde(rename(deserialize = "nextCursor"))]
    pub cursor: Option<String>,
    /// The API sends this field as `total`; strict rename so a stale mock fails loudly
    /// instead of a confusing "missing field `total_count`" deserialize error (see
    /// issue #35). Serialized output keeps the key `total_count`, matching the stats
    /// resource's field name.
    #[serde(rename(deserialize = "total"))]
    pub total_count: i64,
}

// ── Identity ──────────────────────────────────────────────────────────────────

/// Response of `GET /me`.
#[derive(Debug, Deserialize, Serialize)]
pub struct MeDto {
    pub user_id: Uuid,
}

// ── Catalog ───────────────────────────────────────────────────────────────────

/// Full catalog returned by GET /catalogs/{id} or POST /catalogs.
#[derive(Debug, Deserialize, Serialize)]
pub struct CatalogDto {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub tags: Option<Vec<String>>,
    #[serde(rename = "cardCount")]
    pub card_count: Option<i64>,
    pub visibility: Option<String>,
    pub version: i32,
    /// Cover image media id; omitted from the tool output when the catalog has no cover.
    #[serde(rename = "imageId", default, skip_serializing_if = "Option::is_none")]
    pub image_id: Option<Uuid>,
    /// Shadowing settings. Absent on the wire (and `None` here) for older payloads; omitted from
    /// the tool output unless a language is set, so non-shadowing catalogs don't grow.
    #[serde(
        rename = "speakingSettings",
        default,
        skip_serializing_if = "speaking_settings_is_empty"
    )]
    pub speaking_settings: Option<SpeakingSettings>,
    /// Front/back languages, topics and levels (see [`CatalogClassification`]).
    #[serde(flatten)]
    pub classification: CatalogClassification,
}

/// How a catalog is found in search: the API's `speakLangs` / `learn` / `levels` fields under the
/// MCP naming scheme, so the LLM sees one vocabulary (`front_languages`, `back_languages`,
/// `topics`, `levels`) that it can pass straight back to the tools. `learn` holds `lang:<iso>`
/// keys plus topic keys; [`split_learn`] separates them. Only non-empty fields are serialized,
/// so a catalog without metadata (or an older API that omits the fields) keeps its old output.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "CatalogClassificationWire")]
pub struct CatalogClassification {
    pub front_languages: Vec<String>,
    pub back_languages: Vec<String>,
    pub topics: Vec<String>,
    pub levels: Vec<String>,
}

#[derive(Deserialize)]
struct CatalogClassificationWire {
    #[serde(rename = "speakLangs", default)]
    speak_langs: Vec<String>,
    #[serde(default)]
    learn: Vec<String>,
    #[serde(default)]
    levels: Vec<String>,
}

impl From<CatalogClassificationWire> for CatalogClassification {
    fn from(w: CatalogClassificationWire) -> Self {
        let (front_languages, topics) = split_learn(&w.learn);
        Self {
            front_languages,
            back_languages: w.speak_langs,
            topics,
            levels: w.levels,
        }
    }
}

impl Serialize for CatalogClassification {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let fields = [
            ("front_languages", &self.front_languages),
            ("back_languages", &self.back_languages),
            ("topics", &self.topics),
            ("levels", &self.levels),
        ];
        let mut map = serializer.serialize_map(None)?;
        for (key, values) in fields {
            if !values.is_empty() {
                map.serialize_entry(key, values)?;
            }
        }
        map.end()
    }
}

/// Shadowing settings of a catalog as returned by the API. `{}` and a missing key both mean
/// shadowing is off.
#[derive(Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct SpeakingSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

impl SpeakingSettings {
    pub fn is_empty(&self) -> bool {
        self.language.is_none()
    }
}

fn speaking_settings_is_empty(s: &Option<SpeakingSettings>) -> bool {
    s.as_ref().is_none_or(SpeakingSettings::is_empty)
}

// ── Catalog sharing ───────────────────────────────────────────────────────────

/// Access level granted to a collaborator. Wire form is lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AccessLevel {
    Viewer,
    Editor,
}

/// One entry of `GET /catalogs/{id}/collaborators`. The author is not listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollaboratorDto {
    #[serde(rename = "userId")]
    pub user_id: Uuid,
    #[serde(rename = "accessLevel")]
    pub access_level: AccessLevel,
}

/// One change in a share request. `access_level: None` serializes as `null`, which
/// revokes the user's access, so the field is deliberately not skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CollaboratorChange {
    #[serde(rename = "userId")]
    pub user_id: Uuid,
    #[serde(rename = "accessLevel")]
    pub access_level: Option<AccessLevel>,
}

/// Body of `POST /catalogs/{id}/collaborators`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShareCatalogRequest {
    pub changes: Vec<CollaboratorChange>,
}

/// Which catalogs `GET /catalogs` returns (its `filter` query param). Omitting it means all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum CatalogFilter {
    Own,
    Shared,
    Public,
}

impl CatalogFilter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Shared => "shared",
            Self::Public => "public",
        }
    }
}

/// Parameters of `GET /catalogs` (and, minus paging, `GET /catalogs/facets`). Values are
/// already normalized wire values: `learn` holds `lang:<iso>` keys plus topics, `levels` CEFR
/// strings. Empty / `None` fields are not sent.
#[derive(Debug, Default, Clone)]
pub struct CatalogListQuery {
    pub limit: Option<i64>,
    pub cursor: Option<String>,
    pub speaking_only: bool,
    pub filter: Option<CatalogFilter>,
    pub q: Option<String>,
    pub speak: Vec<String>,
    pub learn: Vec<String>,
    pub levels: Vec<String>,
    pub tags: Vec<String>,
}

/// Response of `GET /catalogs/facets/schema`: the values the filter params accept. Unknown keys
/// are ignored; `searchSpeak` / `searchLearn` were added later, hence optional.
#[derive(Debug, Clone, Deserialize)]
pub struct FilterSchemaDto {
    #[serde(default)]
    pub languages: Vec<KeyLabelDto>,
    #[serde(default)]
    pub subjects: Vec<KeyLabelDto>,
    #[serde(default)]
    pub levels: Vec<FilterLevelDto>,
    #[serde(default)]
    pub buckets: Vec<FilterBucketDto>,
    #[serde(default)]
    pub limits: FilterLimitsDto,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KeyLabelDto {
    pub key: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FilterLevelDto {
    pub key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FilterBucketDto {
    pub key: String,
    #[serde(default)]
    pub levels: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FilterLimitsDto {
    #[serde(default)]
    pub speak: Option<usize>,
    #[serde(default)]
    pub learn: Option<usize>,
    #[serde(rename = "tagsPerCatalog", default)]
    pub tags_per_catalog: Option<usize>,
    #[serde(rename = "searchSpeak", default)]
    pub search_speak: Option<usize>,
    #[serde(rename = "searchLearn", default)]
    pub search_learn: Option<usize>,
}

/// One `{key, count}` entry of a facet group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FacetCountDto {
    pub key: String,
    pub count: i64,
}

/// Response of `GET /catalogs/facets`: live counts over the catalogs visible to the caller
/// under the given filters. `learn` mixes `lang:<iso>` and topic keys; `speak` is the back
/// language. Each group ignores its own selection.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FacetCountsDto {
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub speak: Vec<FacetCountDto>,
    #[serde(default)]
    pub learn: Vec<FacetCountDto>,
    #[serde(default)]
    pub levels: Vec<FacetCountDto>,
    #[serde(default)]
    pub buckets: Vec<FacetCountDto>,
    #[serde(default)]
    pub tags: Vec<FacetCountDto>,
}

/// Request-side shadowing settings. `language: None` serializes as `null`, which turns
/// shadowing off, so the field is deliberately not skipped.
#[derive(Debug, Serialize)]
pub struct SpeakingSettingsUpdate {
    pub language: Option<String>,
}

/// Minimal catalog for MCP resources (context injection).
/// Only essential fields to prevent token bloat.
#[derive(Debug, Serialize)]
pub struct CatalogSummary {
    pub id: Uuid,
    pub name: String,
    pub card_count: Option<i64>,
}

impl From<CatalogDto> for CatalogSummary {
    fn from(c: CatalogDto) -> Self {
        Self {
            id: c.id,
            name: c.name,
            card_count: c.card_count,
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct CreateCatalogRequest {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    /// Back languages (batch import only; `create_catalog` leaves these unset).
    #[serde(rename = "speakLangs", skip_serializing_if = "Option::is_none")]
    pub speak_langs: Option<Vec<String>>,
    /// `lang:<iso>` keys plus topic keys.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub learn: Option<Vec<String>>,
    /// CEFR levels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub levels: Option<Vec<String>>,
}

#[derive(Debug, Default, Serialize)]
pub struct UpdateCatalogRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    /// Cover image media id. Omitted = keep the current cover; the API cannot clear one.
    #[serde(rename = "imageId", skip_serializing_if = "Option::is_none")]
    pub image_id: Option<Uuid>,
    pub version: i32,
    #[serde(rename = "speakingSettings", skip_serializing_if = "Option::is_none")]
    pub speaking_settings: Option<SpeakingSettingsUpdate>,
    /// Back languages. `None` = unchanged, `Some(vec![])` = clear, otherwise replaces.
    #[serde(rename = "speakLangs", skip_serializing_if = "Option::is_none")]
    pub speak_langs: Option<Vec<String>>,
    /// `lang:<iso>` keys plus topic keys; same `None` / `[]` / replace semantics.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub learn: Option<Vec<String>>,
    /// CEFR levels; same `None` / `[]` / replace semantics.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub levels: Option<Vec<String>>,
}

// ── Card Content ──────────────────────────────────────────────────────────────

/// Styling for a single rich-text span.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize, Clone, schemars::JsonSchema)]
pub struct RichTextSpanStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub superscript: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscript: Option<bool>,
    /// Font size in points.
    #[serde(rename = "fontSize", skip_serializing_if = "Option::is_none")]
    pub font_size: Option<i32>,
    /// Hex color "#RGB", "#RRGGBB" or "#RRGGBBAA", e.g. "#E74C3C". Other CSS color forms are dropped.
    #[serde(rename = "fontColor", skip_serializing_if = "Option::is_none")]
    pub font_color: Option<String>,
    /// Font family. Use "monospace" for code snippets.
    #[serde(rename = "fontFamily", skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
}

/// A single span of styled text inside a `CardContent`.
///
/// Deserialization is lenient (issue #37): some LLMs put styling fields (`bold`,
/// `fontColor`, ...) directly on the span instead of nesting them under `style`, matching
/// how the sentence-level style reads. Both shapes are accepted here — flat fields are
/// folded into `style`, with an explicit nested `style` field winning on conflict — but
/// serialization only ever emits the nested `style` form, which is the canonical shape
/// matching the upstream API.
///
/// Because of `#[serde(from = "RawRichTextSpan")]`, schemars derives the JSON schema exposed
/// to MCP clients from `RawRichTextSpan`, not from this struct — its flat fields are hidden
/// via `#[schemars(skip)]` so the input schema shows only `text` and `style`. Keep
/// `RawRichTextSpan::text`'s `#[schemars(description = ...)]` in sync with `text` below;
/// it is the one that actually reaches the model.
#[derive(Debug, Serialize, Deserialize, Clone, schemars::JsonSchema)]
#[serde(from = "RawRichTextSpan")]
pub struct RichTextSpan {
    #[schemars(description = "Verbatim contiguous segment of the original text. \
        Never insert separator characters, markers, or non-original characters \
        (do NOT use CJK ideographs, bullet points, pipes, or any Unicode symbol as a span delimiter). \
        Consecutive spans must join to reproduce the original text exactly.")]
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<RichTextSpanStyle>,
}

/// Deserialization (and, since `RichTextSpan` derives its schema from this via
/// `#[serde(from = ...)]`, JSON-schema) helper for [`RichTextSpan`]: accepts either a nested
/// `style` object or the same fields flattened directly onto the span, or both — see
/// `RichTextSpan`'s doc comment. `style` is the only styling shape shown in the schema sent
/// to MCP clients; the flat fields below are `#[schemars(skip)]` (serde still reads them) so
/// they stay lenient-input-only and are never advertised as a valid shape.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct RawRichTextSpan {
    #[schemars(description = "Verbatim contiguous segment of the original text. \
        Never insert separator characters, markers, or non-original characters \
        (do NOT use CJK ideographs, bullet points, pipes, or any Unicode symbol as a span delimiter). \
        Consecutive spans must join to reproduce the original text exactly.")]
    text: String,
    #[schemars(description = "Styling for this span, e.g. \
        {\"bold\":true,\"fontColor\":\"#27AE60\"}. Nest fields here — this is the only \
        styling shape accepted.")]
    #[serde(default)]
    style: Option<RichTextSpanStyle>,
    #[schemars(skip)]
    #[serde(default)]
    bold: Option<bool>,
    #[schemars(skip)]
    #[serde(default)]
    italic: Option<bool>,
    #[schemars(skip)]
    #[serde(default)]
    underline: Option<bool>,
    #[schemars(skip)]
    #[serde(default)]
    strikethrough: Option<bool>,
    #[schemars(skip)]
    #[serde(default)]
    superscript: Option<bool>,
    #[schemars(skip)]
    #[serde(default)]
    subscript: Option<bool>,
    #[schemars(skip)]
    #[serde(rename = "fontSize", default)]
    font_size: Option<i32>,
    #[schemars(skip)]
    #[serde(rename = "fontColor", default)]
    font_color: Option<String>,
    #[schemars(skip)]
    #[serde(rename = "fontFamily", default)]
    font_family: Option<String>,
}

impl From<RawRichTextSpan> for RichTextSpan {
    fn from(raw: RawRichTextSpan) -> Self {
        let flat = RichTextSpanStyle {
            bold: raw.bold,
            italic: raw.italic,
            underline: raw.underline,
            strikethrough: raw.strikethrough,
            superscript: raw.superscript,
            subscript: raw.subscript,
            font_size: raw.font_size,
            font_color: raw.font_color,
            font_family: raw.font_family,
        };
        let nested = raw.style.unwrap_or_default();
        // Nested `style` wins over flat fields on conflict.
        let merged = RichTextSpanStyle {
            bold: nested.bold.or(flat.bold),
            italic: nested.italic.or(flat.italic),
            underline: nested.underline.or(flat.underline),
            strikethrough: nested.strikethrough.or(flat.strikethrough),
            superscript: nested.superscript.or(flat.superscript),
            subscript: nested.subscript.or(flat.subscript),
            font_size: nested.font_size.or(flat.font_size),
            font_color: nested.font_color.or(flat.font_color),
            font_family: nested.font_family.or(flat.font_family),
        };
        let style = if merged == RichTextSpanStyle::default() {
            None
        } else {
            Some(merged)
        };
        Self {
            text: raw.text,
            style,
        }
    }
}

/// Card-level text style defaults.
#[derive(Debug, Serialize, Deserialize, Clone, schemars::JsonSchema)]
pub struct CardStyle {
    /// Font size in points.
    #[serde(rename = "fontSize", skip_serializing_if = "Option::is_none")]
    pub font_size: Option<i32>,
    /// Hex color "#RGB", "#RRGGBB" or "#RRGGBBAA". Other CSS color forms are dropped.
    #[serde(rename = "fontColor", skip_serializing_if = "Option::is_none")]
    pub font_color: Option<String>,
    /// Font family: only letters, digits, space, comma and hyphen (no quotes).
    #[serde(rename = "fontFamily", skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// Hex color "#RGB", "#RRGGBB" or "#RRGGBBAA". Other CSS color forms are dropped.
    #[serde(rename = "backgroundColor", skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    /// One of left, right, center, justify.
    #[serde(rename = "textAlign", skip_serializing_if = "Option::is_none")]
    pub text_align: Option<String>,
}

/// Image or video attached to a card face/back — mirrors `engram-api`'s `VisualType`.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum VisualType {
    Image,
    Video,
}

/// A YouTube clip played on a card side — mirrors `engram-api`'s `YoutubeClip`.
/// Times come from real captions (e.g. the `parse_youtube_captions` output); never invent them.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, schemars::JsonSchema)]
pub struct YoutubeClip {
    /// The 11-character YouTube video id (letters, digits, `_`, `-`), not the full URL.
    #[serde(rename = "videoId")]
    pub video_id: String,
    /// Clip start in milliseconds from the video start (>= 0, less than `endMs`).
    #[serde(rename = "startMs")]
    pub start_ms: i64,
    /// Clip end in milliseconds. The clip length (`endMs - startMs`) must be 500..=30000.
    #[serde(rename = "endMs")]
    pub end_ms: i64,
}

pub const YOUTUBE_CLIP_MIN_MS: i64 = 500;
pub const YOUTUBE_CLIP_MAX_MS: i64 = 30_000;

impl YoutubeClip {
    /// Format-only checks mirroring the API's `YoutubeClip::validate`.
    pub fn validate(&self) -> Result<(), String> {
        let id_ok = self.video_id.len() == 11
            && self
                .video_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !id_ok {
            let shown = if self.video_id.len() <= 32 {
                format!("{:?}", self.video_id)
            } else {
                format!("a {}-byte string", self.video_id.len())
            };
            return Err(format!(
                "youtube.videoId must be exactly 11 characters of A-Z, a-z, 0-9, '_' or '-' (got {shown})"
            ));
        }
        if self.start_ms < 0 || self.start_ms >= self.end_ms {
            return Err(format!(
                "youtube.startMs must be >= 0 and less than endMs (got startMs={}, endMs={})",
                self.start_ms, self.end_ms
            ));
        }
        let len = self.end_ms - self.start_ms;
        if !(YOUTUBE_CLIP_MIN_MS..=YOUTUBE_CLIP_MAX_MS).contains(&len) {
            return Err(format!(
                "youtube clip length must be between {YOUTUBE_CLIP_MIN_MS} and \
                 {YOUTUBE_CLIP_MAX_MS} ms (got {len} ms)"
            ));
        }
        Ok(())
    }
}

/// Format-tagged markup for one card side (e.g. Markdown). Mirrors `engram-api`'s `Markup`.
///
/// `format` is an open string, never a closed enum: a format this server has never heard of
/// round-trips byte for byte, so new formats need no MCP release to pass through. The whole
/// object is replaced or cleared atomically; its fields are never merged one by one.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, schemars::JsonSchema)]
pub struct Markup {
    /// Format id, lowercase. Today only `"markdown"` is accepted on write.
    pub format: String,
    /// Format version (integer >= 1). Use `1` for `markdown`. Defaults to 1 when omitted.
    #[serde(
        rename = "formatVersion",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub format_version: Option<u16>,
    /// The markup source text, e.g. the Markdown string (<= 16 KB for Markdown).
    pub source: String,
}

/// Card face or back content.
/// LLMs should use `rich_text` spans for visual emphasis (code → monospace, keywords → bold).
/// If only `text` is provided, default styles are applied.
#[derive(Debug, Serialize, Deserialize, Clone, schemars::JsonSchema)]
pub struct CardContent {
    /// Full plain text of the card face/back. ALWAYS set this to the complete sentence.
    /// If `rich_text` spans are also provided, `text` must equal the exact concatenation of
    /// all span texts. The server validates this and discards `rich_text` if they disagree.
    #[serde(default)]
    pub text: String,
    /// Optional styled spans. Use for bold, colors, monospace code, etc.
    #[serde(rename = "richText", skip_serializing_if = "Option::is_none")]
    pub rich_text: Option<Vec<RichTextSpan>>,
    /// Optional Markdown (or other format-tagged) markup for structure: code blocks, lists,
    /// tables, media links. Never send together with `richText`. When set, the server derives
    /// `text` from it. See `engramo://card-schema`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub markup: Option<Markup>,
    /// Card-level style overrides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<CardStyle>,
    /// Word-level translation dictionary for language-learning cards (set on the face).
    /// Keys are lowercased source words; values are their translations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dictionary: Option<HashMap<String, String>>,
    /// UUID of a stored audio asset for this card face/back. Optional — set this to a
    /// `media_id` returned by the `upload_media` tool (e.g. the user's own voice recording).
    /// Never fabricate a UUID here; only use one you actually got from `upload_media`.
    #[serde(rename = "audioId", skip_serializing_if = "Option::is_none")]
    pub audio_id: Option<String>,
    /// UUID of a stored image/video asset for this card face/back. Optional — same rule as
    /// `audio_id`: only set this to a `media_id` returned by `upload_media`.
    #[serde(rename = "visualId", skip_serializing_if = "Option::is_none")]
    pub visual_id: Option<String>,
    /// Required alongside `visual_id` — whether that asset is an image or a video.
    #[serde(rename = "visualType", skip_serializing_if = "Option::is_none")]
    pub visual_type: Option<VisualType>,
    /// Optional YouTube clip played for this side (language cards: set on the face). Times
    /// must come from real captions, never invented. Cannot be combined with `visualId`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub youtube: Option<YoutubeClip>,
    /// Response-only availability of the clip's video ("ok" | "unavailable"). Never send it:
    /// the server clears it before any write.
    #[serde(
        rename = "youtubeStatus",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(skip)]
    pub youtube_status: Option<String>,
    /// Read-only here: the side's text-to-speech setting (a speaker rule), kept as raw JSON so
    /// it round-trips. Only its presence matters to the quiz preview (a side with `tts` is
    /// playable without a stored audio).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub tts: Option<serde_json::Value>,
}

const YOUTUBE_WITH_VISUAL: &str = "a side with a youtube clip cannot also have visualId/visualType";

impl CardContent {
    /// Validates this side's `youtube` clip (if any) and the no-`visualId` rule. The error
    /// is unprefixed; callers add the card index / side.
    pub fn check_youtube(&self) -> Result<(), String> {
        let Some(clip) = &self.youtube else {
            return Ok(());
        };
        clip.validate()?;
        if self.visual_id.is_some() || self.visual_type.is_some() {
            return Err(YOUTUBE_WITH_VISUAL.to_string());
        }
        Ok(())
    }

    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            rich_text: None,
            markup: None,
            style: None,
            dictionary: None,
            audio_id: None,
            visual_id: None,
            visual_type: None,
            youtube: None,
            youtube_status: None,
            tts: None,
        }
    }
}

fn double_option<'de, T, D>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// Per-key patch of one card side for `PATCH /cards/{id}`. Outer `None` = key omitted (the
/// stored value is kept); `Some(None)` = explicit `null` (clears the stored value);
/// `Some(Some(v))` = replace with `v`.
#[derive(Debug, Default, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CardContentPatch {
    /// New plain text. Changing it without `richText` drops the stored formatting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Styled spans; `null` clears them.
    #[serde(
        rename = "richText",
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub rich_text: Option<Option<Vec<RichTextSpan>>>,
    /// Markdown markup for this side; `null` clears it. Replaced as a whole object. To edit
    /// the markup send only `markup` (not `text`): changing `text` alone drops the stored
    /// markup; echoing the unchanged `markup` keeps it. Never send together with `richText`.
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub markup: Option<Option<Markup>>,
    /// Card-level style; `null` clears it.
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub style: Option<Option<CardStyle>>,
    /// Word translation dictionary; `null` clears it.
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub dictionary: Option<Option<HashMap<String, String>>>,
    /// Audio media id from `upload_media`; `null` clears it.
    #[serde(
        rename = "audioId",
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub audio_id: Option<Option<String>>,
    /// Image/video media id; must be set or cleared together with `visualType`.
    #[serde(
        rename = "visualId",
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub visual_id: Option<Option<String>>,
    /// `image` or `video`; must be set or cleared together with `visualId`.
    #[serde(
        rename = "visualType",
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub visual_type: Option<Option<VisualType>>,
    /// YouTube clip; `null` removes it. Cannot be combined with `visualId`.
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub youtube: Option<Option<YoutubeClip>>,
    /// Unmodeled keys (e.g. stale or model-invented fields). Checked and cleared by
    /// `prepare_card_patch`; never forwarded upstream.
    #[serde(flatten, skip_serializing_if = "serde_json::Map::is_empty")]
    #[schemars(skip)]
    pub unknown: serde_json::Map<String, serde_json::Value>,
}

impl CardContentPatch {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::default()
        }
    }

    /// A set `youtube` clip must be well-formed and the same patch must not also set
    /// `visualId`/`visualType`. (Conflicts with the *stored* side are checked by the API.)
    pub fn check_youtube(&self) -> Result<(), String> {
        if let Some(Some(clip)) = &self.youtube {
            clip.validate()?;
            if matches!(self.visual_id, Some(Some(_))) || matches!(self.visual_type, Some(Some(_)))
            {
                return Err(YOUTUBE_WITH_VISUAL.to_string());
            }
        }
        Ok(())
    }

    /// `visual_id` and `visual_type` must be both omitted, both set, or both `null`.
    pub fn check_visual_pair(&self) -> Result<(), String> {
        let ok = matches!(
            (&self.visual_id, &self.visual_type),
            (None, None) | (Some(Some(_)), Some(Some(_))) | (Some(None), Some(None))
        );
        if ok {
            Ok(())
        } else {
            Err(
                "INVALID_VISUAL: visualId and visualType must be set together, cleared \
                together (both null), or both omitted"
                    .to_string(),
            )
        }
    }
}

// ── Author quizzes (SRS TDD §7.4, §8.7, §8.9; R2a/R2b) ───────────────────────────

/// The seven quiz types the API accepts. `single_choice`, `order` and `typed_answer` replace the
/// automatic quiz of their kind (SRS D44); `multi_choice`, `true_false`, `cloze` and `match` are
/// author-only: they have no automatic twin, so they join the card's rotation instead.
pub const QUIZ_TYPES: [&str; 7] = [
    "single_choice",
    "order",
    "typed_answer",
    "multi_choice",
    "true_false",
    "cloze",
    "match",
];
/// Default per-card limits (the API's plan limits `max_quizzes_per_card` / `max_quiz_bytes_per_card`).
pub const QUIZ_MAX_PER_CARD: usize = 10;
/// Safety bound on quizzes rendered/analysed per card (DoS guard), well above any plan limit.
pub const QUIZ_RENDER_MAX: usize = 50;
pub const QUIZ_MAX_BYTES_PER_CARD: usize = 64 * 1024;
/// Options of a `single_choice` (exactly one correct) or `multi_choice` (at least one).
pub const QUIZ_OPTIONS_MIN: usize = 2;
pub const QUIZ_OPTIONS_MAX: usize = 6;
/// Accepted spellings of a `typed_answer`.
pub const QUIZ_TYPED_ANSWERS_MIN: usize = 1;
pub const QUIZ_TYPED_ANSWERS_MAX: usize = 5;
pub const QUIZ_TYPED_ANSWER_MAX_CHARS: usize = 200;
/// Items of an `order` (D45) and its decoys.
pub const QUIZ_ORDER_ITEMS_MIN: usize = 2;
pub const QUIZ_ORDER_ITEMS_MAX: usize = 12;
pub const QUIZ_ORDER_DECOYS_MAX: usize = 4;
/// Decoys of a `cloze`: extra wrong tiles of the level-1 word bank.
pub const QUIZ_CLOZE_DECOYS_MAX: usize = 6;
/// Pairs of a `match`.
pub const QUIZ_MATCH_PAIRS_MIN: usize = 2;
pub const QUIZ_MATCH_PAIRS_MAX: usize = 6;
/// Gaps of a `cloze` prompt, `{{cN::answer}}` or `{{cN::answer::hint}}`; N is 1 to 99.
pub const QUIZ_CLOZE_GAPS_MIN: usize = 1;
pub const QUIZ_CLOZE_GAPS_MAX: usize = 10;
pub const QUIZ_CLOZE_NUMBER_MIN: u32 = 1;
pub const QUIZ_CLOZE_NUMBER_MAX: u32 = 99;
pub const QUIZ_CLOZE_ANSWER_MAX_CHARS: usize = 100;
pub const QUIZ_CLOZE_HINT_MAX_CHARS: usize = 60;
/// Text-field caps in bytes: prompt, explanation, one option; items, decoys and typed answers
/// are one line of at most `QUIZ_LINE_MAX_BYTES`.
pub const QUIZ_PROMPT_MAX_BYTES: usize = 8 * 1024;
pub const QUIZ_EXPLANATION_MAX_BYTES: usize = 4 * 1024;
pub const QUIZ_OPTION_MAX_BYTES: usize = 2 * 1024;
pub const QUIZ_LINE_MAX_BYTES: usize = 300;

/// The type of an author quiz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuizType {
    SingleChoice,
    Order,
    TypedAnswer,
    MultiChoice,
    TrueFalse,
    Cloze,
    Match,
}

/// Which side's audio an author quiz plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuizAudio {
    Face,
    Back,
}

/// Reads `audio` leniently: a missing, null or unknown value is `None`, so a card with a
/// quiz audio this build does not know still reads (the write path is checked by the API).
fn lenient_quiz_audio<'de, D>(d: D) -> Result<Option<QuizAudio>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(v.and_then(|v| serde_json::from_value(v).ok()))
}

/// One option of a `single_choice` or `multi_choice` quiz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct QuizOption {
    /// Markdown, no images.
    pub text: String,
    /// Exactly one option of a `single_choice` is correct; at least one of a `multi_choice`.
    pub correct: bool,
}

/// One pair of a `match` quiz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct QuizPair {
    /// One line of Markdown.
    pub left: String,
    /// One line of Markdown.
    pub right: String,
}

/// An author quiz of a card: the card's own question. `single_choice`, `order` and
/// `typed_answer` replace the automatic quiz of the same type (SRS D44); `multi_choice`,
/// `true_false`, `cloze` and `match` are author-only and join the card's rotation. Set only the
/// fields of its `type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AuthorQuiz {
    /// Send back the id of an existing quiz to keep it; omit it for a new quiz (the server
    /// assigns one). Forwarded as given: engram-api must treat an id that is not on the target
    /// card as a new quiz or reject it (ownership is enforced upstream, not here).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub id: Option<Uuid>,
    /// `single_choice`, `multi_choice`, `true_false`, `typed_answer`, `cloze`, `order` or `match`.
    #[serde(rename = "type")]
    pub quiz_type: QuizType,
    /// Markdown version of every text field. Use 1 (the default).
    #[serde(
        rename = "formatVersion",
        alias = "format_version",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub format_version: Option<u16>,
    /// The question, Markdown. Never empty. For `true_false` the statement; for `cloze` the text
    /// with its gaps, `{{c1::answer}}` or `{{c1::answer::hint}}`.
    pub prompt: String,
    /// Shown after the answer, Markdown. Optional but recommended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
    /// `single_choice` (exactly one `correct: true`) and `multi_choice` (at least one): 2 to 6
    /// options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<QuizOption>>,
    /// `typed_answer` only: 1 to 5 accepted answers, one line each (at most 200 characters).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<Vec<String>>,
    /// `typed_answer` only: default false.
    #[serde(
        rename = "caseSensitive",
        alias = "case_sensitive",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub case_sensitive: Option<bool>,
    /// `order` only: 2 to 12 items in the right order (repeats allowed), one line each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<String>>,
    /// `order` and `cloze` only: extra wrong tiles, one line each, distinct. `order`: 0 to 4,
    /// never equal to an item. `cloze`: 0 to 6, never equal to a gap answer (case-insensitive);
    /// shown only in the level-1 word bank.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decoys: Option<Vec<String>>,
    /// Plays the card's face or back audio (what that side's speaker plays) once when the quiz
    /// opens and from a play button. The prompt never shows the face, so with `audio: face` the
    /// learner HEARS the face — don't also write the face text in the prompt.
    #[serde(
        default,
        deserialize_with = "lenient_quiz_audio",
        skip_serializing_if = "Option::is_none"
    )]
    pub audio: Option<QuizAudio>,
    /// `true_false` only: whether the statement in `prompt` is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<bool>,
    /// `match` only: 2 to 6 pairs; lefts distinct, rights distinct; one line each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairs: Option<Vec<QuizPair>>,
}

/// Reads a card's quizzes leniently: a quiz of a type this build does not model (or that is
/// malformed) is skipped instead of failing the whole card. Returns the parsed quizzes and how
/// many were skipped, so the loss is visible (`CardDto::quizzes_skipped`).
fn parse_quizzes_lenient(raw: Vec<serde_json::Value>) -> (Vec<AuthorQuiz>, usize) {
    let total = raw.len();
    let quizzes: Vec<AuthorQuiz> = raw
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect();
    let skipped = total - quizzes.len();
    if skipped > 0 {
        tracing::warn!(skipped, "card quizzes skipped: unknown type or malformed");
    }
    (quizzes, skipped)
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Counts the `{{cN::` gap openers of a `cloze` prompt (N is `QUIZ_CLOZE_NUMBER_MIN` to `QUIZ_CLOZE_NUMBER_MAX`). The API parses
/// the whole gap grammar (answer and hint lengths, nesting); this only guards the gap count.
fn count_cloze_gaps(prompt: &str) -> usize {
    prompt
        .match_indices("{{c")
        .filter(|(i, _)| {
            let rest = &prompt[i + 3..];
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            rest[digits..].starts_with("::")
                && rest[..digits]
                    .parse::<u32>()
                    .is_ok_and(|n| (QUIZ_CLOZE_NUMBER_MIN..=QUIZ_CLOZE_NUMBER_MAX).contains(&n))
        })
        .count()
}

/// One `{{cN::answer}}` / `{{cN::answer::hint}}` gap of a `cloze` prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Gap {
    pub start: usize,
    pub end: usize,
    pub answer: String,
    pub hint: Option<String>,
}

/// Parses the gaps of a `cloze` prompt; an unclosed gap ends the scan. The single parser of the
/// gap grammar, shared by `check_quizzes` and the `quiz_preview` tells and renderer.
pub(crate) fn parse_cloze_gaps(prompt: &str) -> Vec<Gap> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rel) = prompt[from..].find("{{c") {
        let start = from + rel;
        let rest = &prompt[start + 3..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let n_ok = rest[..digits]
            .parse::<u32>()
            .is_ok_and(|n| (QUIZ_CLOZE_NUMBER_MIN..=QUIZ_CLOZE_NUMBER_MAX).contains(&n));
        let Some(body) = rest[digits..].strip_prefix("::").filter(|_| n_ok) else {
            from = start + 3;
            continue;
        };
        let Some(close) = body.find("}}") else {
            break;
        };
        let inner = &body[..close];
        let mut parts = inner.splitn(2, "::");
        let answer = parts.next().unwrap_or("").trim().to_string();
        let hint = parts
            .next()
            .map(|h| h.trim().to_string())
            .filter(|h| !h.is_empty());
        let end = start + 3 + digits + 2 + close + 2;
        out.push(Gap {
            start,
            end,
            answer,
            hint,
        });
        from = end;
    }
    out
}

/// The lowercased answers of the gaps of a `cloze` prompt.
fn cloze_gap_answers(prompt: &str) -> Vec<String> {
    parse_cloze_gaps(prompt)
        .into_iter()
        .map(|g| g.answer.to_lowercase())
        .collect()
}

/// Cheap client-side guard for a card's author quizzes (the API stays authoritative): per-type
/// fields, list lengths and per-field byte caps — schema-fixed rules only; plan-dependent
/// per-card limits (`QUIZ_MAX_PER_CARD`, `QUIZ_MAX_BYTES_PER_CARD`) are left to the API. Lets a
/// batch fail before any request is made.
pub fn check_quizzes(quizzes: &[AuthorQuiz]) -> Result<(), String> {
    for (i, q) in quizzes.iter().enumerate() {
        let at = |field: &str, msg: &str| format!("quizzes[{i}].{field}: {msg}");
        if q.prompt.trim().is_empty() {
            return Err(at("prompt", "must not be empty"));
        }
        if q.prompt.len() > QUIZ_PROMPT_MAX_BYTES {
            return Err(at("prompt", &format!("over {QUIZ_PROMPT_MAX_BYTES} bytes")));
        }
        if q.explanation
            .as_ref()
            .is_some_and(|e| e.len() > QUIZ_EXPLANATION_MAX_BYTES)
        {
            return Err(at(
                "explanation",
                &format!("over {QUIZ_EXPLANATION_MAX_BYTES} bytes"),
            ));
        }
        let is_single = q.quiz_type == QuizType::SingleChoice;
        let is_multi = q.quiz_type == QuizType::MultiChoice;
        let is_typed = q.quiz_type == QuizType::TypedAnswer;
        let is_order = q.quiz_type == QuizType::Order;
        let is_tf = q.quiz_type == QuizType::TrueFalse;
        let is_match = q.quiz_type == QuizType::Match;
        if q.options.is_some() != (is_single || is_multi) {
            return Err(at(
                "options",
                "set only on, and required for, single_choice and multi_choice",
            ));
        }
        if q.answers.is_some() != is_typed {
            return Err(at("answers", "set only on, and required for, typed_answer"));
        }
        if q.items.is_some() != is_order {
            return Err(at("items", "set only on, and required for, order"));
        }
        if q.answer.is_some() != is_tf {
            return Err(at("answer", "set only on, and required for, true_false"));
        }
        if q.pairs.is_some() != is_match {
            return Err(at("pairs", "set only on, and required for, match"));
        }
        if q.case_sensitive.is_some() && !is_typed {
            return Err(at("caseSensitive", "typed_answer only"));
        }
        if q.decoys.is_some() && !is_order && q.quiz_type != QuizType::Cloze {
            return Err(at("decoys", "order and cloze only"));
        }
        if q.quiz_type == QuizType::Cloze {
            let gaps = count_cloze_gaps(&q.prompt);
            if !(QUIZ_CLOZE_GAPS_MIN..=QUIZ_CLOZE_GAPS_MAX).contains(&gaps) {
                return Err(at(
                    "prompt",
                    &format!(
                        "{QUIZ_CLOZE_GAPS_MIN} to {QUIZ_CLOZE_GAPS_MAX} gaps like \
                         {{{{c1::answer}}}} required (found {gaps})"
                    ),
                ));
            }
        }
        if let Some(pairs) = &q.pairs {
            if !(QUIZ_MATCH_PAIRS_MIN..=QUIZ_MATCH_PAIRS_MAX).contains(&pairs.len()) {
                return Err(at(
                    "pairs",
                    &format!("{QUIZ_MATCH_PAIRS_MIN} to {QUIZ_MATCH_PAIRS_MAX} pairs required"),
                ));
            }
            if pairs
                .iter()
                .any(|p| p.left.len() > QUIZ_LINE_MAX_BYTES || p.right.len() > QUIZ_LINE_MAX_BYTES)
            {
                return Err(at(
                    "pairs",
                    &format!("a side is over {QUIZ_LINE_MAX_BYTES} bytes"),
                ));
            }
        }
        if let Some(opts) = &q.options {
            if !(QUIZ_OPTIONS_MIN..=QUIZ_OPTIONS_MAX).contains(&opts.len()) {
                return Err(at(
                    "options",
                    &format!("{QUIZ_OPTIONS_MIN} to {QUIZ_OPTIONS_MAX} options required"),
                ));
            }
            let correct = opts.iter().filter(|o| o.correct).count();
            if is_single && correct != 1 {
                return Err(at("options", "exactly one option must be correct"));
            }
            if is_multi && correct == 0 {
                return Err(at("options", "at least one option must be correct"));
            }
            if opts.iter().any(|o| o.text.len() > QUIZ_OPTION_MAX_BYTES) {
                return Err(at(
                    "options",
                    &format!("an option is over {QUIZ_OPTION_MAX_BYTES} bytes"),
                ));
            }
        }
        if let Some(answers) = &q.answers {
            if !(QUIZ_TYPED_ANSWERS_MIN..=QUIZ_TYPED_ANSWERS_MAX).contains(&answers.len()) {
                return Err(at(
                    "answers",
                    &format!(
                        "{QUIZ_TYPED_ANSWERS_MIN} to {QUIZ_TYPED_ANSWERS_MAX} answers required"
                    ),
                ));
            }
            if answers.iter().any(|a| {
                a.len() > QUIZ_LINE_MAX_BYTES || a.chars().count() > QUIZ_TYPED_ANSWER_MAX_CHARS
            }) {
                return Err(at("answers", "an answer is too long"));
            }
        }
        if let Some(items) = &q.items {
            if !(QUIZ_ORDER_ITEMS_MIN..=QUIZ_ORDER_ITEMS_MAX).contains(&items.len()) {
                return Err(at(
                    "items",
                    &format!("{QUIZ_ORDER_ITEMS_MIN} to {QUIZ_ORDER_ITEMS_MAX} items required"),
                ));
            }
            if items.iter().any(|a| a.len() > QUIZ_LINE_MAX_BYTES) {
                return Err(at(
                    "items",
                    &format!("an item is over {QUIZ_LINE_MAX_BYTES} bytes"),
                ));
            }
        }
        if let Some(decoys) = &q.decoys {
            let max = if is_order {
                QUIZ_ORDER_DECOYS_MAX
            } else {
                QUIZ_CLOZE_DECOYS_MAX
            };
            if decoys.len() > max {
                return Err(at("decoys", &format!("at most {max} decoys")));
            }
            if decoys.iter().any(|a| a.len() > QUIZ_LINE_MAX_BYTES) {
                return Err(at(
                    "decoys",
                    &format!("a decoy is over {QUIZ_LINE_MAX_BYTES} bytes"),
                ));
            }
            if !is_order {
                let mut seen = std::collections::HashSet::new();
                if !decoys.iter().all(|d| seen.insert(d.trim().to_lowercase())) {
                    return Err(at("decoys", "decoys must be distinct"));
                }
                let answers = cloze_gap_answers(&q.prompt);
                if decoys
                    .iter()
                    .any(|d| answers.contains(&d.trim().to_lowercase()))
                {
                    return Err(at("decoys", "a decoy must differ from every gap answer"));
                }
            }
        }
    }
    Ok(())
}

// ── Card ──────────────────────────────────────────────────────────────────────

/// A catalog a card belongs to, as returned in `CardDto::catalogs` by `GET /cards/{id}`,
/// `GET /catalogs/{id}/cards` (`list_cards`), and the `update_card` (`PATCH`) response.
/// Minimal on purpose — only what callers need to round-trip catalog membership through
/// `update_card`'s `catalog_ids`; any other fields the API sends per entry (e.g. `cardCount`)
/// are ignored by serde's default unknown-field handling.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CardCatalogRef {
    pub id: Uuid,
    /// `#[serde(default, skip_serializing_if = "Option::is_none")]`: a fixture or future API
    /// response that omits (or nulls) `name` still parses as `None` instead of failing the
    /// whole card fetch, and `None` is never serialized as an empty string that would look
    /// like a real, empty catalog name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(from = "CardDtoWire")]
pub struct CardDto {
    pub id: Uuid,
    pub version: i32,
    pub face: CardContent,
    pub back: CardContent,
    #[serde(rename = "orderNumber")]
    pub order_number: Option<i64>,
    /// Catalogs this card belongs to. `list_cards` (`GET /catalogs/{id}/cards`) now populates
    /// this with the same permission-filtered memberships as `get_card`/`update_card`.
    /// `None` = the endpoint did not report memberships (key omitted or explicitly `null`) —
    /// distinct from `Some(vec![])`, which means the card really has no catalog memberships.
    /// `#[serde(default)]` so a fixture or endpoint that omits the key entirely still
    /// deserializes instead of erroring (see issue #39); serde's `Option<T>` handling maps an
    /// explicit `null` to `None` the same way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalogs: Option<Vec<CardCatalogRef>>,
    /// The card's author quizzes (quizzes of an unknown type or malformed ones are skipped when
    /// reading; see `quizzes_skipped`). Empty and omitted when the card has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quizzes: Vec<AuthorQuiz>,
    /// How many stored quizzes could not be read (unknown type or malformed) and are missing
    /// from `quizzes`. When above zero, do not send `quizzes` back in `update_card`: the replace
    /// would delete them.
    #[serde(rename = "quizzesSkipped", default, skip_serializing_if = "is_zero")]
    pub quizzes_skipped: usize,
}

/// Wire shape of [`CardDto`]; quizzes are read leniently and the skipped ones counted.
#[derive(Deserialize)]
struct CardDtoWire {
    id: Uuid,
    version: i32,
    face: CardContent,
    back: CardContent,
    #[serde(rename = "orderNumber")]
    order_number: Option<i64>,
    #[serde(default)]
    catalogs: Option<Vec<CardCatalogRef>>,
    #[serde(default)]
    quizzes: Option<Vec<serde_json::Value>>,
}

impl From<CardDtoWire> for CardDto {
    fn from(w: CardDtoWire) -> Self {
        let (quizzes, quizzes_skipped) = parse_quizzes_lenient(w.quizzes.unwrap_or_default());
        Self {
            id: w.id,
            version: w.version,
            face: w.face,
            back: w.back,
            order_number: w.order_number,
            catalogs: w.catalogs,
            quizzes,
            quizzes_skipped,
        }
    }
}

/// Minimal card for resource injection (context).
#[derive(Debug, Serialize)]
pub struct CardSummary {
    pub id: Uuid,
    pub face_text: String,
    pub back_text: String,
}

impl From<CardDto> for CardSummary {
    fn from(c: CardDto) -> Self {
        Self {
            id: c.id,
            face_text: c.face.text,
            back_text: c.back.text,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CreateCardRequest {
    #[serde(rename = "catalogId", skip_serializing_if = "Option::is_none")]
    pub catalog_id: Option<Uuid>,
    pub face: CardContent,
    pub back: CardContent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quizzes: Option<Vec<AuthorQuiz>>,
}

#[derive(Debug, Serialize)]
pub struct UpdateCardRequest {
    /// All catalog IDs the card should belong to (replaces the memberships visible to the caller).
    /// Never send an empty list: the API moves the card to the default catalog (engramo-mcp#64);
    /// `tools::cards::parse_catalog_ids` rejects it before this request is built.
    #[serde(rename = "catalogIds")]
    pub catalog_ids: Vec<Uuid>,
    #[serde(rename = "orderNumber")]
    pub order_number: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<CardContentPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub back: Option<CardContentPatch>,
    /// PATCH: `None` = key omitted (keep), `Some([])` = clear, `Some(list)` = replace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quizzes: Option<Vec<AuthorQuiz>>,
    pub version: i32,
}

pub type CatalogWithCardsResponse = PagedResponse<CardDto>;

// ── Generate (catalog-with-cards batch) ──────────────────────────────────────

/// Single card input for [`CreateCatalogWithCardsApiRequest`].
#[derive(Debug, Serialize)]
pub struct CardInput {
    pub face: CardContent,
    pub back: CardContent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quizzes: Option<Vec<AuthorQuiz>>,
}

/// Request body for `POST /catalogs/with-cards`.
#[derive(Debug, Default, Serialize)]
pub struct CreateCatalogWithCardsApiRequest {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// UUID of a stored image asset for the catalog's cover — set this to a `media_id`
    /// returned by the `upload_media` tool. Never fabricate a UUID here.
    #[serde(rename = "imageId", skip_serializing_if = "Option::is_none")]
    pub image_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    #[serde(rename = "speakLangs", skip_serializing_if = "Option::is_none")]
    pub speak_langs: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub learn: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub levels: Option<Vec<String>>,
    pub cards: Vec<CardInput>,
}

/// Response from `POST /catalogs/with-cards`.
#[derive(Debug, Deserialize, Serialize)]
pub struct CatalogWithCardsCreatedDto {
    pub catalog: CatalogDto,
    #[serde(rename = "cardsCreated")]
    pub cards_created: usize,
}

// ── Learning ──────────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize, Serialize)]
pub struct LearningCardDto {
    pub id: Uuid,
    pub face: CardContent,
    pub back: CardContent,
    #[serde(rename = "nextReview")]
    pub next_review: Option<String>,
}

/// Minimal due-card for resource injection.
#[derive(Debug, Serialize)]
pub struct DueCardSummary {
    pub card_id: Uuid,
    pub face_text: String,
}

impl From<LearningCardDto> for DueCardSummary {
    fn from(c: LearningCardDto) -> Self {
        Self {
            card_id: c.id,
            face_text: c.face.text,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct LearningStats {
    pub due_count: i64,
    pub total_count: i64,
}

// ── Learning Paths ────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize, Serialize)]
pub struct LearningPathDto {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    pub version: i32,
    #[serde(rename = "isActive", default, skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
    #[serde(rename = "isDefault", default, skip_serializing_if = "Option::is_none")]
    pub is_default: Option<bool>,
    #[serde(
        rename = "catalogCount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub catalog_count: Option<i64>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct LearningPathDetailDto {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    pub version: i32,
    #[serde(rename = "isActive", default, skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
    #[serde(rename = "isDefault", default, skip_serializing_if = "Option::is_none")]
    pub is_default: Option<bool>,
    #[serde(
        rename = "catalogCount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub catalog_count: Option<i64>,
    pub catalogs: Option<Vec<CatalogDto>>,
}

/// Minimal learning path for resource injection.
#[derive(Debug, Serialize)]
pub struct LearningPathSummary {
    pub id: Uuid,
    pub name: String,
}

impl From<LearningPathDto> for LearningPathSummary {
    fn from(p: LearningPathDto) -> Self {
        Self {
            id: p.id,
            name: p.name,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CreateLearningPathRequest {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Request body for `PATCH /learning-paths/{id}`. Mirrors `UpdateCatalogRequest`: every field
/// but `version` is optional and omitted-if-`None` (the API treats an omitted field as "keep
/// current value" via `COALESCE`, not as "clear it"). `image_id` is deliberately left out,
/// consistent with `UpdateCatalogRequest` not carrying an image field either — add it later if
/// a caller actually needs to change a path's cover image via MCP.
#[derive(Debug, Serialize)]
pub struct UpdateLearningPathRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    pub version: i32,
}

// ── Search ────────────────────────────────────────────────────────────────────

/// A search hit's kind. `catalog`, `card` and `learning_path` (issue #49) are all
/// modeled explicitly. `Other` absorbs any future kind, or a casing drift, so one
/// unrecognized hit doesn't fail the whole array, while keeping the raw wire value
/// visible to the model instead of collapsing it into an opaque `"unknown"` (see
/// `test_global_search_result_decodes_learning_path_item_type` below).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchItemType {
    Catalog,
    Card,
    #[serde(rename = "learning_path")]
    LearningPath,
    /// Any kind this crate doesn't model yet; the raw wire value is kept for the model.
    #[serde(untagged)]
    Other(String),
}

/// Wire shape is camelCase (`itemType`, `id`, `title`, `subtitle`, `parentId`, …).
/// `parent_id` is the catalog UUID for a card hit. `rank`, `imageId` and `imageUrl`
/// (a signed URL) are intentionally unmodeled. Don't add `#[serde(alias)]`: a payload
/// carrying both keys is a duplicate-field error that fails the whole `/search` array
/// (issue #36; pinned by tests below).
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(deserialize = "camelCase"))]
pub struct GlobalSearchResult {
    pub id: Uuid,
    /// Hit kind: `Catalog` / `Card`, or `Other(raw)` for any value this crate doesn't model
    /// (see [`SearchItemType`]).
    pub item_type: Option<SearchItemType>,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub parent_id: Option<Uuid>,
}

// ── Media ─────────────────────────────────────────────────────────────────────

/// The API's `MediaDto` uses plain snake_case on the wire (no rename), so field names
/// here match it directly: `id`, `name`, `content_type`, `media_type`, `length`.
#[derive(Debug, Deserialize, Serialize)]
pub struct MediaDto {
    pub id: Uuid,
    pub name: Option<String>,
    pub content_type: Option<String>,
    pub media_type: Option<String>,
    pub length: Option<i64>,
}

/// Raw shape of `POST /media`'s response body: `{"media_ids": {"ids": [...]}}`.
/// We always upload exactly one file per call, so callers take the first id.
#[derive(Debug, Deserialize)]
pub struct UploadMediaResponseDto {
    pub media_ids: MediaIdsDto,
}

#[derive(Debug, Deserialize)]
pub struct MediaIdsDto {
    pub ids: Vec<Uuid>,
}

/// Result of the `upload_media` MCP tool — the new media's id, ready to attach via a
/// card's `audio_id`/`visual_id` or a catalog's `image_id`.
#[derive(Debug, Serialize)]
pub struct UploadMediaResult {
    pub media_id: Uuid,
}

// ── Paid AI (feature-flagged) ────────────────────────────────────────────────

/// Shared request body for card-scoped batch AI operations
/// (`POST /catalogs/tts`, `/catalogs/translate`, `/catalogs/dictionary`).
/// Exactly one of `catalog_id` / `card_id` must be set.
#[derive(Debug, Serialize)]
pub struct CardAiRequest {
    #[serde(rename = "catalogId", skip_serializing_if = "Option::is_none")]
    pub catalog_id: Option<Uuid>,
    #[serde(rename = "cardId", skip_serializing_if = "Option::is_none")]
    pub card_id: Option<Uuid>,
    /// BCP-47 language code, e.g. "en", "uk".
    pub lang: String,
}

/// Response body for card-scoped batch AI operations.
#[derive(Debug, Deserialize, Serialize)]
pub struct CardAiBatchResultDto {
    /// Number of cards that were updated (or, for TTS, accepted for async generation).
    pub updated: usize,
    /// IDs of the affected cards.
    pub card_ids: Vec<Uuid>,
}

/// Request body for `POST /ai-agent`.
#[derive(Debug, Serialize)]
pub struct AiChatRequest {
    #[serde(rename = "sessionId", skip_serializing_if = "Option::is_none")]
    pub session_id: Option<Uuid>,
    pub message: String,
}

/// Response body for `POST /ai-agent`.
#[derive(Debug, Deserialize, Serialize)]
pub struct AiChatResponseDto {
    #[serde(rename = "sessionId")]
    pub session_id: Uuid,
    pub text: String,
}

// ── Subscription ──────────────────────────────────────────────────────────────

/// Response of `GET /me/subscription` (camelCase on the wire). The plan's raw `limits` JSON
/// is not read: `GET /me/usage` reports the same limits per resource, already merged with
/// per-user overrides.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSubscriptionDto {
    /// The currently effective plan (e.g. `free`, `basic`, `professional`, `payg`).
    pub plan_id: String,
    pub plan_name: String,
    /// RFC 3339. When a pending/lapsed/deactivated plan is set, the dates describe that plan.
    pub starts_at: String,
    pub expires_at: Option<String>,
    /// A paid plan whose window hasn't started yet (`plan_id` is still the effective one).
    pub pending_plan_id: Option<String>,
    /// The most recent paid plan, now expired.
    pub lapsed_plan_id: Option<String>,
    /// A plan still inside its dates but switched off server-side.
    pub deactivated_plan_id: Option<String>,
    /// Features the effective plan unlocks (e.g. `ai_chat`, `tts_generate`).
    #[serde(default)]
    pub features: Vec<String>,
}

/// Response of `GET /me/usage` (snake_case on the wire).
#[derive(Debug, Deserialize, Serialize)]
pub struct UsageSummaryDto {
    pub plan_id: String,
    pub usage: Vec<UsageEntryDto>,
}

/// One resource of `GET /me/usage`. `limit` is `-1` for unlimited and `0` for "not part of
/// the plan". `window`, the `resets_at*` fields and `scope_id` are absent on API builds that
/// predate them, so they stay optional.
#[derive(Debug, Deserialize, Serialize)]
pub struct UsageEntryDto {
    pub resource_type: String,
    pub used: i64,
    pub limit: i64,
    pub used_daily: Option<i64>,
    pub limit_daily: Option<i64>,
    pub used_hourly: Option<i64>,
    pub limit_hourly: Option<i64>,
    /// `"absolute"` (lifetime) or `"monthly"`.
    pub window: Option<String>,
    pub resets_at: Option<String>,
    pub resets_at_daily: Option<String>,
    pub resets_at_hourly: Option<String>,
    /// `cards_per_catalog` only: the fullest catalog, whose count `used` reports.
    pub scope_id: Option<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_card_dto_non_array_quizzes_fails_the_card() {
        for bad in [
            serde_json::json!({}),
            serde_json::json!("x"),
            serde_json::json!(3),
        ] {
            let v = serde_json::json!({
                "id": Uuid::nil(), "version": 1, "orderNumber": null,
                "face": {"text": "f"}, "back": {"text": "b"},
                "quizzes": bad
            });
            assert!(serde_json::from_value::<CardDto>(v).is_err(), "{bad}");
        }
    }

    #[test]
    fn test_card_dto_counts_skipped_quizzes() {
        let v = serde_json::json!({
            "id": Uuid::nil(), "version": 1, "orderNumber": null,
            "face": {"text": "f"}, "back": {"text": "b"},
            "quizzes": [
                {"id": "00000000-0000-0000-0000-0000000000aa", "type": "typed_answer",
                 "prompt": "p", "answers": ["a"]},
                {"type": "image_occlusion", "prompt": "x"}
            ]
        });
        let card: CardDto = serde_json::from_value(v).unwrap();
        assert_eq!(card.quizzes.len(), 1);
        assert_eq!(card.quizzes_skipped, 1);
        let out = serde_json::to_value(&card).unwrap();
        assert_eq!(out["quizzesSkipped"], 1);
        assert_eq!(
            out["quizzes"][0]["id"],
            "00000000-0000-0000-0000-0000000000aa"
        );
    }

    #[test]
    fn test_card_dto_omits_quizzes_skipped_when_zero() {
        let v = serde_json::json!({
            "id": Uuid::nil(), "version": 1, "orderNumber": null,
            "face": {"text": "f"}, "back": {"text": "b"}
        });
        let card: CardDto = serde_json::from_value(v).unwrap();
        let out = serde_json::to_value(&card).unwrap();
        assert!(out.get("quizzesSkipped").is_none(), "{out}");
    }

    #[test]
    fn test_author_quiz_accepts_snake_case_aliases() {
        let q: AuthorQuiz = serde_json::from_value(serde_json::json!({
            "type": "typed_answer", "prompt": "p", "answers": ["a"],
            "case_sensitive": true, "format_version": 1
        }))
        .unwrap();
        assert_eq!(q.case_sensitive, Some(true));
        assert_eq!(q.format_version, Some(1));
        let out = serde_json::to_value(&q).unwrap();
        assert_eq!(out["caseSensitive"], true);
    }

    #[test]
    fn test_card_input_omits_quizzes_when_none() {
        let input = CardInput {
            face: CardContent::plain("q"),
            back: CardContent::plain("a"),
            quizzes: None,
        };
        let v = serde_json::to_value(&input).unwrap();
        assert!(!v.as_object().unwrap().contains_key("quizzes"), "{v}");
    }

    #[test]
    fn test_check_quizzes_rules() {
        let q =
            |v: serde_json::Value| -> Vec<AuthorQuiz> { vec![serde_json::from_value(v).unwrap()] };
        let ok = q(serde_json::json!({"type": "typed_answer", "prompt": "p", "answers": ["a"]}));
        assert!(check_quizzes(&ok).is_ok());
        let two_correct = q(serde_json::json!({"type": "single_choice", "prompt": "p",
            "options": [{"text": "a", "correct": true}, {"text": "b", "correct": true}]}));
        assert!(
            check_quizzes(&two_correct)
                .unwrap_err()
                .contains("quizzes[0].options")
        );
        let wrong_field = q(serde_json::json!({"type": "order", "prompt": "p", "answers": ["a"]}));
        assert!(check_quizzes(&wrong_field).is_err());
        let few_items = q(serde_json::json!({"type": "order", "prompt": "p", "items": ["a"]}));
        assert!(check_quizzes(&few_items).is_err());
        let empty_prompt =
            q(serde_json::json!({"type": "typed_answer", "prompt": " ", "answers": ["a"]}));
        assert!(check_quizzes(&empty_prompt).is_err());
        let many: Vec<AuthorQuiz> = (0..=QUIZ_MAX_PER_CARD).flat_map(|_| ok.clone()).collect();
        // Plan-dependent count limits are the API's call, not the client's.
        assert!(check_quizzes(&many).is_ok());
    }

    #[test]
    fn test_card_content_patch_omitted_keys_absent_and_null_serialized() {
        let patch: CardContentPatch = serde_json::from_value(serde_json::json!({
            "text": "hi",
            "audioId": null,
            "visualId": null,
            "visualType": null,
            "dictionary": {"a": "b"}
        }))
        .unwrap();
        let v = serde_json::to_value(&patch).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "text": "hi",
                "audioId": null,
                "visualId": null,
                "visualType": null,
                "dictionary": {"a": "b"}
            })
        );
        let obj = v.as_object().unwrap();
        assert!(!obj.contains_key("richText"));
        assert!(!obj.contains_key("style"));
    }

    #[test]
    fn test_markup_round_trips_any_format_string() {
        for fmt in ["markdown", "html", "future-fmt-9"] {
            let json = serde_json::json!({
                "text": "t",
                "markup": {"format": fmt, "formatVersion": 3, "source": "s\n\u{1F600}"}
            });
            let c: CardContent = serde_json::from_value(json.clone()).unwrap();
            let m = c.markup.as_ref().unwrap();
            assert_eq!((m.format.as_str(), m.format_version), (fmt, Some(3)));
            assert_eq!(serde_json::to_value(&c).unwrap(), json);
        }
    }

    #[test]
    fn test_markup_absent_version_and_absent_markup_stay_absent() {
        let c: CardContent = serde_json::from_value(serde_json::json!({
            "text": "t", "markup": {"format": "markdown", "source": "x"}
        }))
        .unwrap();
        let v = serde_json::to_value(&c).unwrap();
        assert!(
            !v["markup"]
                .as_object()
                .unwrap()
                .contains_key("formatVersion")
        );
        let plain = serde_json::to_value(CardContent::plain("t")).unwrap();
        assert!(!plain.as_object().unwrap().contains_key("markup"));
    }

    #[test]
    fn test_card_content_patch_markup_three_state() {
        let parse =
            |v: serde_json::Value| -> CardContentPatch { serde_json::from_value(v).unwrap() };
        assert!(parse(serde_json::json!({})).markup.is_none());
        assert_eq!(
            parse(serde_json::json!({"markup": null})).markup,
            Some(None)
        );
        let set = parse(serde_json::json!({
            "markup": {"format": "markdown", "formatVersion": 1, "source": "**a**"}
        }));
        assert_eq!(
            set.markup.as_ref().unwrap().as_ref().unwrap().source,
            "**a**"
        );
        assert_eq!(
            serde_json::to_value(parse(serde_json::json!({"markup": null}))).unwrap(),
            serde_json::json!({"markup": null})
        );
        assert!(set.unknown.is_empty());
    }

    #[test]
    fn test_card_content_patch_empty_serializes_to_empty_object() {
        let patch: CardContentPatch = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(serde_json::to_value(&patch).unwrap(), serde_json::json!({}));
    }

    fn clip(id: &str, start_ms: i64, end_ms: i64) -> YoutubeClip {
        YoutubeClip {
            video_id: id.to_string(),
            start_ms,
            end_ms,
        }
    }

    #[test]
    fn test_youtube_clip_serde_round_trip_uses_camel_case() {
        let c: CardContent = serde_json::from_value(serde_json::json!({
            "text": "hola",
            "youtube": {"videoId": "M7lc1UVf-VE", "startMs": 83200, "endMs": 86900},
            "youtubeStatus": "unavailable"
        }))
        .unwrap();
        assert_eq!(c.youtube, Some(clip("M7lc1UVf-VE", 83_200, 86_900)));
        assert_eq!(c.youtube_status.as_deref(), Some("unavailable"));
        let v = serde_json::to_value(c.youtube.as_ref().unwrap()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"videoId": "M7lc1UVf-VE", "startMs": 83200, "endMs": 86900})
        );
        // None is skipped entirely.
        let plain = serde_json::to_value(CardContent::plain("x")).unwrap();
        assert!(plain.get("youtube").is_none() && plain.get("youtubeStatus").is_none());
    }

    #[test]
    fn test_youtube_clip_validation_rules() {
        assert!(clip("abc_DEF-123", 0, 500).validate().is_ok());
        assert!(clip("abc_DEF-123", 1000, 31_000).validate().is_ok());
        for id in ["", "short", "twelve_chars", "bad id 1234", "ñññññññññññ"] {
            assert!(
                clip(id, 0, 1000)
                    .validate()
                    .unwrap_err()
                    .contains("videoId")
            );
        }
        assert!(
            clip("abc_DEF-123", 1000, 1000)
                .validate()
                .unwrap_err()
                .contains("startMs")
        );
        assert!(
            clip("abc_DEF-123", 2000, 1000)
                .validate()
                .unwrap_err()
                .contains("startMs")
        );
        assert!(
            clip("abc_DEF-123", -1, 1000)
                .validate()
                .unwrap_err()
                .contains("startMs")
        );
        assert!(
            clip("abc_DEF-123", 0, 499)
                .validate()
                .unwrap_err()
                .contains("length")
        );
        assert!(
            clip("abc_DEF-123", 0, 30_001)
                .validate()
                .unwrap_err()
                .contains("length")
        );
    }

    #[test]
    fn test_card_content_check_youtube_visual_type_only_and_invalid_clip() {
        let mut c = CardContent::plain("x");
        c.youtube = Some(clip("abc_DEF-123", 0, 1000));
        c.visual_type = Some(VisualType::Video);
        assert!(
            c.check_youtube()
                .unwrap_err()
                .contains("visualId/visualType")
        );
        let mut c = CardContent::plain("x");
        c.youtube = Some(clip("short", 0, 1000));
        assert!(c.check_youtube().unwrap_err().contains("videoId"));
    }

    #[test]
    fn test_card_content_patch_check_youtube_visual_type_operand() {
        let p: CardContentPatch = serde_json::from_value(serde_json::json!({
            "youtube": {"videoId": "M7lc1UVf-VE", "startMs": 0, "endMs": 1000},
            "visualType": "image"
        }))
        .unwrap();
        assert!(
            p.check_youtube()
                .unwrap_err()
                .contains("visualId/visualType")
        );
    }

    #[test]
    fn test_youtube_clip_validate_truncates_oversized_video_id() {
        let long = "x".repeat(5000);
        let e = clip(&long, 0, 1000).validate().unwrap_err();
        assert!(e.contains("5000-byte string"), "{e}");
        assert!(e.len() < 300, "{}", e.len());
    }

    #[test]
    fn test_card_content_check_youtube_rejects_visual() {
        let mut c = CardContent::plain("x");
        assert!(c.check_youtube().is_ok());
        c.youtube = Some(clip("abc_DEF-123", 0, 1000));
        assert!(c.check_youtube().is_ok());
        c.visual_id = Some("00000000-0000-0000-0000-000000000001".into());
        assert!(c.check_youtube().unwrap_err().contains("visualId"));
    }

    #[test]
    fn test_card_content_patch_youtube_null_omitted_set() {
        let parse =
            |v: serde_json::Value| -> CardContentPatch { serde_json::from_value(v).unwrap() };
        let omitted = parse(serde_json::json!({"text": "a"}));
        assert!(omitted.youtube.is_none());
        assert!(
            serde_json::to_value(&omitted)
                .unwrap()
                .get("youtube")
                .is_none()
        );

        let null = parse(serde_json::json!({"youtube": null}));
        assert_eq!(null.youtube, Some(None));
        assert_eq!(
            serde_json::to_value(&null).unwrap(),
            serde_json::json!({"youtube": null})
        );

        let set = parse(
            serde_json::json!({"youtube": {"videoId": "abc_DEF-123", "startMs": 0, "endMs": 1000}}),
        );
        assert_eq!(set.youtube, Some(Some(clip("abc_DEF-123", 0, 1000))));
    }

    #[test]
    fn test_card_content_patch_visual_pair_validation() {
        let parse =
            |v: serde_json::Value| -> CardContentPatch { serde_json::from_value(v).unwrap() };
        let id = "00000000-0000-0000-0000-000000000001";
        assert!(parse(serde_json::json!({})).check_visual_pair().is_ok());
        assert!(
            parse(serde_json::json!({"visualId": id, "visualType": "image"}))
                .check_visual_pair()
                .is_ok()
        );
        assert!(
            parse(serde_json::json!({"visualId": null, "visualType": null}))
                .check_visual_pair()
                .is_ok()
        );
        for bad in [
            serde_json::json!({"visualId": id}),
            serde_json::json!({"visualType": "image"}),
            serde_json::json!({"visualId": null}),
            serde_json::json!({"visualId": id, "visualType": null}),
        ] {
            let err = parse(bad).check_visual_pair().unwrap_err();
            assert!(err.contains("INVALID_VISUAL"), "{err}");
        }
    }

    #[test]
    fn test_card_content_unknown_keys_dropped_on_output() {
        let raw = serde_json::json!({
            "text": "t",
            "extraMedia": [{"id": "x"}],
            "math": {"a": 1}
        });
        let c: CardContent = serde_json::from_value(raw).unwrap();
        let out = serde_json::to_value(&c).unwrap();
        assert!(out.get("extraMedia").is_none(), "{out}");
        assert!(out.get("math").is_none(), "{out}");
        assert_eq!(out["text"], "t");
    }

    #[test]
    fn test_update_catalog_request_omits_image_id_when_none() {
        let req = UpdateCatalogRequest {
            name: Some("x".into()),
            description: None,
            tags: None,
            visibility: None,
            image_id: None,
            version: 1,
            ..Default::default()
        };
        let v = serde_json::to_value(&req).unwrap();
        assert!(v.get("imageId").is_none(), "{v}");
        let with = UpdateCatalogRequest {
            image_id: Some(Uuid::nil()),
            ..req
        };
        assert_eq!(
            serde_json::to_value(&with).unwrap()["imageId"],
            Uuid::nil().to_string()
        );
    }

    #[test]
    fn test_catalog_dto_image_id_absent_or_null_is_omitted_from_output() {
        for raw in [
            r#"{"id":"00000000-0000-0000-0000-000000000001","name":"X","version":1}"#,
            r#"{"id":"00000000-0000-0000-0000-000000000001","name":"X","version":1,"imageId":null}"#,
        ] {
            let dto: CatalogDto = serde_json::from_str(raw).unwrap();
            assert!(dto.image_id.is_none());
            assert!(!serde_json::to_string(&dto).unwrap().contains("imageId"));
        }
    }

    #[test]
    fn test_collaborator_change_serializes_level_and_null() {
        let id = Uuid::nil();
        let some = CollaboratorChange {
            user_id: id,
            access_level: Some(AccessLevel::Viewer),
        };
        assert_eq!(
            serde_json::to_value(&some).unwrap(),
            serde_json::json!({"userId": id, "accessLevel": "viewer"})
        );
        let none = CollaboratorChange {
            user_id: id,
            access_level: None,
        };
        let v = serde_json::to_value(&none).unwrap();
        assert!(v.as_object().unwrap().contains_key("accessLevel"));
        assert!(v["accessLevel"].is_null());
    }

    #[test]
    fn test_share_request_serializes_changes() {
        let req = ShareCatalogRequest {
            changes: vec![CollaboratorChange {
                user_id: Uuid::nil(),
                access_level: Some(AccessLevel::Editor),
            }],
        };
        assert_eq!(
            serde_json::to_value(&req).unwrap(),
            serde_json::json!({"changes": [{"userId": Uuid::nil(), "accessLevel": "editor"}]})
        );
    }

    #[test]
    fn test_collaborator_dto_deserializes_list_and_empty() {
        let id = Uuid::nil();
        let list: Vec<CollaboratorDto> =
            serde_json::from_value(serde_json::json!([{"userId": id, "accessLevel": "editor"}]))
                .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].user_id, id);
        assert_eq!(list[0].access_level, AccessLevel::Editor);
        let empty: Vec<CollaboratorDto> = serde_json::from_str("[]").unwrap();
        assert!(empty.is_empty());
        assert!(
            serde_json::from_value::<CollaboratorDto>(
                serde_json::json!({"userId": id, "accessLevel": "owner"})
            )
            .is_err()
        );
    }

    #[test]
    fn test_catalog_filter_wire_values() {
        assert_eq!(CatalogFilter::Own.as_str(), "own");
        assert_eq!(CatalogFilter::Shared.as_str(), "shared");
        assert_eq!(
            serde_json::to_value(CatalogFilter::Shared).unwrap(),
            serde_json::json!("shared")
        );
    }

    #[test]
    fn test_catalog_summary_from_dto() {
        let dto = CatalogDto {
            id: Uuid::new_v4(),
            name: "Rust".to_string(),
            description: Some("Rust cards".to_string()),
            tags: Some(vec!["programming".to_string()]),
            card_count: Some(42),
            visibility: Some("private".to_string()),
            version: 1,
            image_id: None,
            speaking_settings: None,
            classification: CatalogClassification::default(),
        };
        let summary: CatalogSummary = dto.into();
        assert_eq!(summary.name, "Rust");
        assert_eq!(summary.card_count, Some(42));
        // description and tags are NOT in the summary (no context bloat)
    }

    #[test]
    fn test_card_summary_strips_rich_text() {
        let dto = CardDto {
            quizzes: Vec::new(),
            quizzes_skipped: 0,
            id: Uuid::new_v4(),
            version: 1,
            face: CardContent {
                text: "What is ownership?".to_string(),
                rich_text: Some(vec![RichTextSpan {
                    text: "What is ownership?".to_string(),
                    style: Some(RichTextSpanStyle {
                        bold: Some(true),
                        ..Default::default()
                    }),
                }]),
                markup: None,
                style: None,
                dictionary: None,
                audio_id: None,
                visual_id: None,
                visual_type: None,
                youtube: None,
                youtube_status: None,
                tts: None,
            },
            back: CardContent::plain("Every value has one owner."),
            order_number: Some(1),
            catalogs: None,
        };
        let summary: CardSummary = dto.into();
        assert_eq!(summary.face_text, "What is ownership?");
        assert_eq!(summary.back_text, "Every value has one owner.");
        // rich_text is NOT in the summary
    }

    #[test]
    fn test_card_content_plain() {
        let c = CardContent::plain("Hello");
        assert_eq!(c.text, "Hello");
        assert!(c.rich_text.is_none());
        assert!(c.style.is_none());
        assert!(c.visual_id.is_none());
        assert!(c.visual_type.is_none());
    }

    #[test]
    fn test_card_content_visual_fields_round_trip() {
        let mut c = CardContent::plain("A card with a picture");
        c.visual_id = Some("3fa85f64-5717-4562-b3fc-2c963f66afa6".to_string());
        c.visual_type = Some(VisualType::Image);
        c.audio_id = Some("3fa85f64-5717-4562-b3fc-2c963f66afa7".to_string());

        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains("\"visualId\":\"3fa85f64-5717-4562-b3fc-2c963f66afa6\""));
        assert!(json.contains("\"visualType\":\"image\""));
        assert!(json.contains("\"audioId\":\"3fa85f64-5717-4562-b3fc-2c963f66afa7\""));

        let round_tripped: CardContent = serde_json::from_str(&json).unwrap();
        assert_eq!(round_tripped.visual_id, c.visual_id);
        assert_eq!(round_tripped.visual_type, Some(VisualType::Image));
        assert_eq!(round_tripped.audio_id, c.audio_id);
    }

    #[test]
    fn test_card_content_visual_fields_omitted_when_none() {
        let json = serde_json::to_string(&CardContent::plain("no media")).unwrap();
        assert!(!json.contains("visualId"));
        assert!(!json.contains("visualType"));
        assert!(!json.contains("audioId"));
    }

    #[test]
    fn test_create_catalog_request_serialization() {
        let req = CreateCatalogRequest {
            name: "Test".to_string(),
            description: None,
            tags: None,
            visibility: None,
            ..Default::default()
        };
        let json = serde_json::to_string(&req).unwrap();
        // None fields should be omitted
        assert!(!json.contains("description"));
        assert!(json.contains("\"name\":\"Test\""));
    }

    #[test]
    fn test_pagedresponse_deserialization() {
        let json = r#"{"data":[{"id":"00000000-0000-0000-0000-000000000001","name":"Rust","version":1}],"nextCursor":"abc"}"#;
        let resp: PagedResponse<CatalogDto> = serde_json::from_str(json).unwrap();
        assert_eq!(resp.data.len(), 1);
        assert_eq!(resp.data[0].name, "Rust");
        assert_eq!(resp.cursor, Some("abc".to_string()));
    }

    #[test]
    fn test_pagedresponse_serialization_uses_cursor_key() {
        // The output key stays `cursor` even though the wire's deserialize key is
        // `nextCursor` — the tools' `cursor` input parameter expects this name back.
        let resp = PagedResponse::<CatalogDto> {
            data: vec![],
            cursor: Some("abc".to_string()),
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"cursor\":\"abc\""), "{json}");
        assert!(!json.contains("nextCursor"), "{json}");
    }

    #[test]
    fn test_pagedresponse_stale_cursor_key_is_ignored_not_matched() {
        // `cursor` is `Option<String>`, so a strict (non-alias) rename to `nextCursor`
        // can't turn a wrong key into a hard deserialize error — serde treats a missing
        // Option field as `None`, same as before the fix. This is precisely why #34 went
        // undetected: the field silently defaulted instead of failing. The rename's value
        // is that only the *real* wire key (`nextCursor`) ever populates `cursor` with
        // `Some(_)` — asserted by `test_pagedresponse_deserialization` above — not that a
        // stale mock errors.
        let json = r#"{"data":[],"cursor":"abc"}"#;
        let resp: PagedResponse<CatalogDto> = serde_json::from_str(json).unwrap();
        assert_eq!(resp.cursor, None);
    }

    #[test]
    fn test_pagedresponsewithcount_deserialization_and_serialization() {
        let json = r#"{"data":[],"nextCursor":"xyz","total":42}"#;
        let resp: PagedResponseWithCount<CatalogDto> = serde_json::from_str(json).unwrap();
        assert_eq!(resp.cursor, Some("xyz".to_string()));
        assert_eq!(resp.total_count, 42);

        let out = serde_json::to_string(&resp).unwrap();
        assert!(out.contains("\"cursor\":\"xyz\""), "{out}");
        assert!(out.contains("\"total_count\":42"), "{out}");
    }

    #[test]
    fn test_global_search_result_deserializes_camel_case() {
        let json = r#"{"itemType":"card","id":"00000000-0000-0000-0000-000000000001",
            "title":"Ownership","subtitle":"Rust Basics",
            "parentId":"00000000-0000-0000-0000-000000000002"}"#;
        let result: GlobalSearchResult = serde_json::from_str(json).unwrap();
        assert_eq!(result.item_type, Some(SearchItemType::Card));
        assert_eq!(result.title.as_deref(), Some("Ownership"));
        assert_eq!(result.subtitle.as_deref(), Some("Rust Basics"));
        assert_eq!(
            result.parent_id,
            Some(Uuid::parse_str("00000000-0000-0000-0000-000000000002").unwrap())
        );
    }

    #[test]
    fn test_global_search_result_serializes_snake_case() {
        let r = GlobalSearchResult {
            id: Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap(),
            item_type: Some(SearchItemType::Card),
            title: Some("T".to_string()),
            subtitle: None,
            parent_id: Some(Uuid::parse_str("00000000-0000-0000-0000-000000000002").unwrap()),
        };
        let json = serde_json::to_string(&r).unwrap();
        assert!(json.contains("\"parent_id\""), "{json}");
        assert!(json.contains("\"item_type\""), "{json}");
        assert!(!json.contains("parentId"), "{json}");
        assert!(!json.contains("itemType"), "{json}");
    }

    /// An item type the backend adds later must not fail the whole array — it should
    /// decode to `Other` (preserving the raw wire value) instead of erroring.
    #[test]
    fn test_global_search_result_unknown_item_type_does_not_fail() {
        let json = r#"{"itemType":"quiz","id":"00000000-0000-0000-0000-000000000001"}"#;
        let result: GlobalSearchResult = serde_json::from_str(json).unwrap();
        assert_eq!(
            result.item_type,
            Some(SearchItemType::Other("quiz".to_string()))
        );
        let out = serde_json::to_string(&result.item_type).unwrap();
        assert_eq!(out, "\"quiz\"");
    }

    /// Extra, non-canonical keys alongside the canonical ones (e.g. a stray `name`/`type`
    /// from a different shape, or the signed `imageUrl` we never model) must be ignored by
    /// serde rather than overriding the canonical values — this is why we don't declare
    /// them as `#[serde(alias = ...)]`: an alias would make a payload carrying both keys
    /// a "duplicate field" error that fails the whole `/search` array.
    #[test]
    fn test_global_search_result_unknown_extra_keys_do_not_override_canonical_fields() {
        let json = r#"{"itemType":"card","id":"00000000-0000-0000-0000-000000000001",
            "title":"Ownership","name":"Something Else","type":"catalog",
            "parentId":"00000000-0000-0000-0000-000000000002",
            "imageUrl":"https://cdn.example.com/img.png"}"#;
        let result: GlobalSearchResult = serde_json::from_str(json).unwrap();
        assert_eq!(result.item_type, Some(SearchItemType::Card));
        assert_eq!(result.title.as_deref(), Some("Ownership"));
        assert_eq!(
            result.parent_id,
            Some(Uuid::parse_str("00000000-0000-0000-0000-000000000002").unwrap())
        );
    }

    /// Issue #49: once the backend starts returning `item_type: "learning_path"` rows from
    /// `search_global`, the whole `/search` array must still decode successfully rather than
    /// failing with a Decode error — the `Other` fallback on `SearchItemType` already covers
    /// this (see the doc comment above), so this is a targeted regression test for that exact
    /// row shape.
    #[test]
    fn test_global_search_result_decodes_learning_path_item_type() {
        let json = r#"{"itemType":"learning_path","id":"00000000-0000-0000-0000-000000000001",
            "title":"Spanish Basics","subtitle":"A short intro path"}"#;
        let result: GlobalSearchResult = serde_json::from_str(json).unwrap();
        assert_eq!(result.item_type, Some(SearchItemType::LearningPath));
        assert_eq!(result.title.as_deref(), Some("Spanish Basics"));
        // Round-trips back out for the tool's ok_json output.
        let out = serde_json::to_string(&result).unwrap();
        assert!(out.contains("\"learning_path\""), "{out}");
    }

    #[test]
    fn test_search_item_type_serializes_lowercase_and_other() {
        assert_eq!(
            serde_json::to_string(&SearchItemType::Catalog).unwrap(),
            "\"catalog\""
        );
        assert_eq!(
            serde_json::to_string(&SearchItemType::Card).unwrap(),
            "\"card\""
        );
        assert_eq!(
            serde_json::to_string(&SearchItemType::LearningPath).unwrap(),
            "\"learning_path\""
        );
        assert_eq!(
            serde_json::to_string(&SearchItemType::Other("quiz".to_string())).unwrap(),
            "\"quiz\""
        );
    }

    /// `rename_all = "lowercase"` is case-sensitive: a backend casing drift (e.g. "Card"
    /// instead of "card") falls to `Other`, not `Card` — this pins that behavior so a
    /// casing skew is visible in tool output instead of silently misclassified.
    #[test]
    fn test_search_item_type_is_case_sensitive_mixed_case_is_other() {
        let json = r#"{"itemType":"Card","id":"00000000-0000-0000-0000-000000000001"}"#;
        let r: GlobalSearchResult = serde_json::from_str(json).unwrap();
        assert_eq!(r.item_type, Some(SearchItemType::Other("Card".to_string())));
    }

    #[test]
    fn test_global_search_result_missing_title_is_none() {
        let json = r#"{"id":"00000000-0000-0000-0000-000000000001"}"#;
        let result: GlobalSearchResult = serde_json::from_str(json).unwrap();
        assert_eq!(result.title, None);
        assert_eq!(result.item_type, None);
    }

    #[test]
    fn test_global_search_result_null_title_is_none() {
        let json = r#"{"id":"00000000-0000-0000-0000-000000000001","title":null}"#;
        let result: GlobalSearchResult = serde_json::from_str(json).unwrap();
        assert_eq!(result.title, None);
    }

    /// `rank` and `imageId` are unmodeled extra keys, and `imageUrl` (a signed URL) is
    /// not modeled either — none of them can leak into serialized tool output even
    /// though the backend sends them.
    #[test]
    fn test_global_search_result_rank_and_image_url_never_reach_output() {
        let json = r#"{"itemType":"catalog","id":"00000000-0000-0000-0000-000000000001",
            "rank":0.42,"imageId":"00000000-0000-0000-0000-0000000000aa",
            "imageUrl":"https://cdn.example.com/img.png"}"#;
        let result: GlobalSearchResult = serde_json::from_str(json).unwrap();
        let out = serde_json::to_string(&result).unwrap();
        assert!(!out.contains("rank"), "{out}");
        assert!(!out.contains("image_id"), "{out}");
        assert!(!out.contains("imageId"), "{out}");
        assert!(!out.contains("image_url"), "{out}");
        assert!(!out.contains("imageUrl"), "{out}");
        assert!(!out.contains("cdn.example.com"), "{out}");
    }

    /// Pins current behavior: untagged `Other(String)` only absorbs strings — a
    /// non-string `itemType` (number, object, bool) fails the whole hit, and thus the
    /// whole `/search` array, even though the doc comment describes the fallback as
    /// tolerant. If this turns out to be the wrong tradeoff, that's a separate fix.
    #[test]
    fn test_global_search_result_non_string_item_type_is_rejected() {
        let json = r#"[{"itemType":5,"id":"00000000-0000-0000-0000-000000000001"}]"#;
        let r: Result<Vec<GlobalSearchResult>, _> = serde_json::from_str(json);
        assert!(
            r.is_err(),
            "non-string itemType must not silently decode: {r:?}"
        );
    }

    /// One `Other` hit alongside known `Catalog`/`Card` hits in the same array must not
    /// fail its neighbours.
    #[test]
    fn test_global_search_result_array_with_unknown_item_type_decodes_all_hits() {
        let json = r#"[
            {"itemType":"catalog","id":"00000000-0000-0000-0000-000000000001"},
            {"itemType":"quiz","id":"00000000-0000-0000-0000-000000000002"},
            {"itemType":"card","id":"00000000-0000-0000-0000-000000000003"}]"#;
        let v: Vec<GlobalSearchResult> = serde_json::from_str(json).unwrap();
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].item_type, Some(SearchItemType::Catalog));
        assert_eq!(v[1].item_type, Some(SearchItemType::Other("quiz".into())));
        assert_eq!(v[2].item_type, Some(SearchItemType::Card));
    }

    #[test]
    fn test_media_dto_deserializes_snake_case() {
        let json = r#"{"id":"00000000-0000-0000-0000-000000000001","name":"photo.jpg",
            "content_type":"image/jpeg","media_type":"image","length":1024}"#;
        let media: MediaDto = serde_json::from_str(json).unwrap();
        assert_eq!(media.name.as_deref(), Some("photo.jpg"));
        assert_eq!(media.content_type.as_deref(), Some("image/jpeg"));
        assert_eq!(media.media_type.as_deref(), Some("image"));
        assert_eq!(media.length, Some(1024));
    }

    #[test]
    fn test_card_ai_request_serialization_omits_none() {
        let req = CardAiRequest {
            catalog_id: Some(Uuid::nil()),
            card_id: None,
            lang: "uk".to_string(),
        };
        let json = serde_json::to_string(&req).unwrap();
        assert!(!json.contains("cardId"));
        assert!(json.contains("\"catalogId\""));
        assert!(json.contains("\"lang\":\"uk\""));
    }

    #[test]
    fn test_card_ai_batch_result_deserialization() {
        let json = r#"{"updated":2,"card_ids":["00000000-0000-0000-0000-000000000001"]}"#;
        let resp: CardAiBatchResultDto = serde_json::from_str(json).unwrap();
        assert_eq!(resp.updated, 2);
        assert_eq!(resp.card_ids.len(), 1);
    }

    #[test]
    fn test_ai_chat_request_serialization_omits_session_id_when_none() {
        let req = AiChatRequest {
            session_id: None,
            message: "hello".to_string(),
        };
        let json = serde_json::to_string(&req).unwrap();
        assert!(!json.contains("sessionId"));
        assert!(json.contains("\"message\":\"hello\""));
    }

    #[test]
    fn test_ai_chat_response_deserialization() {
        let json = r#"{"sessionId":"00000000-0000-0000-0000-000000000001","text":"hi there"}"#;
        let resp: AiChatResponseDto = serde_json::from_str(json).unwrap();
        assert_eq!(resp.text, "hi there");
    }

    /// Regression for issue #39 follow-up (F7): a `CardCatalogRef` entry that omits `name`
    /// must still parse, defaulting to `None` rather than failing the whole card fetch.
    #[test]
    fn test_card_catalog_ref_missing_name_defaults_to_none() {
        let r: CardCatalogRef =
            serde_json::from_str(r#"{"id":"00000000-0000-0000-0000-000000000001","cardCount":3}"#)
                .unwrap();
        assert_eq!(r.name, None);
    }

    /// Regression for issue #39 follow-up (F3/F7): an explicit `"catalogs": null` must
    /// decode to `None` — distinct from `Some(vec![])` — not fail the whole card.
    #[test]
    fn test_card_dto_null_catalogs_decodes_to_none() {
        let json = r#"{"id":"00000000-0000-0000-0000-000000000001","version":1,
            "face":{"text":"Q"},"back":{"text":"A"},"catalogs":null}"#;
        let card: CardDto = serde_json::from_str(json).unwrap();
        assert!(card.catalogs.is_none());
    }

    #[test]
    fn test_update_learning_path_request_omits_none_fields_but_keeps_version() {
        let req = UpdateLearningPathRequest {
            name: Some("New Name".to_string()),
            description: None,
            tags: None,
            visibility: None,
            version: 3,
        };
        let json = serde_json::to_string(&req).unwrap();
        assert!(json.contains("\"name\":\"New Name\""), "{json}");
        assert!(json.contains("\"version\":3"), "{json}");
        assert!(!json.contains("description"), "{json}");
        assert!(!json.contains("tags"), "{json}");
        assert!(!json.contains("visibility"), "{json}");
    }

    #[test]
    fn test_update_learning_path_request_serializes_all_fields_when_set() {
        let req = UpdateLearningPathRequest {
            name: Some("New Name".to_string()),
            description: Some("New description".to_string()),
            tags: Some(vec!["tag1".to_string()]),
            visibility: Some("public".to_string()),
            version: 1,
        };
        let json = serde_json::to_string(&req).unwrap();
        assert!(
            json.contains("\"description\":\"New description\""),
            "{json}"
        );
        assert!(json.contains("\"tags\":[\"tag1\"]"), "{json}");
        assert!(json.contains("\"visibility\":\"public\""), "{json}");
    }

    #[test]
    fn test_learning_stats_serialization() {
        let stats = LearningStats {
            due_count: 15,
            total_count: 200,
        };
        let json = serde_json::to_string(&stats).unwrap();
        assert!(json.contains("\"due_count\":15"));
        assert!(json.contains("\"total_count\":200"));
    }

    // ── RichTextSpan lenient deserialization (issue #37) ─────────────────────

    #[test]
    fn test_rich_text_span_flat_style_fields_deserialize_into_nested_style() {
        let json = r##"{"text":"gracias.","bold":true,"fontColor":"#27AE60"}"##;
        let span: RichTextSpan = serde_json::from_str(json).unwrap();
        assert_eq!(span.text, "gracias.");
        let style = span.style.expect("flat fields must populate style");
        assert_eq!(style.bold, Some(true));
        assert_eq!(style.font_color, Some("#27AE60".to_string()));
    }

    #[test]
    fn test_rich_text_span_nested_style_deserializes() {
        let json = r##"{"text":"gracias.","style":{"bold":true,"fontColor":"#27AE60"}}"##;
        let span: RichTextSpan = serde_json::from_str(json).unwrap();
        let style = span.style.expect("nested style must be preserved");
        assert_eq!(style.bold, Some(true));
        assert_eq!(style.font_color, Some("#27AE60".to_string()));
    }

    #[test]
    fn test_rich_text_span_nested_style_wins_over_flat_on_conflict() {
        let json = r#"{"text":"gracias.","bold":false,"style":{"bold":true}}"#;
        let span: RichTextSpan = serde_json::from_str(json).unwrap();
        let style = span.style.expect("style must be set");
        assert_eq!(
            style.bold,
            Some(true),
            "nested style.bold must win over the flat bold field"
        );
    }

    #[test]
    fn test_rich_text_span_no_styling_leaves_style_none() {
        let json = r#"{"text":"gracias."}"#;
        let span: RichTextSpan = serde_json::from_str(json).unwrap();
        assert!(span.style.is_none());
    }

    #[test]
    fn test_rich_text_span_superscript_subscript_round_trip() {
        let span = RichTextSpan {
            text: "x2".to_string(),
            style: Some(RichTextSpanStyle {
                superscript: Some(true),
                ..Default::default()
            }),
        };
        let json = serde_json::to_string(&span).unwrap();
        assert!(json.contains("\"superscript\":true"));
        let round_tripped: RichTextSpan = serde_json::from_str(&json).unwrap();
        assert_eq!(round_tripped.style.unwrap().superscript, Some(true));
    }

    #[test]
    fn test_rich_text_span_serializes_nested_style_only_no_flat_fields() {
        let span = RichTextSpan {
            text: "gracias.".to_string(),
            style: Some(RichTextSpanStyle {
                bold: Some(true),
                font_color: Some("#27AE60".to_string()),
                ..Default::default()
            }),
        };
        let json = serde_json::to_value(&span).unwrap();
        assert_eq!(json["style"]["bold"], serde_json::json!(true));
        assert_eq!(json["style"]["fontColor"], serde_json::json!("#27AE60"));
        // No top-level flat styling fields on the wire.
        assert!(json.get("bold").is_none());
        assert!(json.get("fontColor").is_none());
    }

    #[test]
    fn test_rich_text_span_every_flat_style_field_maps_to_its_own_nested_field() {
        let json = r#"{"text":"x","italic":true,"underline":false,"strikethrough":true,
            "superscript":false,"subscript":true,"fontSize":18,"fontFamily":"monospace"}"#;
        let span: RichTextSpan = serde_json::from_str(json).unwrap();
        let s = span.style.expect("style");
        assert_eq!(s.bold, None);
        assert_eq!(s.italic, Some(true));
        assert_eq!(s.underline, Some(false));
        assert_eq!(s.strikethrough, Some(true));
        assert_eq!(s.superscript, Some(false));
        assert_eq!(s.subscript, Some(true));
        assert_eq!(s.font_size, Some(18));
        assert_eq!(s.font_color, None);
        assert_eq!(s.font_family.as_deref(), Some("monospace"));
        // Serialize back: nested only, camelCase keys, subscript present.
        let v = serde_json::to_value(RichTextSpan {
            text: span.text,
            style: Some(s),
        })
        .unwrap();
        assert_eq!(v["style"]["subscript"], serde_json::json!(true));
        assert_eq!(v["style"]["fontSize"], serde_json::json!(18));
        assert!(v.get("subscript").is_none());
    }

    #[test]
    fn test_rich_text_span_flat_and_nested_disjoint_fields_are_merged() {
        let json = r##"{"text":"x","bold":true,"fontSize":20,
            "style":{"fontColor":"#E74C3C","fontSize":14}}"##;
        let span: RichTextSpan = serde_json::from_str(json).unwrap();
        let s = span.style.unwrap();
        assert_eq!(
            s.bold,
            Some(true),
            "flat-only field must survive alongside nested style"
        );
        assert_eq!(s.font_color.as_deref(), Some("#E74C3C"));
        assert_eq!(
            s.font_size,
            Some(14),
            "nested fontSize must win over flat on conflict"
        );
    }

    #[test]
    fn test_rich_text_span_wrong_typed_flat_field_is_rejected() {
        // Pins the current contract: a typed flat field with the wrong JSON type fails
        // deserialization of the whole span (and thus the whole tool call).
        let json = r#"{"text":"x","bold":"true"}"#;
        assert!(serde_json::from_str::<RichTextSpan>(json).is_err());
    }

    #[test]
    fn test_rich_text_span_explicit_null_style_is_none() {
        let span: RichTextSpan = serde_json::from_str(r#"{"text":"x","style":null}"#).unwrap();
        assert!(span.style.is_none());
    }

    #[test]
    fn test_rich_text_span_flat_false_is_kept_not_collapsed_to_none() {
        let span: RichTextSpan = serde_json::from_str(r#"{"text":"x","bold":false}"#).unwrap();
        assert_eq!(span.style.unwrap().bold, Some(false));
    }

    #[test]
    fn test_rich_text_span_missing_text_is_rejected() {
        assert!(serde_json::from_str::<RichTextSpan>(r#"{"bold":true}"#).is_err());
    }

    #[test]
    fn test_rich_text_span_schema_documents_nested_style_and_hides_flat_fields() {
        // The tool input schema (draft2020-12, deserialize contract) is derived from
        // RawRichTextSpan via #[serde(from = ...)] — assert on that schema directly.
        let schema = schemars::schema_for!(RawRichTextSpan);
        let value = serde_json::to_value(&schema).unwrap();
        let s = value.to_string();
        // The `text` description must carry the full anti-marker guidance (F1).
        assert!(s.contains("Verbatim contiguous segment"), "{s}");
        assert!(s.contains("CJK ideographs"), "{s}");
        assert!(!s.contains("Deprecated shorthand"), "{s}");
        // Top-level properties must be exactly `text` and `style` — the flat shorthand
        // fields must not be advertised as span properties (F2).
        let props = value["properties"].as_object().expect("properties object");
        let mut keys: Vec<&str> = props.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, vec!["style", "text"], "{value}");

        // Confirm this schema is actually what GenerateCardParams exposes to MCP clients.
        let params_schema = schemars::schema_for!(crate::tools::generate::GenerateCardParams);
        let params_s = serde_json::to_string(&params_schema).unwrap();
        assert!(params_s.contains("CJK ideographs"), "{params_s}");
    }

    fn catalog_json(extra: serde_json::Value) -> serde_json::Value {
        let mut v = serde_json::json!({
            "id": "00000000-0000-0000-0000-000000000001",
            "name": "Rust",
            "version": 1
        });
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        v
    }

    #[test]
    fn test_catalog_dto_deserializes_speaking_settings_language() {
        let dto: CatalogDto = serde_json::from_value(catalog_json(
            serde_json::json!({"speakingSettings": {"language": "es-ES"}}),
        ))
        .unwrap();
        assert_eq!(
            dto.speaking_settings.unwrap().language.as_deref(),
            Some("es-ES")
        );
    }

    #[test]
    fn test_catalog_dto_deserializes_empty_speaking_settings() {
        let dto: CatalogDto =
            serde_json::from_value(catalog_json(serde_json::json!({"speakingSettings": {}})))
                .unwrap();
        assert!(dto.speaking_settings.unwrap().is_empty());
    }

    #[test]
    fn test_catalog_dto_deserializes_without_speaking_settings() {
        let dto: CatalogDto = serde_json::from_value(catalog_json(serde_json::json!({}))).unwrap();
        assert!(dto.speaking_settings.is_none());
    }

    #[test]
    fn test_catalog_dto_serialization_omits_empty_speaking_settings() {
        for extra in [
            serde_json::json!({}),
            serde_json::json!({"speakingSettings": {}}),
            serde_json::json!({"speakingSettings": null}),
        ] {
            let dto: CatalogDto = serde_json::from_value(catalog_json(extra)).unwrap();
            let out = serde_json::to_value(&dto).unwrap();
            assert!(out.get("speakingSettings").is_none(), "{out}");
        }
    }

    #[test]
    fn test_catalog_dto_serialization_includes_speaking_settings_language() {
        let dto: CatalogDto = serde_json::from_value(catalog_json(
            serde_json::json!({"speakingSettings": {"language": "es-ES"}}),
        ))
        .unwrap();
        let out = serde_json::to_string(&dto).unwrap();
        assert!(
            out.contains(r#""speakingSettings":{"language":"es-ES"}"#),
            "{out}"
        );
    }

    fn update_req(s: Option<SpeakingSettingsUpdate>) -> serde_json::Value {
        serde_json::to_value(UpdateCatalogRequest {
            name: None,
            description: None,
            tags: None,
            visibility: None,
            image_id: None,
            version: 3,
            speaking_settings: s,
            ..Default::default()
        })
        .unwrap()
    }

    #[test]
    fn test_update_catalog_request_omits_speaking_settings_when_none() {
        assert!(update_req(None).get("speakingSettings").is_none());
    }

    #[test]
    fn test_update_catalog_request_serializes_null_language_to_turn_off() {
        let v = update_req(Some(SpeakingSettingsUpdate { language: None }));
        let ss = v.get("speakingSettings").expect("key present");
        assert!(ss.as_object().unwrap().contains_key("language"));
        assert!(ss["language"].is_null());
    }

    #[test]
    fn test_update_catalog_request_serializes_language() {
        let v = update_req(Some(SpeakingSettingsUpdate {
            language: Some("es-ES".to_string()),
        }));
        assert_eq!(
            v["speakingSettings"],
            serde_json::json!({"language": "es-ES"})
        );
    }

    #[test]
    fn test_catalog_dto_classification_round_trip() {
        let raw = r#"{"id":"00000000-0000-0000-0000-000000000001","name":"X","version":1,
            "speakLangs":["en"],"learn":["lang:es","medicine"],"levels":["A1","A2"]}"#;
        let dto: CatalogDto = serde_json::from_str(raw).unwrap();
        assert_eq!(dto.classification.front_languages, vec!["es"]);
        let v = serde_json::to_value(&dto).unwrap();
        assert_eq!(v["front_languages"], serde_json::json!(["es"]));
        assert_eq!(v["topics"], serde_json::json!(["medicine"]));
        assert_eq!(v["back_languages"], serde_json::json!(["en"]));
        assert_eq!(v["levels"], serde_json::json!(["A1", "A2"]));
        assert!(
            v.get("learn").is_none() && v.get("speakLangs").is_none(),
            "{v}"
        );
    }

    #[test]
    fn test_catalog_dto_without_classification_emits_no_keys() {
        for raw in [
            r#"{"id":"00000000-0000-0000-0000-000000000001","name":"X","version":1}"#,
            r#"{"id":"00000000-0000-0000-0000-000000000001","name":"X","version":1,
                "speakLangs":[],"learn":[],"levels":[]}"#,
        ] {
            let v = serde_json::to_value(serde_json::from_str::<CatalogDto>(raw).unwrap()).unwrap();
            for k in ["front_languages", "back_languages", "topics", "levels"] {
                assert!(v.get(k).is_none(), "{k} in {v}");
            }
        }
    }

    #[test]
    fn test_update_catalog_request_filter_fields() {
        let none = serde_json::to_value(UpdateCatalogRequest::default()).unwrap();
        for k in ["speakLangs", "learn", "levels"] {
            assert!(none.get(k).is_none(), "{k}");
        }
        let cleared = serde_json::to_value(UpdateCatalogRequest {
            speak_langs: Some(vec![]),
            learn: Some(vec![]),
            levels: Some(vec!["C1".into()]),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(cleared["learn"], serde_json::json!([]));
        assert_eq!(cleared["speakLangs"], serde_json::json!([]));
        assert_eq!(cleared["levels"], serde_json::json!(["C1"]));
    }

    #[test]
    fn test_create_with_cards_request_filter_fields() {
        let none = serde_json::to_value(CreateCatalogWithCardsApiRequest::default()).unwrap();
        for k in ["speakLangs", "learn", "levels"] {
            assert!(none.get(k).is_none(), "{k}");
        }
        let v = serde_json::to_value(CreateCatalogWithCardsApiRequest {
            learn: Some(vec!["lang:es".into()]),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v["learn"], serde_json::json!(["lang:es"]));
    }

    #[test]
    fn test_catalog_filter_public() {
        assert_eq!(CatalogFilter::Public.as_str(), "public");
        let f: CatalogFilter = serde_json::from_str("\"public\"").unwrap();
        assert_eq!(f, CatalogFilter::Public);
    }

    // ── Author quizzes (R2a/R2b) ──────────────────────────────────────────────────

    fn quiz_json(kind: &str) -> serde_json::Value {
        match kind {
            "single_choice" => serde_json::json!({
                "id": "00000000-0000-0000-0000-0000000000aa",
                "type": "single_choice",
                "formatVersion": 1,
                "prompt": "Mi hermano **ha escrito** un correo.",
                "explanation": "*ha escrito* = написав",
                "options": [
                    {"text": "Мій брат написав листа.", "correct": true},
                    {"text": "Моя сестра написала листа.", "correct": false}
                ]
            }),
            "order" => serde_json::json!({
                "type": "order",
                "prompt": "Мій брат написав листа.",
                "items": ["Mi", "hermano", "ha", "escrito"],
                "decoys": ["escribido"]
            }),
            "multi_choice" => serde_json::json!({
                "type": "multi_choice",
                "prompt": "Select all that apply.",
                "options": [
                    {"text": "a", "correct": true},
                    {"text": "b", "correct": true},
                    {"text": "c", "correct": false}
                ]
            }),
            "true_false" => serde_json::json!({
                "type": "true_false",
                "prompt": "`main` waits for spawned threads.",
                "answer": false,
                "explanation": "It does not."
            }),
            "cloze" => serde_json::json!({
                "type": "cloze",
                "prompt": "Mi hermano {{c1::ha escrito::verbo}} un {{c2::correo}}."
            }),
            "match" => serde_json::json!({
                "type": "match",
                "prompt": "Match.",
                "pairs": [
                    {"left": "hermano", "right": "брат"},
                    {"left": "hermana", "right": "сестра"}
                ]
            }),
            _ => serde_json::json!({
                "type": "typed_answer",
                "prompt": "Мій брат написав листа.",
                "answers": ["Mi hermano ha escrito.", "Mi hermano escribió."],
                "caseSensitive": true
            }),
        }
    }

    #[test]
    fn test_quiz_type_wire_names_match_documented_constants() {
        let names: Vec<String> = [
            QuizType::SingleChoice,
            QuizType::Order,
            QuizType::TypedAnswer,
            QuizType::MultiChoice,
            QuizType::TrueFalse,
            QuizType::Cloze,
            QuizType::Match,
        ]
        .iter()
        .map(|t| {
            serde_json::to_value(t)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
        assert_eq!(names, QUIZ_TYPES);
    }

    #[test]
    fn test_author_quiz_round_trips_each_supported_type_with_camel_case_wire_names() {
        for kind in QUIZ_TYPES {
            let wire = quiz_json(kind);
            let quiz: AuthorQuiz = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(&quiz).unwrap(), wire, "{kind}");
        }
    }

    #[test]
    fn test_author_quiz_omits_unset_fields_and_has_no_nulls() {
        let quiz: AuthorQuiz = serde_json::from_value(serde_json::json!({
            "type": "typed_answer", "prompt": "p", "answers": ["a"]
        }))
        .unwrap();
        let wire = serde_json::to_value(&quiz).unwrap();
        assert_eq!(
            wire,
            serde_json::json!({"type": "typed_answer", "prompt": "p", "answers": ["a"]})
        );
    }

    #[test]
    fn test_author_quiz_unknown_type_is_rejected_on_write() {
        let r = serde_json::from_value::<AuthorQuiz>(
            serde_json::json!({"type": "bogus", "prompt": "p"}),
        );
        assert!(r.is_err());
    }

    #[test]
    fn test_check_quizzes_new_types() {
        let q =
            |v: serde_json::Value| -> Vec<AuthorQuiz> { vec![serde_json::from_value(v).unwrap()] };
        for kind in ["multi_choice", "true_false", "cloze", "match"] {
            assert!(check_quizzes(&q(quiz_json(kind))).is_ok(), "{kind}");
        }
        let none_correct = q(serde_json::json!({"type": "multi_choice", "prompt": "p",
            "options": [{"text": "a", "correct": false}, {"text": "b", "correct": false}]}));
        assert!(
            check_quizzes(&none_correct)
                .unwrap_err()
                .contains("at least one")
        );
        let tf_no_answer = q(serde_json::json!({"type": "true_false", "prompt": "p"}));
        assert!(check_quizzes(&tf_no_answer).unwrap_err().contains("answer"));
        let stray_answer = q(serde_json::json!({"type": "order", "prompt": "p",
            "items": ["a", "b"], "answer": true}));
        assert!(check_quizzes(&stray_answer).is_err());
        let one_pair = q(serde_json::json!({"type": "match", "prompt": "p",
            "pairs": [{"left": "a", "right": "b"}]}));
        assert!(check_quizzes(&one_pair).unwrap_err().contains("pairs"));
        let no_pairs = q(serde_json::json!({"type": "match", "prompt": "p"}));
        assert!(check_quizzes(&no_pairs).is_err());
        let no_gaps = q(serde_json::json!({"type": "cloze", "prompt": "no gaps {{cat}} here"}));
        assert!(check_quizzes(&no_gaps).unwrap_err().contains("gaps"));
        let eleven = "{{c1::a}} ".repeat(11);
        let too_many = q(serde_json::json!({"type": "cloze", "prompt": eleven}));
        assert!(check_quizzes(&too_many).is_err());
        let ten = "{{c1::a}} ".repeat(10);
        assert!(check_quizzes(&q(serde_json::json!({"type": "cloze", "prompt": ten}))).is_ok());
    }

    #[test]
    fn test_check_quizzes_cloze_decoys_and_order_limit() {
        let q =
            |v: serde_json::Value| -> Vec<AuthorQuiz> { vec![serde_json::from_value(v).unwrap()] };
        let cloze = |decoys: serde_json::Value| {
            q(serde_json::json!({"type": "cloze",
                "prompt": "A {{c1::Perro::animal}} y un {{c2::gato}}.", "decoys": decoys}))
        };
        assert!(check_quizzes(&cloze(serde_json::json!(["a", "b", "c", "d", "e", "f"]))).is_ok());
        assert!(check_quizzes(&cloze(serde_json::json!([]))).is_ok());
        let e = check_quizzes(&cloze(serde_json::json!([
            "a", "b", "c", "d", "e", "f", "g"
        ])))
        .unwrap_err();
        assert!(e.contains("at most 6 decoys"), "{e}");
        let e = check_quizzes(&cloze(serde_json::json!(["a", "A"]))).unwrap_err();
        assert!(e.contains("distinct"), "{e}");
        let e = check_quizzes(&cloze(serde_json::json!(["x", "PERRO"]))).unwrap_err();
        assert!(e.contains("differ from every gap answer"), "{e}");
        let e = check_quizzes(&cloze(serde_json::json!([
            "x".repeat(QUIZ_LINE_MAX_BYTES + 1)
        ])))
        .unwrap_err();
        assert!(e.contains("over"), "{e}");
        let on_single = q(serde_json::json!({"type": "typed_answer", "prompt": "p",
            "answers": ["a"], "decoys": ["x"]}));
        assert!(
            check_quizzes(&on_single)
                .unwrap_err()
                .contains("order and cloze only")
        );
        let order5 = q(serde_json::json!({"type": "order", "prompt": "p",
            "items": ["a", "b"], "decoys": ["1", "2", "3", "4", "5"]}));
        assert!(
            check_quizzes(&order5)
                .unwrap_err()
                .contains("at most 4 decoys")
        );
    }

    #[test]
    fn test_author_quiz_audio_serde_and_lenient_read() {
        let base = |extra: serde_json::Value| {
            let mut v =
                serde_json::json!({"type": "typed_answer", "prompt": "p", "answers": ["a"]});
            v.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            v
        };
        let none: AuthorQuiz = serde_json::from_value(base(serde_json::json!({}))).unwrap();
        assert_eq!(none.audio, None);
        assert!(serde_json::to_value(&none).unwrap().get("audio").is_none());
        for (wire, want) in [("face", QuizAudio::Face), ("back", QuizAudio::Back)] {
            let wire_json = base(serde_json::json!({"audio": wire}));
            let q: AuthorQuiz = serde_json::from_value(wire_json.clone()).unwrap();
            assert_eq!(q.audio, Some(want));
            assert_eq!(serde_json::to_value(&q).unwrap(), wire_json);
        }
        // Unknown or null audio does not drop the quiz when reading.
        let q: AuthorQuiz =
            serde_json::from_value(base(serde_json::json!({"audio": "both"}))).unwrap();
        assert_eq!(q.audio, None);
        let q: AuthorQuiz =
            serde_json::from_value(base(serde_json::json!({"audio": null}))).unwrap();
        assert_eq!(q.audio, None);
        let (quizzes, skipped) = parse_quizzes_lenient(vec![base(serde_json::json!({"audio": 7}))]);
        assert_eq!((quizzes.len(), skipped), (1, 0));
    }

    #[test]
    fn test_check_quizzes_multi_choice_options_presence_and_count() {
        let q =
            |v: serde_json::Value| -> Vec<AuthorQuiz> { vec![serde_json::from_value(v).unwrap()] };
        let e = check_quizzes(&q(
            serde_json::json!({"type": "multi_choice", "prompt": "p"}),
        ))
        .unwrap_err();
        assert!(
            e.contains("quizzes[0].options") && e.contains("multi_choice"),
            "{e}"
        );
        let two =
            serde_json::json!([{"text": "a", "correct": true}, {"text": "b", "correct": false}]);
        let e = check_quizzes(&q(serde_json::json!({"type": "true_false", "prompt": "p",
            "answer": true, "options": two})))
        .unwrap_err();
        assert!(e.contains("quizzes[0].options"), "{e}");
        let e = check_quizzes(&q(
            serde_json::json!({"type": "cloze", "prompt": "{{c1::x}}",
            "options": two}),
        ))
        .unwrap_err();
        assert!(e.contains("quizzes[0].options"), "{e}");
        let one = serde_json::json!([{"text": "a", "correct": true}]);
        let e = check_quizzes(&q(
            serde_json::json!({"type": "multi_choice", "prompt": "p", "options": one}),
        ))
        .unwrap_err();
        assert!(e.contains("options required"), "{e}");
        let seven: Vec<_> = (0..=QUIZ_OPTIONS_MAX)
            .map(|i| serde_json::json!({"text": i.to_string(), "correct": true}))
            .collect();
        assert!(
            check_quizzes(&q(
                serde_json::json!({"type": "multi_choice", "prompt": "p", "options": seven})
            ))
            .is_err()
        );
        let all =
            serde_json::json!([{"text": "a", "correct": true}, {"text": "b", "correct": true}]);
        assert!(
            check_quizzes(&q(
                serde_json::json!({"type": "multi_choice", "prompt": "p", "options": all})
            ))
            .is_ok()
        );
    }

    #[test]
    fn test_check_quizzes_match_pairs_bounds_and_side_caps() {
        let q =
            |v: serde_json::Value| -> Vec<AuthorQuiz> { vec![serde_json::from_value(v).unwrap()] };
        let pair = |l: &str, r: &str| serde_json::json!({"left": l, "right": r});
        let e = check_quizzes(&q(
            serde_json::json!({"type": "typed_answer", "prompt": "p",
            "answers": ["a"], "pairs": [pair("a", "b"), pair("c", "d")]}),
        ))
        .unwrap_err();
        assert!(e.contains("quizzes[0].pairs"), "{e}");
        let n = |k: usize| -> Vec<_> {
            (0..k)
                .map(|i| pair(&format!("l{i}"), &format!("r{i}")))
                .collect()
        };
        assert!(
            check_quizzes(&q(
                serde_json::json!({"type": "match", "prompt": "p", "pairs": n(QUIZ_MATCH_PAIRS_MAX)})
            ))
            .is_ok()
        );
        let e = check_quizzes(&q(
            serde_json::json!({"type": "match", "prompt": "p", "pairs": n(QUIZ_MATCH_PAIRS_MAX + 1)}),
        ))
        .unwrap_err();
        assert!(e.contains("pairs required"), "{e}");
        let long = "x".repeat(QUIZ_LINE_MAX_BYTES + 1);
        let at_cap = "x".repeat(QUIZ_LINE_MAX_BYTES);
        for pairs in [
            vec![pair(&long, "b"), pair("c", "d")],
            vec![pair("a", &long), pair("c", "d")],
        ] {
            let e = check_quizzes(&q(
                serde_json::json!({"type": "match", "prompt": "p", "pairs": pairs}),
            ))
            .unwrap_err();
            assert!(e.contains("a side is over"), "{e}");
        }
        assert!(
            check_quizzes(&q(serde_json::json!({"type": "match", "prompt": "p",
                "pairs": [pair(&at_cap, &at_cap), pair("c", "d")]})))
            .is_ok()
        );
    }

    #[test]
    fn test_count_cloze_gaps_edge_cases() {
        assert_eq!(count_cloze_gaps(""), 0);
        assert_eq!(count_cloze_gaps("{{c"), 0);
        assert_eq!(count_cloze_gaps("{{c::x}}"), 0);
        assert_eq!(count_cloze_gaps("{{c1x}}"), 0);
        assert_eq!(count_cloze_gaps("{{c1:x}}"), 0);
        assert_eq!(count_cloze_gaps("{{c12::x}}"), 1);
        assert_eq!(count_cloze_gaps("{{c0::x}}"), 0);
        assert_eq!(count_cloze_gaps("{{c100::x}}"), 0);
        assert_eq!(count_cloze_gaps("{{c1::a::hint}} {{c2::b}}"), 2);
        assert_eq!(
            count_cloze_gaps("Мій {{c1::брат}} 写 {{c2::信::підказка}}。"),
            2
        );
        assert_eq!(
            count_cloze_gaps("```rust\nthread::{{c1::spawn}}(f);\n```"),
            1
        );
    }

    #[test]
    fn test_update_card_request_quizzes_patch_absent_empty_and_list() {
        let base = |quizzes| UpdateCardRequest {
            catalog_ids: vec![Uuid::nil()],
            order_number: 1,
            face: None,
            back: None,
            quizzes,
            version: 3,
        };
        // absent = keep: the key is not sent
        let v = serde_json::to_value(base(None)).unwrap();
        assert!(!v.as_object().unwrap().contains_key("quizzes"), "{v}");
        // [] = clear
        let v = serde_json::to_value(base(Some(vec![]))).unwrap();
        assert_eq!(v["quizzes"], serde_json::json!([]));
        // list = replace; an id sent back is kept
        let keep: AuthorQuiz = serde_json::from_value(quiz_json("single_choice")).unwrap();
        let new: AuthorQuiz = serde_json::from_value(quiz_json("order")).unwrap();
        let v = serde_json::to_value(base(Some(vec![keep, new]))).unwrap();
        assert_eq!(v["quizzes"].as_array().unwrap().len(), 2);
        assert_eq!(
            v["quizzes"][0]["id"],
            "00000000-0000-0000-0000-0000000000aa"
        );
        assert!(v["quizzes"][1].get("id").is_none(), "{v}");
    }

    #[test]
    fn test_create_requests_omit_quizzes_when_none() {
        let req = CreateCardRequest {
            catalog_id: None,
            face: CardContent::plain("q"),
            back: CardContent::plain("a"),
            quizzes: None,
        };
        let v = serde_json::to_value(&req).unwrap();
        assert!(!v.as_object().unwrap().contains_key("quizzes"));
        let quiz: AuthorQuiz = serde_json::from_value(quiz_json("order")).unwrap();
        let input = CardInput {
            face: CardContent::plain("q"),
            back: CardContent::plain("a"),
            quizzes: Some(vec![quiz]),
        };
        let v = serde_json::to_value(&input).unwrap();
        assert_eq!(v["quizzes"][0]["type"], "order");
    }

    #[test]
    fn test_card_dto_reads_the_four_author_only_types() {
        let card: CardDto = serde_json::from_value(serde_json::json!({
            "id": Uuid::nil(), "version": 1,
            "face": {"text": "f"}, "back": {"text": "b"},
            "quizzes": [
                quiz_json("multi_choice"), quiz_json("true_false"),
                quiz_json("cloze"), quiz_json("match")
            ]
        }))
        .unwrap();
        assert_eq!(card.quizzes.len(), 4);
        assert_eq!(card.quizzes_skipped, 0);
        assert_eq!(card.quizzes[1].answer, Some(false));
    }

    #[test]
    fn test_card_dto_reads_quizzes_and_skips_unknown_types() {
        let card: CardDto = serde_json::from_value(serde_json::json!({
            "id": Uuid::nil(), "version": 1,
            "face": {"text": "f"}, "back": {"text": "b"},
            "quizzes": [
                quiz_json("single_choice"),
                {"id": Uuid::nil(), "type": "image_occlusion", "prompt": "p"},
                {"type": "single_choice"},
                quiz_json("typed_answer")
            ]
        }))
        .unwrap();
        assert_eq!(card.quizzes.len(), 2);
        assert_eq!(card.quizzes[0].quiz_type, QuizType::SingleChoice);
        assert_eq!(
            card.quizzes[0].id,
            Some(Uuid::parse_str("00000000-0000-0000-0000-0000000000aa").unwrap())
        );
        assert_eq!(card.quizzes[1].quiz_type, QuizType::TypedAnswer);
        let out = serde_json::to_value(&card).unwrap();
        assert_eq!(out["quizzes"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn test_card_dto_quizzes_absent_or_null_is_empty_and_not_serialized() {
        for extra in [serde_json::json!({}), serde_json::json!({"quizzes": null})] {
            let mut v = serde_json::json!({
                "id": Uuid::nil(), "version": 1,
                "face": {"text": "f"}, "back": {"text": "b"}
            });
            v.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let card: CardDto = serde_json::from_value(v).unwrap();
            assert!(card.quizzes.is_empty());
            let out = serde_json::to_value(&card).unwrap();
            assert!(!out.as_object().unwrap().contains_key("quizzes"), "{out}");
        }
    }
}
