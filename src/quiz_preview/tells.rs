//! Mechanical "tells": cheap deterministic heuristics, never blocking.

use super::{CardCtx, cloze_tiles, contains_word, fold, parse_gaps, strip_gaps};
use crate::dto::{AuthorQuiz, QUIZ_RENDER_MAX, QuizAudio, QuizType};
use std::collections::HashSet;

/// One flagged problem. `quiz` is the 0-based index of the quiz, `None` for a card-level tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tell {
    pub code: &'static str,
    pub quiz: Option<usize>,
    pub message: String,
}

const DEICTIC_EN: &[&str] = &[
    "this phrase",
    "this sentence",
    "this line",
    "this word",
    "this card",
    "above",
    "shown",
];
const DEICTIC_ES: &[&str] = &["esta frase", "esta línea", "esta palabra", "arriba"];
const DEICTIC_UK: &[&str] = &["ця фраза", "цей рядок", "це слово", "цю фразу", "вище"];
const DEICTIC_RU: &[&str] = &["эта фраза", "эту фразу", "эта строка", "это слово", "выше"];

/// Words that tell the learner about decoys in any prompt (T11). Matched as whole words.
const DECOY_WORDS: &[&str] = &[
    "decoy",
    "decoys",
    "distractor",
    "distractors",
    "discard",
    "superfluous",
    "señuelo",
    "señuelos",
    "distractores",
    "відкинь",
    "відкиньте",
    "отбрось",
    "отбросьте",
];

/// Everyday words that only count as a decoy mention when the quiz actually has decoys
/// ("an extra fee" is a normal prompt otherwise). Matched as whole words.
const AMBIGUOUS_DECOY_WORDS: &[&str] = &[
    "extra",
    "extras",
    "sobra",
    "sobran",
    "sobrante",
    "sobrantes",
    "descarta",
    "descarte",
    "зайві",
    "зайвий",
    "зайве",
    "зайва",
    "зайву",
    "зайвого",
    "зайвими",
    "зайвих",
    "лишние",
    "лишний",
    "лишнее",
    "лишняя",
    "лишнюю",
    "лишнего",
    "лишними",
    "лишних",
];

const MIN_ANSWER_CHARS: usize = 3;
const STALE_MAX_CHARS: usize = 120;
/// T6 on `order`: words this long count as keywords, compared by their first `STEM_CHARS`
/// characters so inflected forms ("клієнт" / "клієнта") still match.
const KEYWORD_MIN_CHARS: usize = 4;
const STEM_CHARS: usize = 5;
const ORDER_SHARED_KEYWORDS: usize = 2;

fn tell(code: &'static str, quiz: Option<usize>, message: impl Into<String>) -> Tell {
    Tell {
        code,
        quiz,
        message: message.into(),
    }
}

fn options(q: &AuthorQuiz) -> &[crate::dto::QuizOption] {
    q.options.as_deref().unwrap_or_default()
}

fn end_punct(s: &str) -> Option<char> {
    s.trim()
        .chars()
        .next_back()
        .filter(|c| !c.is_alphanumeric())
}

/// Every right answer of a quiz, folded (empty for true_false).
fn right_answers(q: &AuthorQuiz) -> HashSet<String> {
    match q.quiz_type {
        QuizType::SingleChoice | QuizType::MultiChoice => options(q)
            .iter()
            .filter(|o| o.correct)
            .map(|o| fold(&o.text))
            .collect(),
        QuizType::TypedAnswer => q.answers.iter().flatten().map(|a| fold(a)).collect(),
        QuizType::Cloze => parse_gaps(&q.prompt)
            .iter()
            .map(|g| fold(&g.answer))
            .collect(),
        QuizType::Order => q.items.iter().flatten().map(|a| fold(a)).collect(),
        QuizType::Match => q
            .pairs
            .iter()
            .flatten()
            .flat_map(|p| [fold(&p.left), fold(&p.right)])
            .collect(),
        QuizType::TrueFalse => HashSet::new(),
    }
}

fn has_dup<'a>(items: impl IntoIterator<Item = &'a String>) -> bool {
    let mut seen = HashSet::new();
    items.into_iter().any(|s| !seen.insert(fold(s)))
}

/// All text fields of a quiz (for T10).
fn text_fields(q: &AuthorQuiz) -> Vec<&str> {
    let mut v = vec![q.prompt.as_str()];
    v.extend(q.explanation.as_deref());
    v.extend(options(q).iter().map(|o| o.text.as_str()));
    v.extend(q.answers.iter().flatten().map(String::as_str));
    v.extend(q.items.iter().flatten().map(String::as_str));
    v.extend(q.decoys.iter().flatten().map(String::as_str));
    for p in q.pairs.iter().flatten() {
        v.push(&p.left);
        v.push(&p.right);
    }
    v
}

/// Stems (first `STEM_CHARS` chars, lowercase) of the words of at least `KEYWORD_MIN_CHARS`.
fn keyword_stems(s: &str) -> HashSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= KEYWORD_MIN_CHARS)
        .map(|w| w.to_lowercase().chars().take(STEM_CHARS).collect())
        .collect()
}

/// Lowercase words only: punctuation, ellipses and spacing dropped.
fn words_only(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The prompt without its `**bold**` material and code fences: the instruction part only.
fn instruction_text(prompt: &str) -> String {
    let mut s = String::new();
    for (k, part) in prompt.split("```").enumerate() {
        if k % 2 == 0 {
            for (j, seg) in part.split("**").enumerate() {
                if j % 2 == 0 {
                    s.push_str(seg);
                    s.push(' ');
                }
            }
        }
    }
    s
}

fn t1(i: usize, q: &AuthorQuiz, out: &mut Vec<Tell>) {
    if !matches!(q.quiz_type, QuizType::SingleChoice | QuizType::MultiChoice) {
        return;
    }
    let (right, wrong): (Vec<_>, Vec<_>) = options(q).iter().partition(|o| o.correct);
    if right.is_empty() || wrong.is_empty() {
        return;
    }
    let len = |s: &str| s.trim().chars().count();
    let max_wrong = wrong.iter().map(|o| len(&o.text)).max().unwrap_or(0);
    let longest = if q.quiz_type == QuizType::SingleChoice {
        right.iter().any(|o| len(&o.text) * 4 > max_wrong * 5)
    } else {
        let min_right = right.iter().map(|o| len(&o.text)).min().unwrap_or(0);
        min_right > max_wrong
    };
    if longest {
        out.push(tell(
            "T1",
            Some(i),
            "the right option is clearly the longest; make the options the same length",
        ));
    }
    let rp: HashSet<_> = right.iter().map(|o| end_punct(&o.text)).collect();
    let wp: HashSet<_> = wrong.iter().map(|o| end_punct(&o.text)).collect();
    if rp.is_disjoint(&wp) {
        out.push(tell(
            "T1",
            Some(i),
            "right and wrong options end differently (punctuation); make them uniform",
        ));
    }
}

fn t2(i: usize, q: &AuthorQuiz, out: &mut Vec<Tell>) {
    let prompt = if q.quiz_type == QuizType::Cloze {
        fold(&strip_gaps(&q.prompt))
    } else {
        fold(&q.prompt)
    };
    let mut answers: Vec<String> = match q.quiz_type {
        QuizType::SingleChoice | QuizType::MultiChoice => options(q)
            .iter()
            .filter(|o| o.correct)
            .map(|o| o.text.clone())
            .collect(),
        QuizType::TypedAnswer => q.answers.clone().unwrap_or_default(),
        QuizType::Cloze => parse_gaps(&q.prompt)
            .into_iter()
            .map(|g| g.answer)
            .collect(),
        QuizType::Match => q
            .pairs
            .iter()
            .flatten()
            .flat_map(|p| [p.left.clone(), p.right.clone()])
            .collect(),
        _ => Vec::new(),
    };
    answers.sort();
    answers.dedup();
    if let Some(a) = answers.iter().find(|a| {
        let f = fold(a);
        f.chars().count() >= MIN_ANSWER_CHARS && contains_word(&prompt, &f)
    }) {
        out.push(tell(
            "T2",
            Some(i),
            format!("the answer \"{}\" already appears in the prompt", a.trim()),
        ));
    }
}

fn t3(i: usize, q: &AuthorQuiz, out: &mut Vec<Tell>) {
    let mut dup = |what: &str, d: bool| {
        if d {
            out.push(tell(
                "T3",
                Some(i),
                format!("duplicate {what} (equal after folding case/spaces/punctuation)"),
            ));
        }
    };
    let opts: Vec<String> = options(q).iter().map(|o| o.text.clone()).collect();
    dup("options", has_dup(&opts));
    dup("items", has_dup(q.items.iter().flatten()));
    if q.quiz_type == QuizType::Cloze {
        dup("word-bank tiles", has_dup(&cloze_tiles(q)));
    } else {
        dup("decoys", has_dup(q.decoys.iter().flatten()));
    }
    let lefts: Vec<String> = q.pairs.iter().flatten().map(|p| p.left.clone()).collect();
    let rights: Vec<String> = q.pairs.iter().flatten().map(|p| p.right.clone()).collect();
    dup("match sides", has_dup(&lefts) || has_dup(&rights));
}

fn t5(i: usize, q: &AuthorQuiz, out: &mut Vec<Tell>) {
    match q.quiz_type {
        QuizType::MultiChoice if options(q).iter().filter(|o| o.correct).count() == 1 => out.push(
            tell("T5", Some(i), "multi_choice with exactly one right option; use single_choice or add a second right one"),
        ),
        QuizType::SingleChoice if options(q).len() < 4 => out.push(tell(
            "T5",
            Some(i),
            "single_choice with fewer than 4 options (level 1 shows 3); write 4–6 plausible options",
        )),
        _ => {}
    }
}

fn t6(i: usize, q: &AuthorQuiz, ctx: &CardCtx, out: &mut Vec<Tell>) {
    if !matches!(
        q.quiz_type,
        QuizType::SingleChoice | QuizType::TypedAnswer | QuizType::Order
    ) || q.audio.is_some()
    {
        return;
    }
    let short = |s: &str| {
        let f = fold(s);
        (!f.is_empty() && s.chars().count() <= STALE_MAX_CHARS).then_some(f)
    };
    let refs: Vec<String> = [short(&ctx.face), short(&ctx.back)]
        .into_iter()
        .flatten()
        .collect();
    if q.quiz_type == QuizType::Order {
        // Steps are usually paraphrased, so compare keywords, not the whole side (#174).
        let sides = keyword_stems(&format!("{} {}", ctx.face, ctx.back));
        if !sides.is_empty() {
            // Items only: prompt wording ("order", "steps", "what") would count as shared.
            let quiz: HashSet<String> = q
                .items
                .iter()
                .flatten()
                .flat_map(|s| keyword_stems(s))
                .collect();
            if sides.intersection(&quiz).count() < sides.len().min(ORDER_SHARED_KEYWORDS) {
                out.push(tell(
                    "T6",
                    Some(i),
                    "the prompt and items share almost no keywords with the face and back; the quiz may be stale after a card edit",
                ));
            }
            return;
        }
    }
    if refs.is_empty() {
        return;
    }
    let mut hay = fold(&q.prompt);
    for o in options(q) {
        hay.push(' ');
        hay.push_str(&fold(&o.text));
    }
    for s in q.answers.iter().flatten().chain(q.items.iter().flatten()) {
        hay.push(' ');
        hay.push_str(&fold(s));
    }
    if !refs.iter().any(|r| hay.contains(r.as_str())) {
        out.push(tell(
            "T6",
            Some(i),
            "neither the face nor the back text appears in the quiz; it may be stale after a card edit",
        ));
    }
}

fn t7(i: usize, q: &AuthorQuiz, out: &mut Vec<Tell>) {
    if q.quiz_type != QuizType::Cloze {
        return;
    }
    let gaps = parse_gaps(&q.prompt);
    let tiles = cloze_tiles(q).len();
    let has_decoys = q.decoys.as_ref().is_some_and(|d| !d.is_empty());
    if !has_decoys {
        out.push(tell(
            "T7",
            Some(i),
            format!("cloze has no decoys (word bank of {tiles}); add 3–4 same-category decoys"),
        ));
    } else if tiles <= 3 {
        out.push(tell(
            "T7",
            Some(i),
            format!("word bank has only {tiles} tiles; add decoys"),
        ));
    }
    if let Some(g) = gaps.iter().find(|g| {
        g.hint.as_ref().is_some_and(|h| {
            let (h, a) = (fold(h), fold(&g.answer));
            !a.is_empty() && (h == a || h.contains(&a))
        })
    }) {
        out.push(tell(
            "T7",
            Some(i),
            format!("the hint gives away the answer \"{}\"", g.answer),
        ));
    }
    if gaps.iter().any(|g| g.hint.is_some()) && tiles <= 4 {
        out.push(tell(
            "T7",
            Some(i),
            "hints plus a word bank of 4 or fewer tiles make the gaps solvable; drop hints or add decoys",
        ));
    }
}

fn has_bold_or_code(p: &str) -> bool {
    p.matches("**").count() >= 2 || p.contains("```")
}

fn t8(i: usize, q: &AuthorQuiz, out: &mut Vec<Tell>) {
    if has_bold_or_code(&q.prompt) {
        return;
    }
    let p = q.prompt.to_lowercase();
    let hit = [DEICTIC_EN, DEICTIC_ES, DEICTIC_UK, DEICTIC_RU]
        .iter()
        .flat_map(|l| l.iter())
        .find(|w| contains_word(&p, w));
    if let Some(w) = hit {
        out.push(tell(
            "T8",
            Some(i),
            format!("the prompt says \"{w}\" but the learner never sees the card; put the material in the prompt (or use audio)"),
        ));
    }
}

fn t9(i: usize, q: &AuthorQuiz, ctx: &CardCtx, out: &mut Vec<Tell>) {
    let Some(a) = q.audio else { return };
    let (side, has) = match a {
        QuizAudio::Face => ("face", ctx.face_has_audio),
        QuizAudio::Back => ("back", ctx.back_has_audio),
    };
    if !has {
        out.push(tell(
            "T9",
            Some(i),
            format!(
                "audio is set but the {side} has no audio or TTS: the quiz will be silent; add audio to the card or drop `audio`"
            ),
        ));
    }
    let f = fold(&ctx.face);
    if a == QuizAudio::Face && f.chars().count() >= 3 && fold(&q.prompt).contains(&f) {
        out.push(tell(
            "T9",
            Some(i),
            "audio: face but the prompt repeats the face text; listening gives itself away",
        ));
    }
}

fn t10(i: usize, q: &AuthorQuiz, out: &mut Vec<Tell>) {
    let mut found: Vec<&str> = Vec::new();
    for f in text_fields(q) {
        if f.contains("\\n") && !found.contains(&"literal \\n") {
            found.push("literal \\n");
        }
        let l = f.to_lowercase();
        if (l.contains("<br") || l.contains("</")) && !found.contains(&"HTML") {
            found.push("HTML");
        }
        if (l.contains("&nbsp;") || l.contains("&amp;")) && !found.contains(&"HTML entity") {
            found.push("HTML entity");
        }
        if f.matches("**").count() % 2 == 1 && !found.contains(&"unbalanced **") {
            found.push("unbalanced **");
        }
    }
    if !found.is_empty() {
        out.push(tell(
            "T10",
            Some(i),
            format!("raw artefacts in text: {}", found.join(", ")),
        ));
    }
}

fn t11(i: usize, q: &AuthorQuiz, out: &mut Vec<Tell>) {
    let text = match q.quiz_type {
        QuizType::Order => instruction_text(&q.prompt),
        QuizType::Cloze => instruction_text(&strip_gaps(&q.prompt)),
        _ => return,
    }
    .to_lowercase();
    let has_decoys = q.decoys.as_ref().is_some_and(|d| !d.is_empty());
    let ambiguous = AMBIGUOUS_DECOY_WORDS.iter().filter(|_| has_decoys);
    if let Some(w) = DECOY_WORDS
        .iter()
        .chain(ambiguous)
        .find(|w| contains_word(&text, w))
    {
        let when = if q.quiz_type == QuizType::Order {
            "order decoys appear only at level 3"
        } else {
            "cloze decoys appear only in the level-1 word bank"
        };
        out.push(tell(
            "T11",
            Some(i),
            format!("the prompt mentions decoys (\"{w}\") but {when}; never mention decoys or their count in the prompt"),
        ));
    }
}

fn t12(i: usize, q: &AuthorQuiz, ctx: &CardCtx, out: &mut Vec<Tell>) {
    let items = q.items.as_deref().unwrap_or_default();
    let face = words_only(&ctx.face);
    if q.quiz_type != QuizType::Order || items.len() < 2 || face.is_empty() {
        return;
    }
    if words_only(&items.join(" ")) != face {
        return;
    }
    if q.audio == Some(QuizAudio::Face) {
        out.push(tell(
            "T12",
            Some(i),
            "the items are the face cut into chunks and audio: face reads them aloud in order; listening alone solves it",
        ));
    } else if ctx.same_language == Some(true) {
        out.push(tell(
            "T12",
            Some(i),
            "the items are the face cut into chunks and face and back look like the same language: on a non-language deck this tests word order, not the steps; order real steps or ideas (keep it only on a language deck)",
        ));
    }
}

/// Runs every mechanical check over a card's quizzes.
pub fn tells(ctx: &CardCtx, quizzes: &[AuthorQuiz]) -> Vec<Tell> {
    // Bounded work (T4 is quadratic): work is capped at `QUIZ_RENDER_MAX` quizzes per card.
    let quizzes = &quizzes[..quizzes.len().min(QUIZ_RENDER_MAX)];
    let mut out = Vec::new();
    for (i, q) in quizzes.iter().enumerate() {
        t1(i, q, &mut out);
        t2(i, q, &mut out);
        t3(i, q, &mut out);
        t5(i, q, &mut out);
        t6(i, q, ctx, &mut out);
        t7(i, q, &mut out);
        t8(i, q, &mut out);
        t9(i, q, ctx, &mut out);
        t10(i, q, &mut out);
        t11(i, q, &mut out);
        t12(i, q, ctx, &mut out);
    }
    // T4: two quizzes testing the same right answers.
    let sets: Vec<HashSet<String>> = quizzes.iter().map(right_answers).collect();
    for j in 1..quizzes.len() {
        if let Some(i) = (0..j).find(|&i| !sets[j].is_empty() && sets[i] == sets[j]) {
            out.push(tell(
                "T4",
                Some(j),
                format!(
                    "tests the same answers as quiz {}; delete or change one",
                    i + 1
                ),
            ));
        }
    }
    // T5 card level: all true_false with the same answer.
    let tf: Vec<_> = quizzes
        .iter()
        .filter(|q| q.quiz_type == QuizType::TrueFalse)
        .map(|q| q.answer)
        .collect();
    if tf.len() >= 2 && tf.iter().all(|a| *a == tf[0]) {
        out.push(tell(
            "T5",
            None,
            "all true_false quizzes have the same answer; mix true and false",
        ));
    }
    out
}
