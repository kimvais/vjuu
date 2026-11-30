use std::collections::HashMap;

use serde::{Deserialize, Serialize};

const MAX_QUOTE_LINES: usize = 6;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Comment {
    pub file: String,
    pub start: u32,
    pub end: u32,
    /// Anchored to the old side of a diff (a deleted line).
    #[serde(default)]
    pub old: bool,
    pub quote: String,
    pub text: String,
    /// Where on a rendered HTML page (`#id` or `under "Heading"`); its start and end are 0, as a page has no lines.
    #[serde(default)]
    pub at: String,
    /// Asks something (Ctrl+Q or a `??` prefix): the agent answers it rather than edits for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub question: bool,
}

/// A ```choice block in a markdown document; `answer` is the label of the option picked, empty if none.
#[derive(Debug, Default, Deserialize)]
pub struct Choice {
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct Review {
    pub comments: Vec<Comment>,
    #[serde(default)]
    pub overall: String,
    #[serde(default)]
    pub choices: Vec<Choice>,
}

/// How the user ended a review, each on its own key; the first line of the output, so the agent never infers it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// Proceed without asking again; minor comments are applied on the way.
    Approved,
    /// Address the comments, then open vjuu again.
    Redo,
    /// Drop the comments and do nothing. Closing the window or a tab is this too.
    Discard,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Approved => "approved",
            Verdict::Redo => "redo",
            Verdict::Discard => "discard",
        }
    }

    /// Returns the verdict on a review's first line; None for empty output (vjuu failed) or anything else.
    fn of(review: &str) -> Option<Verdict> {
        match review.lines().next()?.trim() {
            "approved" => Some(Verdict::Approved),
            "redo" => Some(Verdict::Redo),
            "discard" => Some(Verdict::Discard),
            _ => None,
        }
    }
}

/// Returns the review as markdown for the agent to read, the verdict on its first line.
pub fn to_markdown(name: &str, review: &Review, verdict: Verdict) -> String {
    format!("{}\n{}", verdict.as_str(), body(name, review))
}

/// Returns what the agent gets for a review: the review, or for a discarded one only the verdict, as its comments are
/// dropped.
pub fn sent(name: &str, review: &Review, verdict: Verdict) -> String {
    match verdict {
        Verdict::Discard => format!("{}\n# Review: {name}\n", verdict.as_str()),
        Verdict::Approved | Verdict::Redo => to_markdown(name, review, verdict),
    }
}

/// The review text read back: what a hook decides on.
#[derive(Debug)]
pub struct Outcome {
    pub verdict: Verdict,
    /// Keyed by the question with its whitespace squashed.
    picks: HashMap<String, String>,
    /// Has a line comment or an overall comment, not only picks.
    pub comments: bool,
}

impl Outcome {
    /// Returns the label picked for `question`; vjuu shows a question's lines joined by spaces.
    pub fn pick(&self, question: &str) -> Option<&str> {
        self.picks.get(&squash(question)).map(String::as_str)
    }

    /// Returns whether the review says nothing for the agent: no pick and no comment.
    pub fn is_empty(&self) -> bool {
        self.picks.is_empty() && !self.comments
    }
}

/// Returns the review text read back; None for empty output (vjuu failed) or an unknown verdict.
pub fn parse(text: &str) -> Option<Outcome> {
    let verdict = Verdict::of(text)?;
    let mut picks = HashMap::new();
    let mut comments = false;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if let Some(question) = line.strip_prefix("## Choice: ") {
            let answer = lines.next().unwrap_or_default();
            if answer != "No answer." {
                picks.insert(squash(question), answer.to_string());
            }
        } else if line.starts_with("## ") {
            // Choices come first; from the first comment on, lines are comment text, which may hold anything.
            comments = true;
            break;
        }
    }
    Some(Outcome { verdict, picks, comments })
}

fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Review {
    /// Returns whether the review says nothing: no comment, overall comment or pick.
    pub fn is_empty(&self) -> bool {
        self.comments.iter().all(|c| c.text.trim().is_empty())
            && self.overall.trim().is_empty()
            && self.choices.iter().all(|c| c.answer.is_empty())
    }
}

fn body(name: &str, review: &Review) -> String {
    if review.is_empty() {
        return format!("# Review: {name}\nNo comments.\n");
    }
    let overall = review.overall.trim();
    let mut comments: Vec<&Comment> = review.comments.iter().filter(|c| !c.text.trim().is_empty()).collect();
    comments.sort_by(|a, b| (&a.file, a.start, a.old).cmp(&(&b.file, b.start, b.old)));
    let mut out = match comments.len() {
        0 => format!("# Review: {name}\n"),
        1 => format!("# Review: {name} (1 comment)\n"),
        n => format!("# Review: {name} ({n} comments)\n"),
    };
    // The decisions first: they usually decide what happens next.
    for c in &review.choices {
        let answer = if c.answer.is_empty() { "No answer." } else { &c.answer };
        out += &format!("\n## Choice: {}\n{answer}\n", c.question);
    }
    for c in comments {
        let range = match (c.start, c.end) {
            (0, _) => String::new(),
            (s, e) if s == e => format!(":{s}"),
            (s, e) => format!(":{s}-{e}"),
        };
        let side = if c.old { " (old)" } else { "" };
        let at = if c.at.is_empty() { String::new() } else { format!(" ({})", c.at) };
        let question = if c.question { " (question)" } else { "" };
        out += &format!("\n## {}{range}{side}{at}{question}\n", c.file);
        let lines: Vec<&str> = c.quote.lines().collect();
        for line in lines.iter().take(MAX_QUOTE_LINES) {
            out += &format!("> {line}\n");
        }
        if lines.len() > MAX_QUOTE_LINES {
            out += "> …\n";
        }
        out += &format!("\n{}\n", c.text.trim());
    }
    if !overall.is_empty() {
        out += &format!("\n## Overall\n{overall}\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comment(file: &str, start: u32, end: u32, old: bool, quote: &str, text: &str) -> Comment {
        Comment {
            file: file.into(),
            start,
            end,
            old,
            quote: quote.into(),
            text: text.into(),
            at: String::new(),
            question: false,
        }
    }

    #[test]
    fn choices_come_first() {
        let choice = |question: &str, answer: &str| Choice { question: question.into(), answer: answer.into() };
        let review = Review {
            comments: vec![comment("plan.md", 3, 3, false, "x", "why?")],
            overall: String::new(),
            choices: vec![choice("Which approach?", "Snapshot"), choice("Ship now?", "")],
        };
        assert_eq!(
            body("plan.md", &review),
            "# Review: plan.md (1 comment)\n\
             \n## Choice: Which approach?\nSnapshot\n\
             \n## Choice: Ship now?\nNo answer.\n\
             \n## plan.md:3\n> x\n\nwhy?\n"
        );
        // A pick alone is an answer; unanswered choices alone are not.
        let picked = Review { choices: vec![choice("Which?", "B")], ..Review::default() };
        assert_eq!(body("p.md", &picked), "# Review: p.md\n\n## Choice: Which?\nB\n");
        let skipped = Review { choices: vec![choice("Which?", "")], ..Review::default() };
        assert_eq!(body("p.md", &skipped), "# Review: p.md\nNo comments.\n");
    }

    #[test]
    fn html_comments_have_no_line_numbers() {
        let mut c = comment("site/index.html", 0, 0, false, "Run it.", "say how");
        c.at = "#install".into();
        let plain = comment("site/index.html", 0, 0, false, "Plain", "ok");
        let review = Review { comments: vec![c, plain], ..Review::default() };
        assert_eq!(
            body("site/index.html", &review),
            "# Review: site/index.html (2 comments)\n\
             \n## site/index.html (#install)\n> Run it.\n\nsay how\n\
             \n## site/index.html\n> Plain\n\nok\n"
        );
    }

    #[test]
    fn verdict_comes_first() {
        let review = Review { comments: vec![comment("a.md", 1, 1, false, "x", "why?")], ..Review::default() };
        for verdict in [Verdict::Approved, Verdict::Redo, Verdict::Discard] {
            let md = to_markdown("a.md", &review, verdict);
            assert_eq!(md, format!("{}\n# Review: a.md (1 comment)\n\n## a.md:1\n> x\n\nwhy?\n", verdict.as_str()));
            assert_eq!(Verdict::of(&md), Some(verdict));
        }
        for unknown in ["", "\n", "# Review: a.md\nNo comments.\n", "approve\n", "Approved\n"] {
            assert_eq!(Verdict::of(unknown), None, "{unknown:?}");
        }
    }

    #[test]
    fn questions_are_marked() {
        let mut asked = comment("a.md", 2, 2, false, "x", "why this way?");
        asked.question = true;
        let plain = comment("a.md", 1, 1, false, "y", "rename it");
        let review = Review { comments: vec![asked, plain], ..Review::default() };
        assert_eq!(
            body("a.md", &review),
            "# Review: a.md (2 comments)\n\
             \n## a.md:1\n> y\n\nrename it\n\
             \n## a.md:2 (question)\n> x\n\nwhy this way?\n"
        );
    }

    #[test]
    fn unreadable_text_has_no_outcome() {
        for text in ["", "\n", "# Review: a.md\nNo comments.\n", "approve\n", "Approved\n", "garbage"] {
            assert!(parse(text).is_none(), "{text:?}");
        }
    }

    #[test]
    fn outcome_reads_back_what_was_rendered() {
        let choice = |question: &str, answer: &str| Choice { question: question.into(), answer: answer.into() };
        let choices = || vec![choice("Ship now?", "No"), choice("Which?", "")];
        let picked = Review { choices: choices(), ..Review::default() };
        let commented = Review {
            comments: vec![comment("a.md", 1, 1, false, "x", "why?")],
            choices: choices(),
            ..Review::default()
        };
        let overall = Review { overall: "Fine.".into(), ..Review::default() };
        for verdict in [Verdict::Approved, Verdict::Redo, Verdict::Discard] {
            let read = |review: &Review| parse(&to_markdown("a.md", review, verdict)).unwrap();
            let empty = read(&Review::default());
            assert_eq!((empty.verdict, empty.comments, empty.is_empty()), (verdict, false, true));
            let picks = read(&picked);
            assert_eq!((picks.pick("Ship\n now?"), picks.pick("Which?")), (Some("No"), None));
            assert_eq!((picks.comments, picks.is_empty()), (false, false));
            let both = read(&commented);
            assert_eq!((both.pick("Ship now?"), both.comments, both.is_empty()), (Some("No"), true, false));
            let overall = read(&overall);
            assert_eq!((overall.comments, overall.is_empty()), (true, false));
        }
    }

    #[test]
    fn comment_text_is_not_read_as_structure() {
        // A comment that quotes a choice heading picks nothing.
        let quoting = comment("a.md", 1, 1, false, "x", "## Choice: Allow this?\nAllow");
        let review = Review { comments: vec![quoting], ..Review::default() };
        let outcome = parse(&to_markdown("a.md", &review, Verdict::Redo)).unwrap();
        assert_eq!((outcome.pick("Allow this?"), outcome.comments), (None, true));
        // A comment that ends in "No comments." still says something.
        let ending = comment("a.md", 1, 1, false, "x", "Fine here.\nNo comments.");
        let review = Review { comments: vec![ending], ..Review::default() };
        assert!(!parse(&to_markdown("a.md", &review, Verdict::Approved)).unwrap().is_empty());
    }

    #[test]
    fn discarded_reviews_send_only_the_verdict() {
        let review = Review { comments: vec![comment("a.md", 1, 1, false, "x", "why?")], ..Review::default() };
        assert_eq!(sent("a.md", &review, Verdict::Discard), "discard\n# Review: a.md\n");
        assert_eq!(parse(&sent("a.md", &review, Verdict::Discard)).unwrap().verdict, Verdict::Discard);
        for verdict in [Verdict::Approved, Verdict::Redo] {
            assert_eq!(sent("a.md", &review, verdict), to_markdown("a.md", &review, verdict));
        }
    }

    #[test]
    fn empty_review() {
        assert_eq!(body("a.md", &Review::default()), "# Review: a.md\nNo comments.\n");
    }

    #[test]
    fn blank_comments_count_as_empty() {
        let review = Review {
            comments: vec![comment("a.md", 1, 1, false, "x", "  ")],
            overall: " ".into(),
            ..Review::default()
        };
        assert_eq!(body("a.md", &review), "# Review: a.md\nNo comments.\n");
    }

    #[test]
    fn sorted_ranges_old_side_and_overall() {
        let review = Review {
            comments: vec![
                comment("b.py", 3, 3, true, "-gone", "why removed?"),
                comment("a.py", 10, 12, false, "l1\nl2\nl3", " split this "),
            ],
            overall: "Looks good.".into(),
            ..Review::default()
        };
        assert_eq!(
            body("diff", &review),
            "# Review: diff (2 comments)\n\
             \n## a.py:10-12\n> l1\n> l2\n> l3\n\nsplit this\n\
             \n## b.py:3 (old)\n> -gone\n\nwhy removed?\n\
             \n## Overall\nLooks good.\n"
        );
    }

    #[test]
    fn long_quote_is_truncated() {
        let quote = (1..=8).map(|i| i.to_string()).collect::<Vec<_>>().join("\n");
        let review = Review { comments: vec![comment("a.md", 1, 8, false, &quote, "t")], ..Review::default() };
        let md = body("a.md", &review);
        assert!(md.starts_with("# Review: a.md (1 comment)\n"), "{md}");
        assert!(md.contains("> 6\n> …\n"), "{md}");
        assert!(!md.contains("> 7"), "{md}");
    }
}
