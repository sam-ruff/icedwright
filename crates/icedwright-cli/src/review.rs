//! `cargo icedwright review`: lists pending visual snapshots and accepts or rejects them through
//! the library's `snapshot::review`, asking at the terminal unless told what to do.

use std::fmt::Write as _;
use std::path::Path;

use icedwright::snapshot::review::{self, PendingSnapshot, PendingStore};
use serde::Serialize;

use crate::error::CliError;
use crate::system::Terminal;

/// What to do with every listed snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Ask about each one.
    Ask,
    /// Accept them all.
    AcceptAll,
    /// Reject them all.
    RejectAll,
}

/// How a review went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    /// Snapshots accepted.
    pub accepted: usize,
    /// Snapshots rejected.
    pub rejected: usize,
    /// Snapshots left for later.
    pub skipped: usize,
    /// Snapshots whose decision was refused or failed.
    pub failed: usize,
}

/// What `review` needs besides the store and the terminal.
#[derive(Debug, Clone, Copy)]
pub struct ReviewOptions<'a> {
    /// Only tests whose path contains this.
    pub filter: Option<&'a str>,
    /// What to do.
    pub decision: Decision,
    /// Whether `CI` is set.
    pub ci: bool,
    /// Where the pending snapshots are, for the header.
    pub root: &'a Path,
    /// How many insta snapshots wait for `cargo insta review`.
    pub insta_pending: usize,
}

/// The changed share of a changed snapshot's pixels; `None` for one with no baseline.
fn score(entry: &PendingSnapshot) -> Option<f64> {
    let record = &entry.record;
    match (record.changed, record.total) {
        (Some(changed), Some(total)) if total > 0 => Some(f64::from(changed) / f64::from(total)),
        _ => None,
    }
}

/// One line of the listing.
fn line(entry: &PendingSnapshot) -> String {
    PendingEntry::new(entry).line()
}

/// The schema of `review list --json`.
pub const LIST_SCHEMA: &str = "icedwright/review-list/1";

/// One pending visual snapshot and where its images are.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PendingEntry {
    /// The test's path.
    pub test: String,
    /// `name@variant`.
    pub snapshot: String,
    /// `new`, `changed` or `resized`.
    pub kind: String,
    /// The changed share of its pixels, for a changed snapshot.
    pub score: Option<f64>,
    /// The largest changed share allowed.
    pub max_diff_ratio: f32,
    /// Changed pixels, for a changed snapshot.
    pub changed_pixels: Option<u32>,
    /// The baseline accepting it would write, in the source tree.
    pub baseline: String,
    /// What the test drew.
    pub actual: String,
    /// The baseline it was compared with, when there was one.
    pub expected: String,
    /// The difference image.
    pub diff: String,
}

impl PendingEntry {
    fn new(entry: &PendingSnapshot) -> Self {
        let record = &entry.record;
        Self {
            test: record.test.clone(),
            snapshot: record.snapshot.clone(),
            kind: record.kind.clone(),
            score: score(entry),
            max_diff_ratio: record.max_diff_ratio,
            changed_pixels: record.changed,
            baseline: record.baseline.display().to_string(),
            actual: entry.actual().display().to_string(),
            expected: entry.expected().display().to_string(),
            diff: entry.diff().display().to_string(),
        }
    }

    fn line(&self) -> String {
        let score = match self.score {
            Some(ratio) => format!("score {ratio:.3} > {:.3}", self.max_diff_ratio),
            None => "no baseline".to_owned(),
        };
        format!(
            "  {}   {}   {}   {}\n",
            self.test, self.snapshot, score, self.kind
        )
    }
}

/// `review list`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[must_use]
pub struct ListReport {
    /// [`LIST_SCHEMA`].
    pub schema: &'static str,
    /// Where pending snapshots are kept.
    pub root: String,
    /// How many are listed.
    pub count: usize,
    /// Each one, sorted by test.
    pub snapshots: Vec<PendingEntry>,
    /// How many semantic snapshots wait for `cargo insta review`.
    pub insta_pending: usize,
}

impl ListReport {
    /// The pending snapshots in `store` whose test path contains `filter`.
    pub fn new(
        store: &dyn PendingStore,
        filter: Option<&str>,
        root: &Path,
        insta_pending: usize,
    ) -> Result<Self, CliError> {
        let entries = review::pending(store, filter)?;
        Ok(Self {
            schema: LIST_SCHEMA,
            root: root.display().to_string(),
            count: entries.len(),
            snapshots: entries.iter().map(PendingEntry::new).collect(),
            insta_pending,
        })
    }

    /// The listing `review` prints, with each snapshot's images beneath it.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = format!(
            "{} changed visual snapshots in {}\n\n",
            self.count, self.root
        );
        for listed in &self.snapshots {
            out.push_str(&listed.line());
            let _ = writeln!(out, "      actual    {}", listed.actual);
            if listed.score.is_some() {
                let _ = writeln!(out, "      expected  {}", listed.expected);
                let _ = writeln!(out, "      diff      {}", listed.diff);
            }
        }
        if self.insta_pending > 0 {
            let _ = writeln!(
                out,
                "\n{} semantic snapshots wait for insta; review them with: cargo insta review",
                self.insta_pending
            );
        }
        out
    }
}

/// Applies one decision and reports a refusal without stopping the review.
fn apply(
    store: &dyn PendingStore,
    entry: &PendingSnapshot,
    accept: bool,
    ci: bool,
    term: &mut dyn Terminal,
    summary: &mut Summary,
) {
    let result = if accept {
        review::accept(store, entry, ci)
    } else {
        review::reject(store, entry)
    };
    match result {
        Ok(()) if accept => summary.accepted += 1,
        Ok(()) => summary.rejected += 1,
        Err(error) => {
            summary.failed += 1;
            term.print(&format!("  {}: {error}\n", entry.record.snapshot));
        }
    }
}

enum Answer {
    Accept,
    Reject,
    Skip,
    AcceptAll,
    Quit,
}

fn ask(term: &mut dyn Terminal) -> Result<Answer, CliError> {
    loop {
        term.print("[a]ccept  [r]eject  [s]kip  [A]ccept all  [q]uit > ");
        let Some(input) = term.read_line()? else {
            return Ok(Answer::Quit);
        };
        match input.trim() {
            "a" => return Ok(Answer::Accept),
            "r" => return Ok(Answer::Reject),
            "s" => return Ok(Answer::Skip),
            "A" => return Ok(Answer::AcceptAll),
            "q" => return Ok(Answer::Quit),
            _ => term.print("answer a, r, s, A or q\n"),
        }
    }
}

/// Lists the pending snapshots, then accepts or rejects them as `options` says.
pub fn run(
    store: &dyn PendingStore,
    term: &mut dyn Terminal,
    options: &ReviewOptions<'_>,
) -> Result<Summary, CliError> {
    let entries = review::pending(store, options.filter)?;
    let mut summary = Summary::default();
    term.print(&format!(
        "{} changed visual snapshots in {}\n\n",
        entries.len(),
        options.root.display()
    ));
    for entry in &entries {
        term.print(&line(entry));
    }
    if !entries.is_empty() {
        term.print("\n");
    }
    let mut decision = options.decision;
    for (index, entry) in entries.iter().enumerate() {
        let accept = match decision {
            Decision::AcceptAll => true,
            Decision::RejectAll => false,
            Decision::Ask => {
                term.print(&line(entry));
                match ask(term)? {
                    Answer::Accept => true,
                    Answer::Reject => false,
                    Answer::Skip => {
                        summary.skipped += 1;
                        continue;
                    }
                    Answer::AcceptAll => {
                        decision = Decision::AcceptAll;
                        true
                    }
                    Answer::Quit => {
                        summary.skipped += entries.len() - index;
                        break;
                    }
                }
            }
        };
        apply(store, entry, accept, options.ci, term, &mut summary);
    }
    if !entries.is_empty() {
        term.print(&format!(
            "{} accepted, {} rejected, {} skipped\n",
            summary.accepted, summary.rejected, summary.skipped
        ));
    }
    if options.insta_pending > 0 {
        term.print(&format!(
            "{} semantic snapshots wait for insta; review them with: cargo insta review\n",
            options.insta_pending
        ));
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::io;
    use std::path::PathBuf;

    use icedwright::snapshot::review::{PendingRecord, ReviewError};
    use mockall::predicate::eq;

    use super::*;

    mockall::mock! {
        Store {}
        impl PendingStore for Store {
            fn list(&self) -> io::Result<Vec<PendingSnapshot>>;
            fn baseline_hash(&self, baseline: &Path) -> io::Result<Option<String>>;
            fn accept(&self, entry: &PendingSnapshot) -> io::Result<()>;
            fn reject(&self, entry: &PendingSnapshot) -> io::Result<()>;
        }
    }

    /// A terminal that answers from a script and keeps what was printed.
    #[derive(Default)]
    struct Script {
        answers: VecDeque<&'static str>,
        printed: String,
    }

    impl Terminal for Script {
        fn print(&mut self, text: &str) {
            self.printed.push_str(text);
        }

        fn read_line(&mut self) -> io::Result<Option<String>> {
            Ok(self.answers.pop_front().map(str::to_owned))
        }
    }

    fn entry(test: &str, snapshot: &str, changed: Option<u32>) -> PendingSnapshot {
        PendingSnapshot {
            dir: PathBuf::from(format!("/out/snapshots-failed/{test}/{snapshot}")),
            record: PendingRecord {
                baseline: PathBuf::from(format!("tests/screenshots/{snapshot}.png")),
                test: test.to_owned(),
                snapshot: snapshot.to_owned(),
                variant: String::new(),
                kind: if changed.is_some() { "changed" } else { "new" }.to_owned(),
                changed,
                total: changed.map(|_| 1000),
                max_diff_pixels: 0,
                max_diff_ratio: 0.01,
                baseline_hash: changed.map(|_| "abc".to_owned()),
            },
        }
    }

    fn options(decision: Decision, ci: bool) -> ReviewOptions<'static> {
        ReviewOptions {
            filter: None,
            decision,
            ci,
            root: Path::new("/out/snapshots-failed"),
            insta_pending: 0,
        }
    }

    fn store(entries: Vec<PendingSnapshot>) -> MockStore {
        let mut store = MockStore::new();
        store.expect_list().return_once(move || Ok(entries));
        store
    }

    #[test]
    fn accept_all_copies_each_actual_to_its_recorded_baseline() -> Result<(), CliError> {
        let first = entry("ui::reader", "reader@dark", Some(31));
        let second = entry("ui::toast", "toast@light", None);
        let mut store = store(vec![second.clone(), first.clone()]);
        store
            .expect_baseline_hash()
            .with(eq(first.record.baseline.clone()))
            .return_once(|_| Ok(Some("abc".to_owned())));
        store
            .expect_baseline_hash()
            .with(eq(second.record.baseline.clone()))
            .return_once(|_| Ok(None));
        store.expect_accept().times(2).returning(|_| Ok(()));
        store.expect_reject().never();
        let mut term = Script::default();
        let summary = run(&store, &mut term, &options(Decision::AcceptAll, false))?;
        assert_eq!(summary.accepted, 2);
        assert!(
            term.printed
                .contains("2 changed visual snapshots in /out/snapshots-failed"),
            "{}",
            term.printed
        );
        assert!(
            term.printed
                .contains("ui::reader   reader@dark   score 0.031 > 0.010   changed")
        );
        assert!(
            term.printed
                .contains("ui::toast   toast@light   no baseline   new")
        );
        Ok(())
    }

    #[test]
    fn reject_all_leaves_every_baseline_alone() -> Result<(), CliError> {
        let mut store = store(vec![entry("ui::reader", "reader@dark", Some(5))]);
        store.expect_accept().never();
        store.expect_baseline_hash().never();
        store.expect_reject().times(1).returning(|_| Ok(()));
        let summary = run(
            &store,
            &mut Script::default(),
            &options(Decision::RejectAll, false),
        )?;
        assert_eq!(summary.rejected, 1);
        Ok(())
    }

    #[test]
    fn a_baseline_changed_since_the_comparison_is_refused() -> Result<(), CliError> {
        let mut store = store(vec![entry("ui::reader", "reader@dark", Some(5))]);
        store
            .expect_baseline_hash()
            .return_once(|_| Ok(Some("edited".to_owned())));
        store.expect_accept().never();
        let mut term = Script::default();
        let summary = run(&store, &mut term, &options(Decision::AcceptAll, false))?;
        assert_eq!(summary.failed, 1);
        assert!(term.printed.contains("rerun the test"), "{}", term.printed);
        Ok(())
    }

    #[test]
    fn ci_refuses_to_accept_but_allows_rejecting() -> Result<(), CliError> {
        let mut store = store(vec![entry("ui::reader", "reader@dark", Some(5))]);
        store.expect_accept().never();
        let mut term = Script::default();
        let summary = run(&store, &mut term, &options(Decision::AcceptAll, true))?;
        assert_eq!(summary.failed, 1);
        assert!(term.printed.contains(&ReviewError::Ci.to_string()));

        let mut rejecting = MockStore::new();
        rejecting
            .expect_list()
            .return_once(|| Ok(vec![entry("ui::reader", "reader@dark", Some(5))]));
        rejecting.expect_reject().times(1).returning(|_| Ok(()));
        let summary = run(&rejecting, &mut term, &options(Decision::RejectAll, true))?;
        assert_eq!(summary.rejected, 1);
        Ok(())
    }

    #[test]
    fn the_filter_selects_by_test_name() -> Result<(), CliError> {
        let mut store = store(vec![
            entry("ui::reader_dark", "reader@dark", Some(5)),
            entry("ui::toast", "toast@light", None),
        ]);
        store.expect_reject().times(1).returning(|entry| {
            assert_eq!(entry.record.test, "ui::reader_dark");
            Ok(())
        });
        let mut options = options(Decision::RejectAll, false);
        options.filter = Some("reader");
        let summary = run(&store, &mut Script::default(), &options)?;
        assert_eq!(summary.rejected, 1);
        Ok(())
    }

    #[test]
    fn asking_follows_each_answer() -> Result<(), CliError> {
        let mut store = store(vec![
            entry("a", "one@x", None),
            entry("b", "two@x", None),
            entry("c", "three@x", None),
            entry("d", "four@x", None),
        ]);
        store.expect_baseline_hash().returning(|_| Ok(None));
        store.expect_accept().times(1).returning(|entry| {
            assert_eq!(entry.record.test, "a");
            Ok(())
        });
        store.expect_reject().times(1).returning(|entry| {
            assert_eq!(entry.record.test, "c");
            Ok(())
        });
        let mut term = Script {
            answers: VecDeque::from(["a", "s", "what", "r", "q"]),
            ..Script::default()
        };
        let summary = run(&store, &mut term, &options(Decision::Ask, false))?;
        assert_eq!(
            summary,
            Summary {
                accepted: 1,
                rejected: 1,
                skipped: 2,
                failed: 0
            }
        );
        assert!(term.printed.contains("answer a, r, s, A or q"));
        Ok(())
    }

    #[test]
    fn accept_all_from_the_prompt_takes_the_rest() -> Result<(), CliError> {
        let mut store = store(vec![entry("a", "one@x", None), entry("b", "two@x", None)]);
        store.expect_baseline_hash().returning(|_| Ok(None));
        store.expect_accept().times(2).returning(|_| Ok(()));
        let mut term = Script {
            answers: VecDeque::from(["A"]),
            ..Script::default()
        };
        let summary = run(&store, &mut term, &options(Decision::Ask, false))?;
        assert_eq!(summary.accepted, 2);
        Ok(())
    }

    #[test]
    fn the_insta_reminder_counts_pending_semantic_snapshots() -> Result<(), CliError> {
        let store = store(Vec::new());
        let mut term = Script::default();
        let mut options = options(Decision::Ask, false);
        options.insta_pending = 3;
        let summary = run(&store, &mut term, &options)?;
        assert_eq!(summary, Summary::default());
        assert!(term.printed.starts_with("0 changed visual snapshots"));
        assert!(
            term.printed.contains(
                "3 semantic snapshots wait for insta; review them with: cargo insta review"
            )
        );
        Ok(())
    }

    #[test]
    fn a_store_that_cannot_list_is_an_error() {
        let mut store = MockStore::new();
        store
            .expect_list()
            .return_once(|| Err(io::Error::other("unreadable")));
        let result = run(
            &store,
            &mut Script::default(),
            &options(Decision::Ask, false),
        );
        assert!(matches!(result, Err(CliError::Io(_))));
    }

    #[test]
    fn the_list_names_each_snapshot_and_its_images_without_deciding() -> Result<(), CliError> {
        let changed = entry("ui::reader", "reader@dark", Some(31));
        let new = entry("ui::toast", "toast@light", None);
        let mut store = store(vec![new, changed]);
        store.expect_accept().never();
        store.expect_reject().never();
        let report = ListReport::new(&store, None, Path::new("/out/snapshots-failed"), 2)?;
        assert_eq!(report.count, 2);
        assert_eq!(report.snapshots[0].test, "ui::reader");
        assert_eq!(report.snapshots[0].score, Some(0.031));
        assert_eq!(report.snapshots[1].score, None);
        // Each image is joined onto its directory, so Windows names it with a `\`.
        insta::assert_snapshot!(report.text().replace(std::path::MAIN_SEPARATOR, "/"));
        let json = serde_json::to_value(&report)?;
        assert_eq!(json["schema"], LIST_SCHEMA);
        assert_eq!(
            json["snapshots"][0]["actual"].as_str().map(Path::new),
            Some(Path::new(
                "/out/snapshots-failed/ui::reader/reader@dark/actual.png"
            ))
        );
        Ok(())
    }
}
