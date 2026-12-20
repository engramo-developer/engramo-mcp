//! Learner's view of a card's author quizzes plus deterministic "tells" (heuristics that flag
//! quizzes that are probably guessable, stale or broken). Pure: no I/O, no MCP types. The MCP
//! tools that call it live elsewhere.

mod render;
mod tells;

pub use render::render_quiz;
pub use tells::{Tell, tells};

use crate::dto::{AuthorQuiz, CardDto, QUIZ_RENDER_MAX, QuizType};

/// Plain text of both sides of a card, plus what the quiz needs to know about its audio.
/// `*_has_audio` means the side is PLAYABLE: it has an `audioId` or a `tts` setting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardCtx {
    pub face: String,
    pub back: String,
    pub face_has_audio: bool,
    pub back_has_audio: bool,
    /// Whether face and back are written in the same language (from the catalog's front/back
    /// languages). `None` when unknown: language-specific tells then stay silent.
    pub same_language: Option<bool>,
}

impl CardCtx {
    /// Builds the context from a card DTO (`text` of each side, whether it has an `audioId`).
    pub fn from_card(card: &CardDto) -> Self {
        Self {
            face: card.face.text.clone(),
            back: card.back.text.clone(),
            face_has_audio: card.face.audio_id.is_some() || card.face.tts.is_some(),
            back_has_audio: card.back.audio_id.is_some() || card.back.tts.is_some(),
            same_language: None,
        }
    }
}

const RUBRIC_LINE: &str = "Answer R1–R6 per quiz (see card-schema), then keep / rewrite / delete.";
const HEADER_MAX_CHARS: usize = 80;

/// Folds text for comparisons: lowercase, collapsed whitespace, trailing punctuation removed.
pub(crate) fn fold(s: &str) -> String {
    let collapsed = s
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    collapsed
        .trim_end_matches(|c: char| c.is_ascii_punctuation() || "…。！？¿¡".contains(c))
        .trim()
        .to_string()
}

/// One line: newlines shown as ` / `.
pub(crate) fn one_line(s: &str) -> String {
    s.trim()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" / ")
}

pub(crate) fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max).collect();
        format!("{}…", cut.trim_end())
    }
}

/// True when `needle` occurs in `hay` delimited by non-alphanumeric characters (both already
/// folded / lowercase).
pub(crate) fn contains_word(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    hay.match_indices(needle).any(|(i, m)| {
        let before = hay[..i].chars().next_back();
        let after = hay[i + m.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

pub(crate) use crate::dto::parse_cloze_gaps as parse_gaps;

/// The prompt with every gap removed (replaced by a space).
pub(crate) fn strip_gaps(prompt: &str) -> String {
    let mut s = String::new();
    let mut last = 0;
    for g in parse_gaps(prompt) {
        s.push_str(&prompt[last..g.start]);
        s.push(' ');
        last = g.end;
    }
    s.push_str(&prompt[last..]);
    s
}

/// The tiles of a cloze level-1 word bank: gap answers + decoys.
pub(crate) fn cloze_tiles(q: &AuthorQuiz) -> Vec<String> {
    let mut v: Vec<String> = parse_gaps(&q.prompt)
        .into_iter()
        .map(|g| g.answer)
        .collect();
    v.extend(q.decoys.iter().flatten().cloned());
    v
}

/// The automatic quizzes a card still gets, given its author quizzes.
fn automatic_still_shown(quizzes: &[AuthorQuiz]) -> Vec<&'static str> {
    let has = |t: QuizType| quizzes.iter().any(|q| q.quiz_type == t);
    let mut v = Vec::new();
    if !has(QuizType::SingleChoice) {
        v.push("pick the meaning");
    }
    if !has(QuizType::Order) {
        v.push("build the phrase");
    }
    if !has(QuizType::TypedAnswer) {
        v.push("translate and type");
    }
    v
}

/// Compact text for an LLM: the card, the automatic quizzes it still gets, each author quiz as
/// the learner sees it, the tells and the rubric reminder.
pub fn render_card(ctx: &CardCtx, quizzes: &[AuthorQuiz]) -> String {
    render_card_with_tells(ctx, quizzes, &tells(ctx, quizzes))
}

/// `render_card` with the tells already computed by the caller (`tells(ctx, quizzes)`).
pub fn render_card_with_tells(ctx: &CardCtx, quizzes: &[AuthorQuiz], ts: &[Tell]) -> String {
    let hidden = quizzes.len().saturating_sub(QUIZ_RENDER_MAX);
    let quizzes = &quizzes[..quizzes.len().min(QUIZ_RENDER_MAX)];
    let mut out = String::new();
    out.push_str(&format!(
        "Card: face \"{}\" · back \"{}\"\n",
        truncate(&one_line(&ctx.face), HEADER_MAX_CHARS),
        truncate(&one_line(&ctx.back), HEADER_MAX_CHARS)
    ));
    let auto = automatic_still_shown(quizzes);
    let auto_txt = if auto.is_empty() {
        "none of the replaceable ones".to_string()
    } else {
        auto.join(", ")
    };
    out.push_str(&format!("Automatic quizzes still shown: {auto_txt}\n"));
    if quizzes.is_empty() {
        out.push_str("No author quizzes.\n");
    }
    let n = quizzes.len();
    for (i, q) in quizzes.iter().enumerate() {
        out.push('\n');
        out.push_str(&render_quiz(i + 1, n, q, ctx));
        out.push('\n');
    }
    out.push('\n');
    if ts.is_empty() {
        out.push_str("Tells: none\n");
    } else {
        out.push_str("Tells:\n");
        for t in ts {
            match t.quiz {
                Some(i) => out.push_str(&format!("- {} quiz {}: {}\n", t.code, i + 1, t.message)),
                None => out.push_str(&format!("- {} card: {}\n", t.code, t.message)),
            }
        }
    }
    out.push_str(RUBRIC_LINE);
    if hidden > 0 {
        out.push_str(&format!(
            "\nNote: {hidden} more quizzes not shown; do not send `quizzes` back in update_card for this card.\n"
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::QuizAudio;
    use serde_json::{Value, json};

    fn q(v: Value) -> AuthorQuiz {
        serde_json::from_value(v).unwrap()
    }

    fn ctx() -> CardCtx {
        CardCtx {
            face: "Interrumpir al cliente".into(),
            back: "Interrupting the customer".into(),
            face_has_audio: true,
            back_has_audio: false,
            same_language: None,
        }
    }

    fn codes(ts: &[Tell]) -> Vec<&'static str> {
        ts.iter().map(|t| t.code).collect()
    }

    fn has(ts: &[Tell], code: &str) -> bool {
        ts.iter().any(|t| t.code == code)
    }

    fn sc(prompt: &str, opts: &[(&str, bool)]) -> AuthorQuiz {
        q(json!({"type":"single_choice","prompt":prompt,
            "options": opts.iter().map(|(t,c)| json!({"text":t,"correct":c})).collect::<Vec<_>>()}))
    }

    #[test]
    fn t1_hit_and_miss() {
        let hit = sc(
            "What happens when you interrupt a customer?",
            &[
                ("They stop buying from you and tell friends", true),
                ("Nothing", false),
                ("Price drops", false),
                ("More sales", false),
            ],
        );
        assert!(has(&tells(&ctx(), &[hit]), "T1"));
        let miss = sc(
            "What happens when you interrupt a customer?",
            &[
                ("They leave", true),
                ("Nothing", false),
                ("Price drops", false),
                ("More sales", false),
            ],
        );
        assert!(!has(&tells(&ctx(), &[miss]), "T1"));
        let punct = sc(
            "What happens when you interrupt a customer?",
            &[
                ("They leave.", true),
                ("Nothing", false),
                ("Prices", false),
                ("Sales", false),
            ],
        );
        assert!(has(&tells(&ctx(), &[punct]), "T1"));
    }

    #[test]
    fn t1_multi_choice() {
        let hit = q(
            json!({"type":"multi_choice","prompt":"Select the rules about customers",
            "options":[{"text":"Listen to the whole sentence","correct":true},
                       {"text":"Wait a second before talking","correct":true},
                       {"text":"Talk","correct":false},{"text":"Smile","correct":false}]}),
        );
        assert!(has(&tells(&ctx(), &[hit]), "T1"));
    }

    #[test]
    fn t2_hit_and_miss() {
        let hit = sc(
            "Which action avoids interrupting?",
            &[
                ("avoids interrupting", true),
                ("Talk", false),
                ("Shout", false),
                ("Leave", false),
            ],
        );
        assert!(has(&tells(&ctx(), &[hit]), "T2"));
        let miss = sc(
            "Which action is polite?",
            &[
                ("Waiting", true),
                ("Talk", false),
                ("Shout", false),
                ("Leave", false),
            ],
        );
        assert!(!has(&tells(&ctx(), &[miss]), "T2"));
        // cloze answer inside its own gap does not count
        let cl = q(
            json!({"type":"cloze","prompt":"Interrupting {{c1::loses}} sales","decoys":["wins","adds","helps"]}),
        );
        assert!(!has(&tells(&ctx(), &[cl]), "T2"));
        let cl2 = q(
            json!({"type":"cloze","prompt":"Sales: {{c1::loses}} and loses","decoys":["wins","adds","helps"]}),
        );
        assert!(has(&tells(&ctx(), &[cl2]), "T2"));
    }

    #[test]
    fn t3_hit_and_miss() {
        let hit = sc(
            "Pick one",
            &[
                ("Leave.", true),
                ("leave", false),
                ("Stay", false),
                ("Wait", false),
            ],
        );
        assert!(has(&tells(&ctx(), &[hit]), "T3"));
        let miss = sc(
            "Pick one",
            &[
                ("Leave", true),
                ("Go", false),
                ("Stay", false),
                ("Wait", false),
            ],
        );
        assert!(!has(&tells(&ctx(), &[miss]), "T3"));
    }

    #[test]
    fn t4_hit_and_miss() {
        let a = q(
            json!({"type":"typed_answer","prompt":"Translate: interrupting","answers":["Interrumpir"]}),
        );
        let b = sc(
            "Which word?",
            &[
                ("interrumpir", true),
                ("Stay", false),
                ("Wait", false),
                ("Go", false),
            ],
        );
        let ts = tells(&ctx(), &[a.clone(), b]);
        assert!(ts.iter().any(|t| t.code == "T4" && t.quiz == Some(1)));
        let c = sc(
            "Which word?",
            &[
                ("Esperar", true),
                ("Stay", false),
                ("Wait", false),
                ("Go", false),
            ],
        );
        assert!(!has(&tells(&ctx(), &[a, c]), "T4"));
    }

    #[test]
    fn t5_hit_and_miss() {
        let multi = q(json!({"type":"multi_choice","prompt":"Select","options":
            [{"text":"A1","correct":true},{"text":"B1","correct":false},{"text":"C1","correct":false}]}));
        assert!(has(&tells(&ctx(), &[multi]), "T5"));
        let tf = |a: bool| q(json!({"type":"true_false","prompt":"S","answer":a}));
        let same = tells(&ctx(), &[tf(true), tf(true)]);
        assert!(same.iter().any(|t| t.code == "T5" && t.quiz.is_none()));
        assert!(!has(&tells(&ctx(), &[tf(true), tf(false)]), "T5"));
        let three = sc("Pick", &[("Leave", true), ("Go", false), ("Stay", false)]);
        assert!(has(&tells(&ctx(), &[three]), "T5"));
        let four = sc(
            "Pick",
            &[
                ("Leave", true),
                ("Go", false),
                ("Stay", false),
                ("Wait", false),
            ],
        );
        assert!(!has(&tells(&ctx(), &[four]), "T5"));
    }

    #[test]
    fn t6_hit_and_miss() {
        let stale =
            q(json!({"type":"typed_answer","prompt":"Translate: calling","answers":["llamar"]}));
        assert!(has(&tells(&ctx(), &[stale]), "T6"));
        let fresh = q(
            json!({"type":"typed_answer","prompt":"Translate: Interrupting the customer","answers":["Interrumpir al cliente"]}),
        );
        assert!(!has(&tells(&ctx(), &[fresh]), "T6"));
        let mut long = ctx();
        long.face = "x ".repeat(100);
        let stale2 =
            q(json!({"type":"typed_answer","prompt":"Translate: calling","answers":["llamar"]}));
        let mut long_back = long.clone();
        long_back.back = "y ".repeat(100);
        assert!(!has(&tells(&long_back, &[stale2]), "T6"));
    }

    #[test]
    fn t7_hit_and_miss() {
        let none = q(json!({"type":"cloze","prompt":"A {{c1::loses}} and {{c2::gains}} things"}));
        assert!(
            tells(&ctx(), &[none])
                .iter()
                .any(|t| t.code == "T7" && t.message.contains("decoys"))
        );
        let hint = q(
            json!({"type":"cloze","prompt":"A {{c1::loses::loses it}} things",
            "decoys":["wins","adds","helps","fixes"]}),
        );
        assert!(
            tells(&ctx(), &[hint])
                .iter()
                .any(|t| t.message.contains("hint gives away"))
        );
        let small = q(
            json!({"type":"cloze","prompt":"A {{c1::loses::to lose}} things","decoys":["wins","adds"]}),
        );
        assert!(
            tells(&ctx(), &[small])
                .iter()
                .any(|t| t.message.contains("hints plus"))
        );
        let ok = q(
            json!({"type":"cloze","prompt":"A {{c1::loses::verb}} things",
            "decoys":["wins","adds","helps","fixes","moves"]}),
        );
        assert!(!has(&tells(&ctx(), &[ok]), "T7"));
    }

    #[test]
    fn t8_hit_and_miss() {
        for p in [
            "What does this phrase mean?",
            "Что значит эта фраза?",
            "Що означає ця фраза?",
            "Qué significa esta frase",
            "See the text above",
        ] {
            let hit = q(json!({"type":"true_false","prompt":p,"answer":true}));
            assert!(has(&tells(&ctx(), &[hit]), "T8"), "{p}");
        }
        let bold = q(
            json!({"type":"true_false","prompt":"Does **tengo hambre** in this phrase mean hungry?","answer":true}),
        );
        assert!(!has(&tells(&ctx(), &[bold]), "T8"));
        let miss = q(json!({"type":"true_false","prompt":"Is the sky blue?","answer":true}));
        assert!(!has(&tells(&ctx(), &[miss]), "T8"));
    }

    #[test]
    fn t9_hit_and_miss() {
        let empty = CardCtx {
            face: "  ".into(),
            ..CardCtx::default()
        };
        let a =
            q(json!({"type":"true_false","prompt":"Is it polite?","answer":true,"audio":"face"}));
        assert!(has(&tells(&empty, std::slice::from_ref(&a)), "T9"));
        assert!(!has(&tells(&ctx(), &[a]), "T9"));
        let leak = sc(
            "Customer says: Interrumpir al cliente. Best reply?",
            &[
                ("Wait", true),
                ("Go", false),
                ("Stay", false),
                ("Leave", false),
            ],
        );
        let mut leak = leak;
        leak.audio = Some(QuizAudio::Face);
        assert!(has(&tells(&ctx(), &[leak]), "T9"));
    }

    #[test]
    fn silent_side_renders_and_tells() {
        let a =
            q(json!({"type":"true_false","prompt":"Is it polite?","answer":true,"audio":"back"}));
        let c = ctx(); // back is not playable
        let out = render_card(&c, std::slice::from_ref(&a));
        assert!(out.contains("Audio: back — SILENT (that side has no audio and no TTS)"));
        let ts = tells(&c, std::slice::from_ref(&a));
        let t9 = ts.iter().find(|t| t.code == "T9").unwrap();
        assert!(t9.message.contains("the quiz will be silent"));
        let mut c2 = ctx();
        c2.back_has_audio = true;
        assert!(render_card(&c2, &[a]).contains("Audio: plays the back"));
    }

    #[test]
    fn from_card_counts_tts_as_playable() {
        let card: crate::dto::CardDto = serde_json::from_value(json!({
            "id":"11111111-1111-1111-1111-111111111111","version":1,"orderNumber":1,
            "face":{"text":"a","tts":{"language":"es-ES"}},
            "back":{"text":"b"}
        }))
        .unwrap();
        let c = CardCtx::from_card(&card);
        assert!(c.face_has_audio && !c.back_has_audio);
    }

    #[test]
    fn t10_hit_and_miss() {
        for p in ["a\\nb", "a<br>b", "a</b>", "a&nbsp;b", "a **b"] {
            let hit = q(json!({"type":"true_false","prompt":p,"answer":true}));
            assert!(has(&tells(&ctx(), &[hit]), "T10"), "{p}");
        }
        let miss = q(json!({"type":"true_false","prompt":"a **b** c\nd","answer":true}));
        assert!(!has(&tells(&ctx(), &[miss]), "T10"));
    }

    #[test]
    fn render_cloze_with_decoys() {
        let c = q(
            json!({"type":"cloze","prompt":"Перебивання {{c1::гальмує::verb}} продаж\nтут {{c2::сильно}}.",
            "decoys":["прискорює","доповнює"],"explanation":"Бо так."}),
        );
        let s = render_quiz(1, 1, &c, &ctx());
        assert!(s.contains("Quiz 1/1 · cloze (adds to rotation)"));
        assert!(s.contains("Prompt: Перебивання [1] (hint: verb) продаж / тут [2]."));
        assert!(s.contains("Gaps: 1=гальмує 2=сильно"));
        assert!(s.contains("Level 1 word bank: гальмує | доповнює | прискорює | сильно"));
        assert!(s.contains("Explanation: Бо так."));
    }

    #[test]
    fn render_single_choice_with_audio() {
        let mut s = sc(
            "Customer says it. Best reply?",
            &[
                ("Wait", true),
                ("Go", false),
                ("Stay", false),
                ("Leave", false),
            ],
        );
        s.audio = Some(QuizAudio::Face);
        let r = render_quiz(2, 3, &s, &ctx());
        assert!(r.contains("Quiz 2/3 · single_choice (replaces \"pick the meaning\")"));
        assert!(r.contains("Audio: plays the face"));
        assert!(r.contains("  ✓ Wait"));
        assert!(r.contains("  ✗ Go"));
        assert!(r.contains("level") || r.contains("Level 1 shows ✓ + 2 random ✗ of 4"));
        assert!(r.contains("Explanation: — (none)"));
    }

    #[test]
    fn render_other_types() {
        let tf = q(json!({"type":"true_false","prompt":"S","answer":false}));
        assert!(render_quiz(1, 1, &tf, &ctx()).contains("Answer: False"));
        let ty =
            q(json!({"type":"typed_answer","prompt":"P","answers":["a","b"],"caseSensitive":true}));
        let r = render_quiz(1, 1, &ty, &ctx());
        assert!(
            r.contains("replaces \"translate and type\"")
                && r.contains("  ✓ a")
                && r.contains("Case sensitive")
        );
        let o = q(json!({"type":"order","prompt":"P","items":["x","y"],"decoys":["z"]}));
        let r = render_quiz(1, 1, &o, &ctx());
        assert!(r.contains("1. x  2. y") && r.contains("Decoys (level 3): z"));
        let m = q(
            json!({"type":"match","prompt":"P","pairs":[{"left":"l","right":"r"},{"left":"l2","right":"r2"}]}),
        );
        assert!(render_quiz(1, 1, &m, &ctx()).contains("  l → r"));
        let mc = q(
            json!({"type":"multi_choice","prompt":"P","options":[{"text":"a","correct":true},{"text":"b","correct":false}]}),
        );
        let r = render_quiz(1, 1, &mc, &ctx());
        assert!(r.contains("  ✓ a") && r.contains("  ✗ b"));
    }

    #[test]
    fn render_card_lists_remaining_automatic_quizzes() {
        let s = sc(
            "Pick",
            &[
                ("Wait", true),
                ("Go", false),
                ("Stay", false),
                ("Leave", false),
            ],
        );
        let out = render_card(&ctx(), &[s]);
        let line = out
            .lines()
            .find(|l| l.starts_with("Automatic quizzes still shown"))
            .unwrap();
        assert!(line.contains("translate and type") && line.contains("build the phrase"));
        assert!(!line.contains("pick the meaning"));
        assert!(
            out.lines()
                .next()
                .unwrap()
                .contains("Interrumpir al cliente")
        );
        assert!(
            out.ends_with("Answer R1–R6 per quiz (see card-schema), then keep / rewrite / delete.")
        );
        assert_eq!(out.matches("Answer R1–R6").count(), 1);
        let empty = render_card(&ctx(), &[]);
        assert!(empty.contains("pick the meaning, build the phrase, translate and type"));
        assert!(codes(&tells(&ctx(), &[])).is_empty());
    }

    #[test]
    fn parse_gaps_skips_malformed_and_unclosed() {
        assert!(parse_gaps("a {{cx::b}} c").is_empty());
        assert!(parse_gaps("a {{c1:b}} c").is_empty());
        assert!(parse_gaps("a {{c1::open").is_empty());
        let g = parse_gaps("{{c::x}} then {{c2::ok::h}} and {{c3::unclosed");
        assert_eq!(g.len(), 1);
        assert_eq!(
            (g[0].answer.as_str(), g[0].hint.as_deref()),
            ("ok", Some("h"))
        );
        assert!(parse_gaps("{{c0::x}} {{c100::y}}").is_empty());
        assert_eq!(strip_gaps("a {{c1::open"), "a {{c1::open");
        assert_eq!(parse_gaps("ü {{c1::é}}")[0].answer, "é");
    }

    #[test]
    fn t3_tiles_items_and_match_sides() {
        let cl = q(
            json!({"type":"cloze","prompt":"A {{c1::loses}} b","decoys":["Loses.","wins","adds"]}),
        );
        assert!(
            tells(&ctx(), &[cl])
                .iter()
                .any(|t| t.code == "T3" && t.message.contains("word-bank tiles"))
        );
        let o = q(json!({"type":"order","prompt":"P","items":["a b","A  b"]}));
        assert!(
            tells(&ctx(), &[o])
                .iter()
                .any(|t| t.code == "T3" && t.message.contains("items"))
        );
        let m = q(
            json!({"type":"match","prompt":"P","pairs":[{"left":"x","right":"1"},{"left":"y","right":"1"}]}),
        );
        assert!(
            tells(&ctx(), &[m])
                .iter()
                .any(|t| t.code == "T3" && t.message.contains("match sides"))
        );
    }

    fn uk_ctx() -> CardCtx {
        CardCtx {
            face: "Як працювати із запереченням клієнта щодо ціни?".into(),
            back: "Вислухати, уточнити причину, аргументувати цінність, запропонувати рішення"
                .into(),
            face_has_audio: true,
            back_has_audio: false,
            same_language: Some(true),
        }
    }

    #[test]
    fn t6_order_compares_keywords_not_whole_sides() {
        let paraphrased = q(json!({"type":"order",
            "prompt":"Розташуйте кроки роботи із запереченням від першого до останнього",
            "items":["Вислухати клієнта","Уточнити причину","Показати цінність","Запропонувати рішення"]}));
        assert!(!has(&tells(&uk_ctx(), &[paraphrased]), "T6"));
        let stale = q(json!({"type":"order","prompt":"Put the steps in order",
            "items":["Boil water","Add pasta","Drain"]}));
        assert!(has(&tells(&uk_ctx(), &[stale]), "T6"));
        let one_shared = q(json!({"type":"order","prompt":"Order the steps",
            "items":["Interrupt","Something else"]}));
        assert!(has(&tells(&ctx(), &[one_shared]), "T6"));
    }

    #[test]
    fn t11_decoy_mention_in_order_and_cloze_prompts() {
        for p in [
            "Arrange the 4 steps in order (discard 3 extras)",
            "Розташуйте кроки, відкиньте зайві",
            "Расставьте шаги, лишние уберите",
        ] {
            let o = q(json!({"type":"order","prompt":p,"items":["a","b"],"decoys":["c"]}));
            assert!(has(&tells(&ctx(), &[o]), "T11"), "{p}");
        }
        let cloze = q(json!({"type":"cloze",
            "prompt":"Fill the gaps; some tiles are decoys: a {{c1::loses}} b",
            "decoys":["wins","adds","cuts"]}));
        let t = tells(&ctx(), &[cloze]);
        assert!(
            t.iter()
                .any(|t| t.code == "T11" && t.message.contains("level-1 word bank")),
            "{t:?}"
        );
        let clean = q(
            json!({"type":"order","prompt":"From first to last\n\n**extra charge, then refund**",
            "items":["a","b"]}),
        );
        assert!(!has(&tells(&ctx(), &[clean]), "T11"));
        let sc_extra = sc("Is the extra fee allowed?", &[("Yes", true), ("No", false)]);
        assert!(!has(&tells(&ctx(), &[sc_extra]), "T11"));
    }

    #[test]
    fn t12_sentence_slicing() {
        let sliced = |audio: Option<QuizAudio>| {
            let mut o = q(json!({"type":"order","prompt":"Складіть речення",
                "items":["Як працювати…","із запереченням,","клієнта щодо","ціни"]}));
            o.audio = audio;
            o
        };
        let t = tells(&uk_ctx(), &[sliced(Some(QuizAudio::Face))]);
        assert!(
            t.iter()
                .any(|t| t.code == "T12" && t.message.contains("listening alone")),
            "{t:?}"
        );
        let t = tells(&uk_ctx(), &[sliced(None)]);
        assert!(
            t.iter()
                .any(|t| t.code == "T12" && t.message.contains("same language")),
            "{t:?}"
        );
        // A language deck (different scripts) slicing the face is the phrase-building quiz.
        let lang = CardCtx {
            back: "How to handle a price objection?".into(),
            same_language: Some(false),
            ..uk_ctx()
        };
        assert!(!has(&tells(&lang, &[sliced(None)]), "T12"));
        assert!(has(&tells(&lang, &[sliced(Some(QuizAudio::Face))]), "T12"));
        let steps = q(json!({"type":"order","prompt":"P",
            "items":["Вислухати","Уточнити","Запропонувати"]}));
        assert!(!has(&tells(&uk_ctx(), &[steps]), "T12"));
        // Unknown language relation: stay silent (es/en language cards must not be flagged).
        let unknown = CardCtx {
            same_language: None,
            ..uk_ctx()
        };
        assert!(!has(&tells(&unknown, &[sliced(None)]), "T12"));
        let es_en = q(json!({"type":"order","prompt":"P","items":["Interrumpir","al cliente"]}));
        assert!(!has(&tells(&ctx(), std::slice::from_ref(&es_en)), "T12"));
        let es_en_known = CardCtx {
            same_language: Some(false),
            ..ctx()
        };
        assert!(!has(&tells(&es_en_known, &[es_en]), "T12"));
    }

    #[test]
    fn t6_skips_audio_quiz_and_t7_small_bank() {
        let mut a =
            q(json!({"type":"typed_answer","prompt":"Type what you hear","answers":["calling"]}));
        assert!(has(&tells(&ctx(), std::slice::from_ref(&a)), "T6"));
        a.audio = Some(QuizAudio::Face);
        assert!(!has(&tells(&ctx(), &[a]), "T6"));
        let small =
            q(json!({"type":"cloze","prompt":"A {{c1::loses}} b","decoys":["wins","adds"]}));
        assert!(
            tells(&ctx(), &[small])
                .iter()
                .any(|t| t.message.contains("word bank has only 3 tiles"))
        );
    }

    #[test]
    fn render_card_no_automatic_left_and_card_level_tell() {
        let s = sc(
            "Pick",
            &[
                ("Wait", true),
                ("Go", false),
                ("Stay", false),
                ("Leave", false),
            ],
        );
        let o = q(json!({"type":"order","prompt":"P","items":["a","b"]}));
        let t = q(json!({"type":"typed_answer","prompt":"P","answers":["a"]}));
        assert!(
            render_card(&ctx(), &[s, o, t])
                .contains("Automatic quizzes still shown: none of the replaceable ones")
        );
        let tf = q(json!({"type":"true_false","prompt":"S","answer":true}));
        assert!(render_card(&ctx(), &[tf.clone(), tf]).contains("- T5 card: all true_false"));
    }

    #[test]
    fn true_false_without_answer_renders_missing() {
        let tf = q(json!({"type":"true_false","prompt":"S"}));
        let out = render_card(&ctx(), &[tf]);
        assert!(out.contains("Answer: — (missing)"), "{out}");
    }

    #[test]
    fn tells_and_render_cap_the_quiz_count() {
        let tf = q(json!({"type":"true_false","prompt":"S","answer":true}));
        let many = vec![tf; QUIZ_RENDER_MAX + 5];
        let out = render_card(&ctx(), &many);
        assert!(out.contains(&format!("Quiz {QUIZ_RENDER_MAX}/{QUIZ_RENDER_MAX}")));
        assert!(!out.contains(&format!("Quiz {}/", QUIZ_RENDER_MAX + 1)));
        assert!(
            out.contains("Note: 5 more quizzes not shown; do not send `quizzes` back"),
            "{out}"
        );
    }

    fn bare(face: &str, back: &str) -> CardCtx {
        CardCtx {
            face: face.into(),
            back: back.into(),
            ..CardCtx::default()
        }
    }

    #[test]
    fn t6_order_short_sides_fall_back_to_whole_side_check() {
        let short = bare("Go on", "Ir ya");
        let stale = q(json!({"type":"order","prompt":"Order","items":["x","y"]}));
        assert!(has(&tells(&short, &[stale]), "T6"));
        let fresh = q(json!({"type":"order","prompt":"Order: go on","items":["Ir","ya"]}));
        assert!(!has(&tells(&short, &[fresh]), "T6"));
    }

    #[test]
    fn t6_order_single_keyword_side_needs_one_shared_stem() {
        let one = bare("Steps", "");
        let shares = q(json!({"type":"order","prompt":"Order","items":["Steps","b"]}));
        assert!(!has(&tells(&one, &[shares]), "T6"));
        let none = q(json!({"type":"order","prompt":"Arrange","items":["a","b"]}));
        assert!(has(&tells(&one, &[none]), "T6"));
    }

    #[test]
    fn t6_order_ignores_prompt_wording_on_english_cards() {
        let c = bare(
            "What is the order of the TCP handshake?",
            "SYN, SYN-ACK, ACK",
        );
        let stale = q(json!({"type":"order",
            "prompt":"What are the steps to cook pasta? Put them in order",
            "items":["Boil water","Add pasta","Drain"]}));
        assert!(has(&tells(&c, &[stale]), "T6"));
    }

    #[test]
    fn t11_ignores_gap_answers_and_code_fences() {
        let gap = q(
            json!({"type":"cloze","prompt":"Fill the gap: an {{c1::extra}} fee","decoys":["a","b","c"]}),
        );
        assert!(!has(&tells(&ctx(), &[gap]), "T11"));
        let fenced = q(
            json!({"type":"order","prompt":"Order the lines\n```\nlet extra = 1;\n```","items":["a","b"],"decoys":["c"]}),
        );
        assert!(!has(&tells(&ctx(), &[fenced]), "T11"));
        let outside = q(
            json!({"type":"order","prompt":"Discard extras\n```\nlet x = 1;\n```","items":["a","b"]}),
        );
        assert!(has(&tells(&ctx(), &[outside]), "T11"));
    }

    #[test]
    fn t11_ambiguous_words_need_decoys() {
        let p = "Put the steps for refunding an extra fee in order";
        let none = q(json!({"type":"order","prompt":p,"items":["a","b"]}));
        assert!(!has(&tells(&ctx(), &[none]), "T11"));
        let with = q(json!({"type":"order","prompt":p,"items":["a","b"],"decoys":["c"]}));
        assert!(has(&tells(&ctx(), &[with]), "T11"));
        let uk = q(
            json!({"type":"order","prompt":"Приберіть зайву плитку","items":["a","b"],"decoys":["c"]}),
        );
        assert!(has(&tells(&ctx(), &[uk]), "T11"));
    }

    #[test]
    fn t11_order_message_and_spanish_words() {
        let o = q(
            json!({"type":"order","prompt":"Ordena los pasos; descarta los señuelos","items":["a","b"]}),
        );
        let t = tells(&ctx(), &[o]);
        assert!(
            t.iter()
                .any(|t| t.code == "T11" && t.message.contains("only at level 3")),
            "{t:?}"
        );
    }

    #[test]
    fn t12_guards_single_item_and_wordless_face() {
        let one = q(
            json!({"type":"order","prompt":"P","items":["Як працювати із запереченням клієнта щодо ціни?"]}),
        );
        assert!(!has(&tells(&uk_ctx(), &[one]), "T12"));
        let wordless = CardCtx {
            face: "…".into(),
            ..uk_ctx()
        };
        let punct = q(json!({"type":"order","prompt":"P","items":["…","!"]}));
        assert!(!has(&tells(&wordless, &[punct]), "T12"));
    }
}
