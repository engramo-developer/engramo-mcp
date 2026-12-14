//! `parse_youtube_captions`: a pure, offline tool that turns caption text (SRT, VTT or text
//! copied from YouTube's transcript panel) into numbered, timed clips. It never fetches
//! YouTube and never calls the EngrAmo API; see `crate::youtube` for the segmenter.

use rmcp::{
    ErrorData, handler::server::wrapper::Parameters, model::CallToolResult, schemars, tool,
    tool_router,
};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use tokio::sync::Semaphore;

use crate::dto::{CardContent, RichTextSpan, YoutubeClip as CardYoutubeClip};
use crate::server::{EngramoMcpServer, check_card_youtube};
use crate::tools::catalogs::{err_result, ok_json};
use crate::tools::generate::{CardInputParams, GenerateCatalogWithCardsParams, MAX_BATCH_CARDS};
use crate::youtube::segmenter::{
    CaptionFormat, MAX_INPUT_CHARS, SegmentOptions, SegmentWarning, SplitBy, segment_captions,
};
use crate::youtube::{extract_video_id, parse_time_ms};

/// Maximum accepted size of the `captions` parameter, in bytes (same 2 MB figure as the
/// segmenter's char cap, so the segmenter's own truncation is never reached from the tool).
pub(crate) const MAX_CAPTIONS_BYTES: usize = MAX_INPUT_CHARS;

/// Maximum clips returned per call (web default); applied AFTER the from/to filter.
const MAX_CLIPS: usize = 200;

/// Max concurrent caption parses (each holds tens of MB on a 2 MB input).
const PARSE_CONCURRENCY: usize = 2;
static PARSE_PERMITS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(PARSE_CONCURRENCY));

#[derive(Debug, Clone, Copy, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CaptionsFormat {
    #[default]
    Auto,
    Srt,
    Vtt,
    Panel,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CaptionsSplit {
    /// Default, same as the web wizard.
    #[default]
    Line,
    Sentence,
    Auto,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ParseYoutubeCaptionsParams {
    #[schemars(
        description = "YouTube video URL (watch?v=, youtu.be/, shorts/, embed/, m.youtube.com, extra \
        query params such as t= are fine) or a bare 11-character video id."
    )]
    pub video: String,
    #[schemars(
        description = "The caption text: SRT, WebVTT, or text copied from YouTube's 'Show transcript' \
        panel. Max 2 MB."
    )]
    pub captions: String,
    #[schemars(
        description = "Caption format: 'auto' (default, detected), 'srt', 'vtt' or 'panel' (YouTube \
        transcript panel text)."
    )]
    pub format: Option<CaptionsFormat>,
    #[schemars(
        description = "How to cut clips: 'line' (default; each caption line is a clip), 'sentence' \
        (join cues until sentence punctuation) or 'auto' (picks 'line' for YouTube automatic \
        captions that have no punctuation, else 'sentence')."
    )]
    pub split: Option<CaptionsSplit>,
    #[schemars(
        description = "Optional start of the range to keep: 'm:ss', 'h:mm:ss' or plain seconds \
        (e.g. '90'). A clip is kept only if it lies fully inside [from, to]."
    )]
    pub from: Option<String>,
    #[schemars(
        description = "Optional end of the range to keep: 'm:ss', 'h:mm:ss' or plain seconds. A clip \
        is kept only if it lies fully inside [from, to]. Must be greater than from."
    )]
    pub to: Option<String>,
}

/// One clip of `generate_youtube_catalog`: times from `parse_youtube_captions`, text in the
/// video's language, translation in the learner's language.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[schemars(transform = require_clip_text_fields)]
pub struct YoutubeCatalogClipParams {
    #[schemars(
        description = "Clip start in ms, exactly as returned by parse_youtube_captions (startMs)."
    )]
    #[serde(alias = "startMs")]
    pub start_ms: i64,
    #[schemars(
        description = "Clip end in ms, exactly as returned by parse_youtube_captions (endMs). \
        endMs - startMs must be 500..=30000."
    )]
    #[serde(alias = "endMs")]
    pub end_ms: i64,
    #[schemars(
        description = "The spoken line, in the video's language (the clip's caption text). \
        Required, not blank."
    )]
    #[serde(default)]
    pub text: String,
    #[schemars(description = "Your translation of text into back_language. Required, not blank.")]
    #[serde(default)]
    pub translation: String,
    #[schemars(
        description = "Optional word-level dictionary for the line (lowercased source word -> \
        translation); see engramo://card-schema."
    )]
    pub dictionary: Option<std::collections::HashMap<String, String>>,
    #[schemars(
        description = "Optional styled spans for the card front (e.g. highlight an idiom). Spans must \
        partition `text` exactly: each span.text a verbatim piece of `text`, no gaps, their \
        concatenation == text. Styling goes under a nested `style` object, e.g. \
        {\"text\":\"all of a sudden\",\"style\":{\"bold\":true,\"fontColor\":\"#27AE60\"}}. \
        Spans that do not match `text` are dropped (the card keeps plain text). Omit if no styling."
    )]
    #[serde(alias = "richText")]
    pub rich_text: Option<Vec<RichTextSpan>>,
    #[schemars(
        description = "Optional styled spans for the card back, same rules as rich_text but \
        partitioning `translation`."
    )]
    #[serde(alias = "translationRichText")]
    pub translation_rich_text: Option<Vec<RichTextSpan>>,
    /// Unknown keys the client sent (e.g. `front`/`back`); reported by validation so one error
    /// explains the clip shape instead of serde failing one field at a time.
    #[serde(flatten)]
    #[schemars(skip)]
    pub extra: std::collections::HashMap<String, serde_json::Value>,
}

/// `text`/`translation` are `serde(default)` so a missing one is reported by validation with
/// the clip index; keep them `required` (and without a `default`) in the published schema.
fn require_clip_text_fields(schema: &mut schemars::Schema) {
    for k in ["text", "translation"] {
        if let Some(prop) = schema
            .get_mut("properties")
            .and_then(|p| p.get_mut(k))
            .and_then(|v| v.as_object_mut())
        {
            prop.remove("default");
        }
        if let Some(obj) = schema.as_object_mut() {
            let req = obj
                .entry("required")
                .or_insert_with(|| serde_json::json!([]));
            if let Some(arr) = req.as_array_mut()
                && !arr.iter().any(|v| v == k)
            {
                arr.push(k.into());
            }
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GenerateYoutubeCatalogParams {
    #[schemars(description = "Catalog name")]
    pub name: String,
    #[schemars(description = "YouTube video URL or bare 11-character video id.")]
    pub video: String,
    #[schemars(
        description = "Language of the video / card fronts (the language being learned), ISO 639-1 code, e.g. 'es'."
    )]
    pub front_language: String,
    #[schemars(
        description = "Language of the translations / card backs, ISO 639-1 code, e.g. 'en'."
    )]
    pub back_language: String,
    #[schemars(
        description = "1 to 200 clips (one card each), taken from parse_youtube_captions output. Only the clips the user selected."
    )]
    pub clips: Vec<YoutubeCatalogClipParams>,
    #[schemars(description = "Optional description")]
    pub description: Option<String>,
    #[schemars(description = "Optional list of tags")]
    pub tags: Option<Vec<String>>,
    #[schemars(
        description = "Optional. CEFR levels A1-C2, or 'beginner' (A1,A2), 'intermediate' (B1,B2), 'advanced' (C1,C2)."
    )]
    pub levels: Option<Vec<crate::catalog_filters::LevelParam>>,
}

/// Keys of a `parse_youtube_captions` clip that are harmless when passed through.
const IGNORED_CLIP_KEYS: &[&str] = &["index"];
/// Caps on reflected unknown key names in the validation error.
const MAX_NAMES: usize = 5;
const MAX_NAME_CHARS: usize = 32;

/// Card shape `generate_cards` needs to continue a YouTube catalog past `MAX_BATCH_CARDS`.
pub(crate) const YOUTUBE_CARD_SHAPE: &str =
    "face: text + youtube {videoId, startMs, endMs} + dictionary + richText; back: text + richText";

/// Validates a `generate_youtube_catalog` request (no I/O) and builds the equivalent
/// `generate_catalog_with_cards` params. Errors name clips as `clips[i]`.
pub fn build_youtube_catalog_params(
    p: GenerateYoutubeCatalogParams,
) -> Result<GenerateCatalogWithCardsParams, String> {
    let video_id = extract_video_id(&p.video)?;
    if p.clips.is_empty() {
        return Err(
            "clips is empty: pass at least one clip from parse_youtube_captions".to_owned(),
        );
    }
    if p.clips.len() > MAX_BATCH_CARDS {
        return Err(format!(
            "Too many clips: {} (max {MAX_BATCH_CARDS} per call); create the catalog with the \
             first {MAX_BATCH_CARDS} clips, then add the rest with generate_cards using the same \
             face/back shape ({YOUTUBE_CARD_SHAPE})",
            p.clips.len()
        ));
    }
    let mut cards = Vec::with_capacity(p.clips.len());
    for (i, c) in p.clips.into_iter().enumerate() {
        // `index` is part of parse_youtube_captions output; passing clips through is fine.
        let mut names: Vec<String> = c
            .extra
            .keys()
            .filter(|k| !IGNORED_CLIP_KEYS.contains(&k.as_str()))
            .map(|k| k.chars().take(MAX_NAME_CHARS).collect())
            .collect();
        if !names.is_empty() {
            names.sort_unstable();
            let more = names.len().saturating_sub(MAX_NAMES);
            names.truncate(MAX_NAMES);
            let suffix = if more > 0 {
                format!(" (+{more} more)")
            } else {
                String::new()
            };
            return Err(format!(
                "clips[{i}]: unknown field(s) {}{suffix}; each clip is {{\"start_ms\", \"end_ms\", \"text\", \"translation\", \"dictionary\"?, \"rich_text\"?, \"translation_rich_text\"?}}",
                names.join(", ")
            ));
        }
        if c.text.trim().is_empty() {
            return Err(format!(
                "clips[{i}]: text is required — the clip's caption text in front_language (not blank)"
            ));
        }
        if c.translation.trim().is_empty() {
            return Err(format!(
                "clips[{i}]: translation is required — your translation of text into back_language (not blank)"
            ));
        }
        let mut face = CardContent::plain(c.text);
        face.youtube = Some(CardYoutubeClip {
            video_id: video_id.clone(),
            start_ms: c.start_ms,
            end_ms: c.end_ms,
        });
        face.dictionary = c.dictionary;
        face.rich_text = c.rich_text;
        let mut back = CardContent::plain(c.translation);
        back.rich_text = c.translation_rich_text;
        check_card_youtube(&format!("clips[{i}]"), &face, &back)?;
        cards.push(CardInputParams {
            face,
            back,
            quizzes: None,
        });
    }
    Ok(GenerateCatalogWithCardsParams {
        name: p.name,
        description: p.description,
        image_id: None,
        tags: p.tags,
        visibility: Some("private".to_owned()),
        front_languages: Some(vec![p.front_language]),
        back_languages: Some(vec![p.back_language]),
        // No `topics`: the shared classification rules reserve the `language` key (it is
        // implied by front_languages), so passing it would be rejected.
        topics: None,
        levels: p.levels,
        cards,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeClip {
    /// 1-based position in the full segmented list, stable under the from/to filter.
    pub index: usize,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedYoutubeCaptions {
    pub video_id: String,
    pub clips: Vec<YoutubeClip>,
    pub warnings: Vec<&'static str>,
}

/// Pure core of the tool (no I/O): validates the inputs and segments the captions.
pub fn parse_youtube_captions(
    p: &ParseYoutubeCaptionsParams,
) -> Result<ParsedYoutubeCaptions, String> {
    let video_id = extract_video_id(&p.video)?;
    if p.captions.len() > MAX_CAPTIONS_BYTES {
        return Err(format!(
            "captions are too large ({} bytes); the limit is {MAX_CAPTIONS_BYTES} bytes (2 MB). \
             Send a shorter excerpt.",
            p.captions.len()
        ));
    }
    if p.captions.trim().is_empty() {
        return Err(
            "captions are empty: paste SRT, VTT or YouTube transcript-panel text".to_owned(),
        );
    }
    let from_ms = p
        .from
        .as_deref()
        .map(|s| parse_time_ms(s).map_err(|e| format!("from: {e}")))
        .transpose()?;
    let to_ms =
        p.to.as_deref()
            .map(|s| parse_time_ms(s).map_err(|e| format!("to: {e}")))
            .transpose()?;
    if let (Some(f), Some(t)) = (from_ms, to_ms)
        && f >= t
    {
        return Err("invalid range: from must be earlier than to".to_owned());
    }

    let opts = SegmentOptions {
        format: match p.format.unwrap_or_default() {
            CaptionsFormat::Auto => None,
            CaptionsFormat::Srt => Some(CaptionFormat::Srt),
            CaptionsFormat::Vtt => Some(CaptionFormat::Vtt),
            CaptionsFormat::Panel => Some(CaptionFormat::TranscriptPanel),
        },
        split_by: Some(match p.split.unwrap_or_default() {
            CaptionsSplit::Auto => SplitBy::Auto,
            CaptionsSplit::Sentence => SplitBy::Sentence,
            CaptionsSplit::Line => SplitBy::Line,
        }),
        // Uncapped here: the 200-clip cap is applied after the from/to filter so a range past
        // clip 200 stays reachable.
        max_clips: Some(f64::MAX),
        ..SegmentOptions::default()
    };
    let result = segment_captions(&p.captions, &opts);

    // Numbering is fixed on the full list; the range filter only hides clips.
    let mut warnings: Vec<&'static str> = result.warnings.iter().map(|w| w.as_str()).collect();
    let mut clips: Vec<YoutubeClip> = result
        .segments
        .into_iter()
        .filter(|s| from_ms.is_none_or(|f| s.start_ms >= f) && to_ms.is_none_or(|t| s.end_ms <= t))
        .map(|s| YoutubeClip {
            index: s.index + 1,
            start_ms: s.start_ms,
            end_ms: s.end_ms,
            text: s.text,
        })
        .collect();
    if clips.len() > MAX_CLIPS {
        clips.truncate(MAX_CLIPS);
        let w = SegmentWarning::TruncatedToMaxClips.as_str();
        if !warnings.contains(&w) {
            warnings.push(w);
        }
    }
    Ok(ParsedYoutubeCaptions {
        video_id,
        clips,
        warnings,
    })
}

#[tool_router(router = youtube_tools_router, vis = "pub(crate)")]
impl EngramoMcpServer {
    #[tool(
        title = "Parse YouTube captions",
        annotations(
            title = "Parse YouTube captions",
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        ),
        description = "Turn YouTube captions into numbered, timed clips (startMs/endMs). Pure and \
        offline: it never fetches YouTube and makes no API call. Clip times come ONLY from this \
        tool: never invent, estimate or edit them. To make a bigger clip (a verse, a sung line), \
        join adjacent clips: first startMs, last endMs, texts joined (joined length <= 30000 ms); for a different size, re-run \
        with another `split`. Captions come from the user (SRT, VTT, or text copied \
        from YouTube's 'Show transcript' panel) or, if you can watch the YouTube video yourself \
        (e.g. Gemini), you may write SRT captions yourself first. After parsing, ALWAYS show the \
        user the numbered clips (`#index  m:ss-m:ss  text`) and ask which to keep (\"all\", \
        numbers/ranges, a time range, or a wish) before translating or creating cards. Optional \
        from/to keep only clips fully inside that range; clip numbers do not change when \
        filtering. At most 200 clips are returned per call (after the from/to filter): on long \
        videos use from/to to reach later parts. Next step after the user picks clips: \
        generate_youtube_catalog."
    )]
    pub async fn parse_youtube_captions(
        &self,
        Parameters(p): Parameters<ParseYoutubeCaptionsParams>,
    ) -> Result<CallToolResult, ErrorData> {
        // Bound concurrency: each parse holds tens of MB on a 2 MB input.
        let Ok(permit) = PARSE_PERMITS.acquire().await else {
            return Ok(err_result("failed to parse captions"));
        };
        // CPU-bound over up to 2 MB: keep it off the async executor.
        Ok(
            match tokio::task::spawn_blocking(move || {
                let _permit = permit; // held until the parse really ends
                parse_youtube_captions(&p)
            })
            .await
            {
                Ok(Ok(out)) => ok_json(&out),
                Ok(Err(e)) => err_result(e),
                Err(_) => err_result("failed to parse captions"),
            },
        )
    }

    #[tool(
        title = "Create YouTube catalog",
        annotations(
            title = "Create YouTube catalog",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        ),
        description = "Create a NEW private language catalog where each card plays a clip of a YouTube \
        video (face: the spoken line + clip, back: your translation). Wrapper over \
        generate_catalog_with_cards. start_ms/end_ms must be values from parse_youtube_captions (or \
        the first start / last end of adjacent clips): never invent, estimate or round times. \
        `text` may fix obvious recognition errors. For a joined clip, `text` is the joined caption text of \
        exactly those clips (only obvious recognition errors fixed, same words in the same order): never \
        substitute the official/textbook lyrics or drop words the clip plays. Always use this tool for \
        YouTube decks; never fall back to generate_catalog_with_cards. If a call fails, fix the named \
        field and retry. Include ONLY the clips the user selected. You write each translation (and an \
        optional word dictionary, see engramo://card-schema) yourself: no paid AI is used. To \
        highlight words, add optional rich_text (front) / translation_rich_text (back) spans that \
        partition text / translation exactly; mismatched spans are dropped. Set \
        front_language (the video's language) and back_language as ISO 639-1 codes. Clip length \
        must be 500..=30000 ms. At most 200 clips per call; for more, create the catalog with the \
        first 200 and add the rest with generate_cards (same face/back shape). Follow the \
        create_youtube_deck prompt."
    )]
    pub async fn generate_youtube_catalog(
        &self,
        Parameters(p): Parameters<GenerateYoutubeCatalogParams>,
    ) -> Result<CallToolResult, ErrorData> {
        match build_youtube_catalog_params(p) {
            Ok(req) => self.generate_catalog_with_cards(Parameters(req)).await,
            Err(e) => Ok(err_result(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRT: &str = "1\n00:00:01,000 --> 00:00:03,000\nHola, ¿cómo estás?\n\n\
        2\n00:00:03,200 --> 00:00:05,500\nMuy bien, gracias.\n\n\
        3\n00:00:20,000 --> 00:00:22,000\nVamos a la playa hoy.\n";

    fn params(captions: &str) -> ParseYoutubeCaptionsParams {
        ParseYoutubeCaptionsParams {
            video: "https://youtu.be/dQw4w9WgXcQ?t=5".to_owned(),
            captions: captions.to_owned(),
            format: None,
            split: None,
            from: None,
            to: None,
        }
    }

    #[test]
    fn parses_clips_one_based_with_camel_case_json() {
        let out = parse_youtube_captions(&params(SRT)).unwrap();
        assert_eq!(out.video_id, "dQw4w9WgXcQ");
        assert_eq!(out.clips.len(), 3);
        assert_eq!(out.clips[0].index, 1);
        assert_eq!(out.clips[2].index, 3);
        assert!(out.warnings.is_empty());
        let json = serde_json::to_value(&out).unwrap();
        assert_eq!(json["videoId"], "dQw4w9WgXcQ");
        assert_eq!(json["clips"][0]["startMs"], out.clips[0].start_ms);
        assert!(json["clips"][0]["endMs"].is_i64());
        assert_eq!(json["clips"][0]["text"], "Hola, ¿cómo estás?");
        assert!(json["warnings"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_parse_youtube_captions_range_filter_stable_numbering() {
        let mut p = params(SRT);
        p.from = Some("0:15".into());
        p.to = Some("30".into());
        let out = parse_youtube_captions(&p).unwrap();
        assert_eq!(out.clips.len(), 1);
        assert_eq!(out.clips[0].index, 3);
        assert_eq!(out.clips[0].text, "Vamos a la playa hoy.");

        // A clip that merely overlaps the range edge is dropped.
        let mut p = params(SRT);
        p.from = Some("2".into());
        let out = parse_youtube_captions(&p).unwrap();
        assert_eq!(
            out.clips.iter().map(|c| c.index).collect::<Vec<_>>(),
            vec![2, 3]
        );
    }

    #[test]
    fn default_split_is_line_like_the_web_wizard() {
        let srt = "1\n00:00:01,000 --> 00:00:02,500\nHola mi buen\n\n\
            2\n00:00:02,600 --> 00:00:04,000\namigo de siempre.\n";
        let out = parse_youtube_captions(&params(srt)).unwrap();
        assert_eq!(out.clips.len(), 2);
        let mut p = params(srt);
        p.split = Some(CaptionsSplit::Sentence);
        assert_eq!(parse_youtube_captions(&p).unwrap().clips.len(), 1);
    }

    #[test]
    fn test_parse_youtube_captions_explicit_format_split_and_warnings() {
        let mut p = params("0:01\nHola a todos.\n0:04\nAdios amigos mios.");
        p.format = Some(CaptionsFormat::Panel);
        p.split = Some(CaptionsSplit::Line);
        let out = parse_youtube_captions(&p).unwrap();
        assert_eq!(out.warnings, vec!["panel_format_low_precision"]);
        assert!(!out.clips.is_empty());
    }

    #[test]
    fn errors_are_reported_not_panicked() {
        let mut p = params(SRT);
        p.video = "https://example.com/x".into();
        assert!(parse_youtube_captions(&p).unwrap_err().contains("video"));

        let mut p = params(SRT);
        p.from = Some("bogus".into());
        assert!(parse_youtube_captions(&p).unwrap_err().starts_with("from:"));

        let mut p = params(SRT);
        p.to = Some("1:xx".into());
        assert!(parse_youtube_captions(&p).unwrap_err().starts_with("to:"));

        let mut p = params(SRT);
        p.from = Some("30".into());
        p.to = Some("0:30".into());
        assert!(parse_youtube_captions(&p).unwrap_err().contains("earlier"));

        assert!(
            parse_youtube_captions(&params("   \n "))
                .unwrap_err()
                .contains("empty")
        );

        let big = "x".repeat(MAX_CAPTIONS_BYTES + 1);
        assert!(
            parse_youtube_captions(&params(&big))
                .unwrap_err()
                .contains("too large")
        );
        // exactly at the limit is accepted
        let ok = "x".repeat(MAX_CAPTIONS_BYTES);
        assert!(parse_youtube_captions(&params(&ok)).is_ok());
    }

    #[test]
    fn params_deserialize_snake_case_enums() {
        let p: ParseYoutubeCaptionsParams = serde_json::from_value(serde_json::json!({
            "video": "dQw4w9WgXcQ", "captions": "x", "format": "panel", "split": "sentence"
        }))
        .unwrap();
        assert!(matches!(p.format, Some(CaptionsFormat::Panel)));
        assert!(matches!(p.split, Some(CaptionsSplit::Sentence)));
        let bad = serde_json::from_value::<ParseYoutubeCaptionsParams>(serde_json::json!({
            "video": "dQw4w9WgXcQ", "captions": "x", "format": "transcript_panel"
        }));
        assert!(bad.is_err());
    }

    fn text_of(r: &CallToolResult) -> String {
        serde_json::to_value(&r.content[0]).unwrap()["text"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[tokio::test]
    async fn test_parse_youtube_captions_handler_json_and_error_results() {
        let client = crate::client::EngramoClient::new("http://localhost", "engramo_test");
        let server = EngramoMcpServer::new(client, false);
        let ok = server
            .parse_youtube_captions(Parameters(params(SRT)))
            .await
            .unwrap();
        assert_ne!(ok.is_error, Some(true));
        let json: serde_json::Value = serde_json::from_str(&text_of(&ok)).unwrap();
        assert_eq!(json["videoId"], "dQw4w9WgXcQ");
        let mut bad = params(SRT);
        bad.video = "nope".into();
        let err = server
            .parse_youtube_captions(Parameters(bad))
            .await
            .unwrap();
        assert_eq!(err.is_error, Some(true));
        assert!(text_of(&err).contains("video must be a YouTube URL"));
    }

    #[tokio::test]
    async fn test_parse_youtube_captions_concurrent_calls_beyond_limit_all_succeed() {
        let client = crate::client::EngramoClient::new("http://localhost", "engramo_test");
        let server = std::sync::Arc::new(EngramoMcpServer::new(client, false));
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..=PARSE_CONCURRENCY {
            let server = std::sync::Arc::clone(&server);
            set.spawn(async move { server.parse_youtube_captions(Parameters(params(SRT))).await });
        }
        let mut done = 0;
        while let Some(joined) = set.join_next().await {
            assert_ne!(joined.unwrap().unwrap().is_error, Some(true));
            done += 1;
        }
        assert_eq!(done, PARSE_CONCURRENCY + 1);
    }

    #[test]
    fn test_parse_youtube_captions_explicit_formats_and_auto_split_mapped() {
        // An explicit format overrides detection: panel text forced to SRT gives no clips.
        let mut p = params("0:01\nHola a todos.\n0:04\nAdios amigos mios.");
        p.format = Some(CaptionsFormat::Srt);
        let out = parse_youtube_captions(&p).unwrap();
        assert!(out.clips.is_empty());
        assert!(out.warnings.is_empty());

        // Header-less VTT forced to Vtt parses.
        let mut p = params("00:00:01.000 --> 00:00:03.000\nHello there my friend.\n");
        p.format = Some(CaptionsFormat::Vtt);
        assert_eq!(parse_youtube_captions(&p).unwrap().clips.len(), 1);

        // split=auto on punctuated captions picks sentence mode (unlike the line default).
        let srt = "1\n00:00:01,000 --> 00:00:02,500\nHola mi buen\n\n\
                   2\n00:00:02,600 --> 00:00:04,000\namigo de siempre.\n";
        let mut p = params(srt);
        p.split = Some(CaptionsSplit::Auto);
        assert_eq!(parse_youtube_captions(&p).unwrap().clips.len(), 1);
    }

    #[test]
    fn test_parse_youtube_captions_range_to_only_and_inclusive_boundaries() {
        let all = parse_youtube_captions(&params(SRT)).unwrap();
        let (c2_end, c3_start) = (all.clips[1].end_ms, all.clips[2].start_ms);

        let mut p = params(SRT);
        p.to = Some(format!("{}", c2_end as f64 / 1000.0));
        let out = parse_youtube_captions(&p).unwrap();
        assert_eq!(
            out.clips.iter().map(|c| c.index).collect::<Vec<_>>(),
            vec![1, 2]
        );

        let mut p = params(SRT);
        p.from = Some(format!("{}", c3_start as f64 / 1000.0));
        let out = parse_youtube_captions(&p).unwrap();
        assert_eq!(
            out.clips.iter().map(|c| c.index).collect::<Vec<_>>(),
            vec![3]
        );
    }

    #[test]
    fn test_parse_youtube_captions_limit_counts_bytes_not_chars() {
        let big = "é".repeat(MAX_CAPTIONS_BYTES / 2 + 1); // chars < limit, bytes > limit
        assert!(
            parse_youtube_captions(&params(&big))
                .unwrap_err()
                .contains("too large")
        );
        let ok = "é".repeat(MAX_CAPTIONS_BYTES / 2); // exactly at the limit in bytes
        assert!(parse_youtube_captions(&params(&ok)).is_ok());
    }

    fn many_cues(n: usize) -> String {
        let ts = |ms: usize| {
            format!(
                "{:02}:{:02}:{:02},{:03}",
                ms / 3_600_000,
                ms / 60_000 % 60,
                ms / 1000 % 60,
                ms % 1000
            )
        };
        (0..n)
            .map(|i| {
                format!(
                    "{}\n{} --> {}\nFrase numero {i} del video\n",
                    i + 1,
                    ts(i * 5000),
                    ts(i * 5000 + 3000)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn test_parse_youtube_captions_cap_applies_after_range_filter() {
        let captions = many_cues(500);
        let out = parse_youtube_captions(&params(&captions)).unwrap();
        assert_eq!(out.clips.len(), MAX_CLIPS);
        assert!(out.warnings.contains(&"truncated_to_max_clips"));

        // A range past clip 200 stays reachable, with stable numbering and no truncation.
        let mut p = params(&captions);
        p.from = Some("1500".into()); // cue #301 starts at 1500 s
        p.to = Some("1700".into());
        let out = parse_youtube_captions(&p).unwrap();
        assert!(!out.clips.is_empty());
        assert!(out.clips[0].index > MAX_CLIPS);
        assert!(!out.warnings.contains(&"truncated_to_max_clips"));
    }

    // ── generate_youtube_catalog ──────────────────────────────────────────────

    mod catalog {
        use super::*;
        use crate::client::EngramoClient;
        use serde_json::json;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        fn server(uri: &str) -> EngramoMcpServer {
            EngramoMcpServer::new(EngramoClient::new(uri, "engramo_test"), false)
        }

        fn clip(start_ms: i64, end_ms: i64) -> YoutubeCatalogClipParams {
            YoutubeCatalogClipParams {
                start_ms,
                end_ms,
                text: "Hola, ¿cómo estás?".to_owned(),
                translation: "Hi, how are you?".to_owned(),
                dictionary: None,
                rich_text: None,
                translation_rich_text: None,
                extra: Default::default(),
            }
        }

        fn req(clips: Vec<YoutubeCatalogClipParams>) -> GenerateYoutubeCatalogParams {
            GenerateYoutubeCatalogParams {
                name: "La Camisa Negra".to_owned(),
                video: "https://youtu.be/dQw4w9WgXcQ?t=5".to_owned(),
                front_language: "es".to_owned(),
                back_language: "en".to_owned(),
                clips,
                description: None,
                tags: None,
                levels: None,
            }
        }

        fn text_of(r: &CallToolResult) -> String {
            r.content
                .first()
                .and_then(|c| c.as_text())
                .map(|t| t.text.clone())
                .unwrap_or_default()
        }

        async fn run(p: GenerateYoutubeCatalogParams) -> (CallToolResult, MockServer) {
            let mock = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/catalogs/with-cards"))
                .respond_with(ResponseTemplate::new(201).set_body_json(json!({
                    "catalog": {"id": "00000000-0000-0000-0000-000000000001",
                                "name": "x", "version": 1},
                    "cardsCreated": 2
                })))
                .mount(&mock)
                .await;
            let r = server(&mock.uri())
                .generate_youtube_catalog(Parameters(p))
                .await
                .unwrap();
            (r, mock)
        }

        async fn assert_rejected(p: GenerateYoutubeCatalogParams, needle: &str) {
            let (r, mock) = run(p).await;
            assert!(r.is_error.unwrap_or(false));
            let t = text_of(&r);
            assert!(t.contains(needle), "{t}");
            assert!(mock.received_requests().await.unwrap().is_empty());
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_sends_expected_with_cards_body() {
            let mut c0 = clip(1_000, 3_000);
            c0.dictionary = Some([("hola".to_owned(), "hi".to_owned())].into());
            let p = req(vec![c0, clip(3_200, 5_500)]);
            let (r, mock) = run(p).await;
            assert!(!r.is_error.unwrap_or(false), "{}", text_of(&r));
            assert!(text_of(&r).contains("\"cardCount\": 2"), "{}", text_of(&r));
            let requests = mock.received_requests().await.unwrap();
            assert_eq!(requests.len(), 1);
            let b: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
            assert_eq!(b["name"], "La Camisa Negra");
            assert_eq!(b["visibility"], "private");
            assert_eq!(b["cards"].as_array().unwrap().len(), 2);
            let f = &b["cards"][0]["face"];
            assert_eq!(f["text"], "Hola, ¿cómo estás?");
            assert_eq!(
                f["youtube"],
                json!({"videoId": "dQw4w9WgXcQ", "startMs": 1000, "endMs": 3000})
            );
            assert_eq!(f["dictionary"], json!({"hola": "hi"}));
            assert!(f.get("visualId").is_none());
            assert_eq!(b["cards"][0]["back"]["text"], "Hi, how are you?");
            assert!(b["cards"][0]["back"].get("youtube").is_none());
            assert!(b["cards"][1]["face"].get("dictionary").is_none());
            assert_eq!(b["learn"], json!(["lang:es"]));
            assert_eq!(b["speakLangs"], json!(["en"]));
        }

        async fn sent_body(p: GenerateYoutubeCatalogParams) -> serde_json::Value {
            let (r, mock) = run(p).await;
            assert!(!r.is_error.unwrap_or(false), "{}", text_of(&r));
            let requests = mock.received_requests().await.unwrap();
            serde_json::from_slice(&requests[0].body).unwrap()
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_forwards_rich_text_spans() {
            let p = req_json(json!([{
                "start_ms": 1000, "end_ms": 3000,
                "text": "Hola, amigo", "translation": "Hi, friend",
                "rich_text": [
                    {"text": "Hola, "},
                    {"text": "amigo", "style": {"bold": true, "fontColor": "#27AE60"}}
                ],
                "translationRichText": [
                    {"text": "Hi, "},
                    {"text": "friend", "style": {"bold": true}}
                ]
            }]));
            let b = sent_body(p).await;
            let face = &b["cards"][0]["face"];
            assert_eq!(face["text"], "Hola, amigo");
            assert_eq!(face["richText"][1]["text"], "amigo");
            assert_eq!(face["richText"][1]["style"]["bold"], true);
            assert_eq!(face["richText"][1]["style"]["fontColor"], "#27AE60");
            assert_eq!(face["youtube"]["videoId"], "dQw4w9WgXcQ");
            let back = &b["cards"][0]["back"];
            assert_eq!(back["text"], "Hi, friend");
            assert_eq!(back["richText"][1]["text"], "friend");
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_drops_spans_not_matching_text() {
            let p = req_json(json!([{
                "start_ms": 1000, "end_ms": 3000,
                "text": "Hola, amigo", "translation": "Hi, friend",
                "richText": [{"text": "Hola | "}, {"text": "amigo"}]
            }]));
            let b = sent_body(p).await;
            let face = &b["cards"][0]["face"];
            assert_eq!(face["text"], "Hola, amigo");
            assert!(face.get("richText").is_none(), "{face}");
            let back = &b["cards"][0]["back"];
            assert!(back.get("richText").is_none(), "{back}");
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_drops_back_spans_independently_of_face() {
            let p = req_json(json!([{
                "start_ms": 1000, "end_ms": 3000,
                "text": "Hola, amigo", "translation": "Hi, friend",
                "rich_text": [{"text": "Hola, "}, {"text": "amigo", "style": {"bold": true}}],
                "translation_rich_text": [{"text": "Hola, "}, {"text": "amigo"}]
            }]));
            let b = sent_body(p).await;
            let card = &b["cards"][0];
            assert_eq!(card["face"]["richText"][1]["text"], "amigo");
            assert_eq!(card["back"]["text"], "Hi, friend");
            assert!(card["back"].get("richText").is_none(), "{card}");
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_rejects_oversized_clip_spans_without_http() {
            let spans: Vec<_> = (0..1_001).map(|_| json!({"text": "a"})).collect();
            let text = "a".repeat(1_001);
            let p = req_json(json!([{
                "start_ms": 1000, "end_ms": 3000,
                "text": text, "translation": "Hi",
                "rich_text": spans
            }]));
            assert_rejected(p, "card content too large").await;
        }

        #[test]
        fn test_build_youtube_catalog_params_sets_no_quizzes() {
            let out = build_youtube_catalog_params(req(vec![clip(1_000, 3_000)])).unwrap();
            assert!(!out.cards.is_empty());
            assert!(out.cards.iter().all(|c| c.quizzes.is_none()));
        }

        #[test]
        fn test_generate_youtube_catalog_description_and_errors_mention_rich_text() {
            let tools = EngramoMcpServer::youtube_tools_router().list_all();
            let d = tools
                .iter()
                .find(|t| t.name == "generate_youtube_catalog")
                .unwrap()
                .description
                .as_deref()
                .unwrap()
                .to_owned();
            assert!(d.contains("translation_rich_text"), "{d}");
            assert!(d.contains("mismatched spans are dropped"), "{d}");

            let err = build_youtube_catalog_params(req_json(json!([
                {"start_ms": 1000, "end_ms": 3000, "text": "a", "translation": "b", "front": "x"}
            ])))
            .unwrap_err();
            assert!(err.contains("\"translation_rich_text\"?"), "{err}");

            let clips = (0..201)
                .map(|i| clip(i * 4_000, i * 4_000 + 2_000))
                .collect();
            let err = build_youtube_catalog_params(req(clips)).unwrap_err();
            assert!(err.contains("back: text + richText"), "{err}");
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_rejects_bad_video_without_http() {
            let mut p = req(vec![clip(1_000, 3_000)]);
            p.video = "https://example.com/watch?v=dQw4w9WgXcQ".to_owned();
            assert_rejected(p, "video must be").await;
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_rejects_empty_clips_without_http() {
            assert_rejected(req(vec![]), "clips is empty").await;
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_rejects_201_clips_without_http() {
            let clips = (0..201)
                .map(|i| clip(i * 4_000, i * 4_000 + 2_000))
                .collect();
            assert_rejected(req(clips), "generate_cards").await;
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_rejects_blank_translation_and_text_naming_clip() {
            let mut bad = clip(5_000, 7_000);
            bad.translation = "  ".to_owned();
            assert_rejected(req(vec![clip(1_000, 3_000), bad]), "clips[1]: translation").await;
            let mut bad = clip(5_000, 7_000);
            bad.text = String::new();
            assert_rejected(req(vec![bad]), "clips[0]: text").await;
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_missing_translation_is_validation_error() {
            let p: GenerateYoutubeCatalogParams = serde_json::from_value(json!({
                "name": "La Camisa Negra",
                "video": "dQw4w9WgXcQ",
                "front_language": "es",
                "back_language": "en",
                "clips": [
                    {"start_ms": 1000, "end_ms": 3000, "text": "Hola", "translation": "Hi"},
                    {"start_ms": 5000, "end_ms": 7000, "text": "Adiós"}
                ]
            }))
            .expect("missing translation must not be a serde error");
            assert_rejected(p, "clips[1]: translation is required").await;
        }

        fn req_json(clips: serde_json::Value) -> GenerateYoutubeCatalogParams {
            serde_json::from_value(json!({
                "name": "La Camisa Negra",
                "video": "dQw4w9WgXcQ",
                "front_language": "es",
                "back_language": "en",
                "clips": clips
            }))
            .expect("clip shape errors must come from validation, not serde")
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_accepts_camel_case_times() {
            let p = req_json(json!([
                {"startMs": 1000, "endMs": 3000, "text": "Hola", "translation": "Hi"}
            ]));
            let (r, _mock) = run(p).await;
            assert!(!r.is_error.unwrap_or(false), "{}", text_of(&r));
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_unknown_clip_fields_are_named() {
            let p = req_json(json!([
                {"start_ms": 1000, "end_ms": 3000, "front": "Hola", "back": "Hi"}
            ]));
            assert_rejected(p, "clips[0]: unknown field(s) back, front").await;
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_accepts_parse_output_clip_with_index() {
            let p = req_json(json!([
                {"index": 3, "startMs": 1000, "endMs": 3000, "text": "Hola", "translation": "Hi"}
            ]));
            let (r, _mock) = run(p).await;
            assert!(!r.is_error.unwrap_or(false), "{}", text_of(&r));
        }

        #[test]
        fn test_generate_youtube_catalog_unknown_field_names_are_capped() {
            let mut clip = serde_json::Map::new();
            clip.insert("start_ms".into(), json!(1000));
            clip.insert("end_ms".into(), json!(3000));
            for n in 0..8 {
                clip.insert(format!("k{n}{}", "x".repeat(100)), json!(1));
            }
            let p = req_json(json!([clip]));
            let err = build_youtube_catalog_params(p).unwrap_err();
            assert!(err.contains("(+3 more)"), "{err}");
            assert!(!err.contains(&"x".repeat(40)), "{err}");
        }

        #[test]
        fn test_generate_youtube_catalog_published_schema_requires_clip_text_fields() {
            let tools = EngramoMcpServer::youtube_tools_router().list_all();
            let tool = tools
                .iter()
                .find(|t| t.name == "generate_youtube_catalog")
                .unwrap();
            let schema = serde_json::Value::Object((*tool.input_schema).clone());
            let items = &schema["properties"]["clips"]["items"];
            let clip = match items.get("$ref").and_then(|r| r.as_str()) {
                Some(r) => {
                    let name = r.rsplit('/').next().unwrap();
                    schema["$defs"][name].clone()
                }
                None => items.clone(),
            };
            for k in ["text", "translation"] {
                assert!(
                    clip["required"].as_array().unwrap().contains(&json!(k)),
                    "{schema}"
                );
                assert!(clip["properties"][k].get("default").is_none(), "{schema}");
            }
            assert!(clip["properties"].get("extra").is_none(), "{schema}");
        }

        #[test]
        fn test_generate_youtube_catalog_description_keeps_clip_rules() {
            let tools = EngramoMcpServer::youtube_tools_router().list_all();
            let d = tools
                .iter()
                .find(|t| t.name == "generate_youtube_catalog")
                .unwrap()
                .description
                .as_deref()
                .unwrap()
                .to_owned();
            for anchor in [
                "never fall back to generate_catalog_with_cards",
                "textbook",
                "fix the named",
                "same words in the same order",
            ] {
                assert!(d.contains(anchor), "missing {anchor}: {d}");
            }
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_missing_text_is_validation_error() {
            let p = req_json(json!([
                {"start_ms": 1000, "end_ms": 3000, "translation": "Hi"}
            ]));
            assert_rejected(p, "clips[0]: text is required").await;
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_schema_lists_clip_fields_only() {
            let schema =
                serde_json::to_value(schemars::schema_for!(YoutubeCatalogClipParams)).unwrap();
            let props = schema["properties"].as_object().unwrap();
            for k in [
                "start_ms",
                "end_ms",
                "text",
                "translation",
                "dictionary",
                "rich_text",
                "translation_rich_text",
            ] {
                assert!(props.contains_key(k), "{schema}");
            }
            let required = schema["required"].as_array().unwrap();
            for k in ["start_ms", "end_ms", "text", "translation"] {
                assert!(required.contains(&json!(k)), "{schema}");
            }
            assert!(!props.contains_key("extra"), "{schema}");
            assert!(props["text"].get("default").is_none(), "{schema}");
            assert!(props["translation"].get("default").is_none(), "{schema}");
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_rejects_bad_clip_length_naming_clip() {
            assert_rejected(
                req(vec![clip(1_000, 3_000), clip(5_000, 5_100)]),
                "clips[1] face",
            )
            .await;
            assert_rejected(req(vec![clip(0, 31_000)]), "clips[0] face").await;
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_quota_error_passes_through() {
            let mock = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/catalogs/with-cards"))
                .respond_with(ResponseTemplate::new(402).set_body_json(json!({
                    "error": "quota_exceeded",
                    "resource_type": "youtube_catalogs_total",
                    "used": 1,
                    "limit": 1
                })))
                .mount(&mock)
                .await;
            let r = server(&mock.uri())
                .generate_youtube_catalog(Parameters(req(vec![clip(1_000, 3_000)])))
                .await
                .unwrap();
            assert!(r.is_error.unwrap_or(false));
            let t = text_of(&r);
            assert!(
                t.contains("youtube_catalogs_total") && t.starts_with("Quota exceeded"),
                "{t}"
            );
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_forwards_description_tags_and_levels() {
            let mut p = req(vec![clip(1_000, 3_000)]);
            p.description = Some("Song clips".to_owned());
            p.tags = Some(vec!["music".to_owned()]);
            p.levels = Some(vec![crate::catalog_filters::LevelParam::Advanced]);
            let (r, mock) = run(p).await;
            assert!(!r.is_error.unwrap_or(false), "{}", text_of(&r));
            let requests = mock.received_requests().await.unwrap();
            let b: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
            assert_eq!(b["description"], "Song clips");
            assert_eq!(b["tags"], json!(["music"]));
            assert_eq!(b["levels"], json!(["C1", "C2"]));
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_accepts_exactly_max_clips() {
            let clips = (0..200)
                .map(|i| clip(i * 4_000, i * 4_000 + 2_000))
                .collect();
            let (r, mock) = run(req(clips)).await;
            assert!(!r.is_error.unwrap_or(false), "{}", text_of(&r));
            let requests = mock.received_requests().await.unwrap();
            assert_eq!(requests.len(), 1);
            let b: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
            assert_eq!(b["cards"].as_array().unwrap().len(), 200);
        }

        #[tokio::test]
        async fn test_generate_youtube_catalog_upstream_errors_return_is_error_not_err() {
            for status in [401u16, 500] {
                let mock = MockServer::start().await;
                Mock::given(method("POST"))
                    .and(path("/catalogs/with-cards"))
                    .respond_with(ResponseTemplate::new(status))
                    .mount(&mock)
                    .await;
                let r = server(&mock.uri())
                    .generate_youtube_catalog(Parameters(req(vec![clip(1_000, 3_000)])))
                    .await
                    .unwrap();
                assert!(r.is_error.unwrap_or(false), "status {status}");
            }
            let r = server("http://127.0.0.1:1")
                .generate_youtube_catalog(Parameters(req(vec![clip(1_000, 3_000)])))
                .await
                .unwrap();
            assert!(r.is_error.unwrap_or(false));
        }
    }
}
