//! Learner view of one author quiz.

use super::{CardCtx, cloze_tiles, one_line, parse_gaps};
use crate::dto::{AuthorQuiz, QuizAudio, QuizType};

fn type_label(t: QuizType) -> &'static str {
    match t {
        QuizType::SingleChoice => "single_choice",
        QuizType::MultiChoice => "multi_choice",
        QuizType::TrueFalse => "true_false",
        QuizType::TypedAnswer => "typed_answer",
        QuizType::Cloze => "cloze",
        QuizType::Order => "order",
        QuizType::Match => "match",
    }
}

fn replaces(t: QuizType) -> Option<&'static str> {
    match t {
        QuizType::SingleChoice => Some("pick the meaning"),
        QuizType::Order => Some("build the phrase"),
        QuizType::TypedAnswer => Some("translate and type"),
        _ => None,
    }
}

fn mark(ok: bool) -> &'static str {
    if ok { "✓" } else { "✗" }
}

fn cloze_prompt(prompt: &str) -> String {
    let mut s = String::new();
    let mut last = 0;
    for (i, g) in parse_gaps(prompt).iter().enumerate() {
        s.push_str(&prompt[last..g.start]);
        s.push_str(&format!("[{}]", i + 1));
        if let Some(h) = &g.hint {
            s.push_str(&format!(" (hint: {h})"));
        }
        last = g.end;
    }
    s.push_str(&prompt[last..]);
    s
}

/// `Quiz i/n · <type> (...)` plus the learner view, one quiz. `i` is 1-based.
pub fn render_quiz(i: usize, n: usize, q: &AuthorQuiz, ctx: &CardCtx) -> String {
    let mut l: Vec<String> = Vec::new();
    let how = match replaces(q.quiz_type) {
        Some(r) => format!("replaces \"{r}\""),
        None => "adds to rotation".to_string(),
    };
    l.push(format!(
        "Quiz {i}/{n} · {} ({how})",
        type_label(q.quiz_type)
    ));
    if let Some(a) = q.audio {
        let (side, has) = match a {
            QuizAudio::Face => ("face", ctx.face_has_audio),
            QuizAudio::Back => ("back", ctx.back_has_audio),
        };
        if has {
            l.push(format!("Audio: plays the {side}"));
        } else {
            l.push(format!(
                "Audio: {side} — SILENT (that side has no audio and no TTS)"
            ));
        }
    }
    let prompt = if q.quiz_type == QuizType::Cloze {
        cloze_prompt(&q.prompt)
    } else {
        q.prompt.clone()
    };
    l.push(format!("Prompt: {}", one_line(&prompt)));

    match q.quiz_type {
        QuizType::SingleChoice | QuizType::MultiChoice => {
            let opts = q.options.as_deref().unwrap_or_default();
            for o in opts {
                l.push(format!("  {} {}", mark(o.correct), one_line(&o.text)));
            }
            if q.quiz_type == QuizType::SingleChoice && opts.len() > 3 {
                l.push(format!(
                    "Level 1 shows ✓ + 2 random ✗ of {} options; levels 2–3 show all.",
                    opts.len()
                ));
            }
        }
        QuizType::TrueFalse => {
            l.push(format!(
                "Answer: {}",
                if q.answer == Some(true) {
                    "True"
                } else {
                    "False"
                }
            ));
        }
        QuizType::TypedAnswer => {
            for a in q.answers.as_deref().unwrap_or_default() {
                l.push(format!("  ✓ {}", one_line(a)));
            }
            if q.case_sensitive == Some(true) {
                l.push("Case sensitive.".into());
            }
        }
        QuizType::Cloze => {
            let gaps = parse_gaps(&q.prompt);
            let g: Vec<String> = gaps
                .iter()
                .enumerate()
                .map(|(i, g)| format!("{}={}", i + 1, g.answer))
                .collect();
            l.push(format!("Gaps: {}", g.join(" ")));
            let mut tiles = cloze_tiles(q);
            tiles.sort_by_key(|t| (t.to_lowercase(), t.clone()));
            l.push(format!("Level 1 word bank: {}", tiles.join(" | ")));
            l.push("Level 2: typed, first letters shown. Level 3: typed.".into());
        }
        QuizType::Order => {
            let items: Vec<String> = q
                .items
                .iter()
                .flatten()
                .enumerate()
                .map(|(i, it)| format!("{}. {}", i + 1, one_line(it)))
                .collect();
            l.push(format!("Items in order: {}", items.join("  ")));
            let decoys = q.decoys.as_deref().unwrap_or_default();
            if !decoys.is_empty() {
                l.push(format!("Decoys (level 3): {}", decoys.join(" | ")));
            }
        }
        QuizType::Match => {
            for p in q.pairs.iter().flatten() {
                l.push(format!("  {} → {}", one_line(&p.left), one_line(&p.right)));
            }
        }
    }

    match q
        .explanation
        .as_deref()
        .map(str::trim)
        .filter(|e| !e.is_empty())
    {
        Some(e) => l.push(format!("Explanation: {}", one_line(e))),
        None => l.push("Explanation: — (none)".into()),
    }
    l.join("\n")
}
