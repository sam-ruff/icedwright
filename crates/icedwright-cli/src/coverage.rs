//! `cargo icedwright coverage merge`: unions per-test coverage files into one report and a
//! Markdown summary of the variants no test produced and the interactive nodes no test acted on.
//! `coverage show` prints one file as studio's coverage view reads it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use icedwright::CoverageFile;
use icedwright::testing::{MessageCoverageFile, NodeCoverage};
use icedwright_insight::coverage::{CoverageReport, interactive};
use serde::Serialize;

use crate::error::CliError;
use crate::system::Fs;

/// The union of several coverage files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    /// The tests merged, sorted.
    pub tests: Vec<String>,
    /// The merged report, in the per-test file format with `test` set to `merged`.
    pub report: CoverageFile,
}

/// Unions `files`: every known variant, seen counts summed, and each node seen or acted on by
/// any test.
#[must_use]
pub fn merge(files: &[CoverageFile]) -> Merged {
    let mut known = BTreeSet::new();
    let mut seen: BTreeMap<String, u64> = BTreeMap::new();
    let mut any_messages = false;
    let mut nodes: BTreeMap<String, (bool, BTreeSet<String>)> = BTreeMap::new();
    let mut tests = BTreeSet::new();
    for file in files {
        tests.insert(file.test.clone());
        if let Some(messages) = &file.messages {
            any_messages = true;
            known.extend(messages.known.iter().cloned());
            for (variant, count) in &messages.seen {
                *seen.entry(variant.clone()).or_default() += count;
            }
        }
        for node in &file.nodes {
            let entry = nodes.entry(node.path.clone()).or_default();
            entry.0 |= node.seen;
            entry.1.extend(node.acted.iter().cloned());
        }
    }
    let messages = any_messages.then(|| MessageCoverageFile {
        known: known.into_iter().collect(),
        seen,
    });
    let nodes = nodes
        .into_iter()
        .map(|(path, (seen, acted))| NodeCoverage {
            path,
            seen,
            acted: acted.into_iter().collect(),
        })
        .collect();
    Merged {
        tests: tests.into_iter().collect(),
        report: CoverageFile {
            version: CoverageFile::VERSION,
            test: "merged".to_owned(),
            messages,
            nodes,
        },
    }
}

/// The Markdown summary for the CI job page.
#[must_use]
pub fn summary(merged: &Merged) -> String {
    let mut out = String::from("# Coverage\n\n");
    let _ = writeln!(out, "Merged from {} tests.\n", merged.tests.len());
    out.push_str("## Messages\n\n");
    match &merged.report.messages {
        None => out.push_str(
            "No test recorded messages; derive `Messages` on the message type to count them.\n\n",
        ),
        Some(messages) => {
            let unproduced: Vec<&String> = messages
                .known
                .iter()
                .filter(|variant| !messages.seen.contains_key(*variant))
                .collect();
            let _ = writeln!(
                out,
                "{} of {} variants produced.\n",
                messages.known.len() - unproduced.len(),
                messages.known.len()
            );
            if !unproduced.is_empty() {
                out.push_str("Not produced by any test:\n\n");
                for variant in unproduced {
                    let _ = writeln!(out, "- `{variant}`");
                }
                out.push('\n');
            }
        }
    }
    out.push_str("## Interactive nodes\n\n");
    let interactive: Vec<&NodeCoverage> = merged
        .report
        .nodes
        .iter()
        .filter(|node| interactive(&node.path))
        .collect();
    let untouched: Vec<&&NodeCoverage> = interactive
        .iter()
        .filter(|node| node.acted.is_empty())
        .collect();
    let _ = writeln!(
        out,
        "{} of {} interactive nodes acted on.\n",
        interactive.len() - untouched.len(),
        interactive.len()
    );
    if !untouched.is_empty() {
        out.push_str("Not touched by any test:\n\n");
        for node in untouched {
            let _ = writeln!(out, "- `{}`", node.path);
        }
        out.push('\n');
    }
    out
}

/// Where `merge` reads and writes.
#[derive(Debug, Clone)]
pub struct MergePaths {
    /// Files named on the command line; empty means every `.json` under `coverage_dir`.
    pub files: Vec<PathBuf>,
    /// `<out>/coverage`.
    pub coverage_dir: PathBuf,
    /// The merged report.
    pub output: PathBuf,
    /// The summary, or `None` to return it for printing.
    pub summary: Option<PathBuf>,
}

/// Reads the files, merges them, writes the report and the summary, and returns the summary
/// when it was not written to a file.
pub fn run(fs: &dyn Fs, paths: &MergePaths) -> Result<Option<String>, CliError> {
    let files = if paths.files.is_empty() {
        fs.files_under(&paths.coverage_dir, "json")?
    } else {
        paths.files.clone()
    };
    if files.is_empty() {
        return Err(CliError::NoCoverage(paths.coverage_dir.clone()));
    }
    let mut parsed = Vec::with_capacity(files.len());
    for path in &files {
        parsed.push(read(fs, path)?);
    }
    let merged = merge(&parsed);
    let json = merged
        .report
        .to_json()
        .map_err(|error| CliError::BadCoverage {
            path: paths.output.clone(),
            reason: error.to_string(),
        })?;
    fs.write(&paths.output, &json)?;
    let text = summary(&merged);
    match &paths.summary {
        Some(path) => {
            fs.write(path, &text)?;
            Ok(None)
        }
        None => Ok(Some(text)),
    }
}

fn read(fs: &dyn Fs, path: &Path) -> Result<CoverageFile, CliError> {
    if !fs.is_file(path) {
        return Err(CliError::NotFound(path.to_path_buf()));
    }
    let text = fs.read_to_string(path)?;
    CoverageFile::from_json(&text).map_err(|error| CliError::BadCoverage {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })
}

/// The schema of `coverage show --json`.
pub const SHOW_SCHEMA: &str = "icedwright/coverage-show/1";

/// A message variant and how often the tests produced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VariantEntry {
    /// The variant, nested ones as `Editor::Bold`.
    pub name: String,
    /// How many times it was seen.
    pub count: u64,
}

/// The message section of a coverage file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[must_use]
pub struct MessagesReport {
    /// Variants produced at least once, sorted.
    pub produced: Vec<VariantEntry>,
    /// Variants no test produced, sorted.
    pub unproduced: Vec<String>,
}

/// A node the tests acted on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActedEntry {
    /// Its stable path.
    pub path: String,
    /// The actions performed on it.
    pub actions: Vec<String>,
}

/// The node section of a coverage file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[must_use]
pub struct NodesReport {
    /// Every node the tests saw.
    pub seen: usize,
    /// Nodes acted on.
    pub acted: Vec<ActedEntry>,
    /// Interactive nodes nothing acted on.
    pub untouched: Vec<String>,
}

/// `coverage show`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[must_use]
pub struct ShowReport {
    /// [`SHOW_SCHEMA`].
    pub schema: &'static str,
    /// The coverage file.
    pub file: String,
    /// The test's path, or `merged`.
    pub test: String,
    /// What the tests did with the app's messages; `None` when the file has no message
    /// section, because the message type does not derive `Messages`.
    pub messages: Option<MessagesReport>,
    /// What the tests did with the app's nodes.
    pub nodes: NodesReport,
}

impl ShowReport {
    /// The report studio's coverage view shows, for the file at `path`.
    pub fn read(fs: &dyn Fs, path: &Path) -> Result<Self, CliError> {
        if !fs.is_file(path) {
            return Err(CliError::NotFound(path.to_path_buf()));
        }
        let text = fs.read_to_string(path)?;
        let report =
            CoverageReport::load(text.as_bytes()).map_err(|error| CliError::BadCoverage {
                path: path.to_path_buf(),
                reason: error.to_string(),
            })?;
        Ok(Self {
            schema: SHOW_SCHEMA,
            file: path.display().to_string(),
            test: report.test,
            messages: report.produced.map(|produced| MessagesReport {
                produced: produced
                    .into_iter()
                    .map(|v| VariantEntry {
                        name: v.name,
                        count: v.count,
                    })
                    .collect(),
                unproduced: report.unproduced,
            }),
            nodes: NodesReport {
                seen: report.seen,
                acted: report
                    .acted
                    .into_iter()
                    .map(|row| ActedEntry {
                        path: row.path,
                        actions: row.acted,
                    })
                    .collect(),
                untouched: report.untouched.into_iter().map(|row| row.path).collect(),
            },
        })
    }

    /// The report for a person.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "coverage    {}", self.file);
        let _ = writeln!(out, "test        {}", self.test);
        match &self.messages {
            None => out.push_str(
                "messages    not recorded; derive `Messages` on the message type to count them\n",
            ),
            Some(messages) => {
                let known = messages.produced.len() + messages.unproduced.len();
                let _ = writeln!(
                    out,
                    "messages    {} of {known} variants produced",
                    messages.produced.len()
                );
                for variant in &messages.produced {
                    let _ = writeln!(out, "  produced      {}  {}", variant.name, variant.count);
                }
                for variant in &messages.unproduced {
                    let _ = writeln!(out, "  not produced  {variant}");
                }
            }
        }
        let _ = writeln!(
            out,
            "nodes       {} seen, {} acted on, {} interactive untouched",
            self.nodes.seen,
            self.nodes.acted.len(),
            self.nodes.untouched.len()
        );
        for node in &self.nodes.acted {
            let _ = writeln!(
                out,
                "  acted on      {} ({})",
                node.path,
                node.actions.join(", ")
            );
        }
        for path in &self.nodes.untouched {
            let _ = writeln!(out, "  untouched     {path}");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use mockall::predicate::eq;

    use super::*;
    use crate::system::MockFs;

    fn node(path: &str, acted: &[&str]) -> NodeCoverage {
        NodeCoverage {
            path: path.to_owned(),
            seen: true,
            acted: acted.iter().map(|a| (*a).to_owned()).collect(),
        }
    }

    fn file(test: &str, seen: &[(&str, u64)], nodes: Vec<NodeCoverage>) -> CoverageFile {
        CoverageFile {
            version: CoverageFile::VERSION,
            test: test.to_owned(),
            messages: Some(MessageCoverageFile {
                known: vec!["Add".to_owned(), "Delete".to_owned(), "Toggle".to_owned()],
                seen: seen.iter().map(|(v, n)| ((*v).to_owned(), *n)).collect(),
            }),
            nodes,
        }
    }

    fn two() -> Vec<CoverageFile> {
        vec![
            file(
                "ui::adds",
                &[("Add", 2)],
                vec![
                    node("window \"Todo\" / button \"Add\"", &["click"]),
                    node("window \"Todo\" / text \"Nothing yet\"", &[]),
                ],
            ),
            file(
                "ui::toggles",
                &[("Add", 1), ("Toggle", 1)],
                vec![
                    node("window \"Todo\" / button \"Add\"", &["hover"]),
                    node("window \"Todo\" / checkbox \"Milk\"", &[]),
                ],
            ),
        ]
    }

    #[test]
    fn merging_unions_variants_and_nodes() {
        let merged = merge(&two());
        assert_eq!(merged.tests, ["ui::adds", "ui::toggles"]);
        let messages = merged
            .report
            .messages
            .clone()
            .unwrap_or_else(|| MessageCoverageFile {
                known: Vec::new(),
                seen: BTreeMap::new(),
            });
        assert_eq!(messages.known, ["Add", "Delete", "Toggle"]);
        assert_eq!(messages.seen.get("Add"), Some(&3));
        assert_eq!(messages.seen.get("Toggle"), Some(&1));
        let add = merged
            .report
            .nodes
            .iter()
            .find(|n| n.path.ends_with("button \"Add\""));
        assert_eq!(
            add.map(|n| n.acted.clone()),
            Some(vec!["click".to_owned(), "hover".to_owned()])
        );
        assert_eq!(merged.report.nodes.len(), 3);
    }

    #[test]
    fn merging_is_independent_of_file_order() {
        let mut reversed = two();
        reversed.reverse();
        assert_eq!(merge(&two()), merge(&reversed));
    }

    #[test]
    fn the_summary_lists_unproduced_variants_and_untouched_controls() {
        insta::assert_snapshot!(summary(&merge(&two())));
    }

    #[test]
    fn files_without_messages_merge_to_no_message_section() {
        let mut only_nodes = two();
        for file in &mut only_nodes {
            file.messages = None;
        }
        let merged = merge(&only_nodes);
        assert!(merged.report.messages.is_none());
        assert!(summary(&merged).contains("derive `Messages`"));
    }

    #[test]
    fn run_reads_every_file_under_the_coverage_directory() -> Result<(), CliError> {
        let files = two();
        let mut fs = MockFs::new();
        fs.expect_files_under()
            .with(eq(PathBuf::from("/out/coverage")), eq("json"))
            .return_once(|_, _| {
                Ok(vec![
                    PathBuf::from("/out/coverage/a.json"),
                    PathBuf::from("/out/coverage/b.json"),
                ])
            });
        fs.expect_is_file().returning(|_| true);
        let texts: Vec<String> = files
            .iter()
            .map(|f| f.to_json().unwrap_or_default())
            .collect();
        fs.expect_read_to_string().returning(move |path| {
            let index = usize::from(path.ends_with("b.json"));
            Ok(texts.get(index).cloned().unwrap_or_default())
        });
        fs.expect_write()
            .withf(|path, json| {
                path == Path::new("/out/coverage-merged.json") && json.contains("\"merged\"")
            })
            .times(1)
            .returning(|_, _| Ok(()));
        let printed = run(
            &fs,
            &MergePaths {
                files: Vec::new(),
                coverage_dir: PathBuf::from("/out/coverage"),
                output: PathBuf::from("/out/coverage-merged.json"),
                summary: None,
            },
        )?;
        assert!(printed.is_some_and(|text| text.contains("`Delete`")));
        Ok(())
    }

    #[test]
    fn run_writes_the_summary_when_asked() -> Result<(), CliError> {
        let text = two().remove(0).to_json().unwrap_or_default();
        let mut fs = MockFs::new();
        fs.expect_files_under().never();
        fs.expect_is_file().returning(|_| true);
        fs.expect_read_to_string().return_once(move |_| Ok(text));
        fs.expect_write().times(2).returning(|_, _| Ok(()));
        let printed = run(
            &fs,
            &MergePaths {
                files: vec![PathBuf::from("a.json")],
                coverage_dir: PathBuf::from("/out/coverage"),
                output: PathBuf::from("merged.json"),
                summary: Some(PathBuf::from("summary.md")),
            },
        )?;
        assert_eq!(printed, None);
        Ok(())
    }

    #[test]
    fn no_files_is_an_error_naming_the_directory() {
        let mut fs = MockFs::new();
        fs.expect_files_under().return_once(|_, _| Ok(Vec::new()));
        let result = run(
            &fs,
            &MergePaths {
                files: Vec::new(),
                coverage_dir: PathBuf::from("/out/coverage"),
                output: PathBuf::from("merged.json"),
                summary: None,
            },
        );
        assert!(
            matches!(result, Err(CliError::NoCoverage(dir)) if dir == Path::new("/out/coverage"))
        );
    }

    #[test]
    fn a_bad_file_is_named() {
        let mut fs = MockFs::new();
        fs.expect_is_file().returning(|_| true);
        fs.expect_read_to_string()
            .return_once(|_| Ok("{\"version\": 7, \"test\": \"x\", \"nodes\": []}".to_owned()));
        fs.expect_write().never();
        let result = run(
            &fs,
            &MergePaths {
                files: vec![PathBuf::from("old.json")],
                coverage_dir: PathBuf::from("/out/coverage"),
                output: PathBuf::from("merged.json"),
                summary: None,
            },
        );
        assert!(
            matches!(result, Err(CliError::BadCoverage { path, .. }) if path == Path::new("old.json"))
        );
    }

    #[test]
    fn a_missing_file_is_named() {
        let mut fs = MockFs::new();
        fs.expect_is_file().returning(|_| false);
        let result = run(
            &fs,
            &MergePaths {
                files: vec![PathBuf::from("gone.json")],
                coverage_dir: PathBuf::from("/out/coverage"),
                output: PathBuf::from("merged.json"),
                summary: None,
            },
        );
        assert!(matches!(result, Err(CliError::NotFound(path)) if path == Path::new("gone.json")));
    }

    #[test]
    fn show_splits_a_report_into_exercised_and_missed() -> Result<(), CliError> {
        let merged = merge(&two())
            .report
            .to_json()
            .map_err(|e| CliError::BadCoverage {
                path: PathBuf::from("merged.json"),
                reason: e.to_string(),
            })?;
        let mut fs = MockFs::new();
        fs.expect_is_file().returning(|_| true);
        fs.expect_read_to_string()
            .with(eq(PathBuf::from("merged.json")))
            .return_once(move |_| Ok(merged));
        let report = ShowReport::read(&fs, Path::new("merged.json"))?;
        assert_eq!(report.test, "merged");
        assert_eq!(
            report.messages.as_ref().map(|m| m.unproduced.clone()),
            Some(vec!["Delete".to_owned()])
        );
        insta::assert_snapshot!(report.text());
        let json = serde_json::to_value(&report)?;
        assert_eq!(json["schema"], SHOW_SCHEMA);
        assert_eq!(
            json["nodes"]["untouched"].as_array().map(Vec::len),
            Some(report.nodes.untouched.len())
        );
        Ok(())
    }

    #[test]
    fn show_refuses_a_file_that_is_not_coverage() {
        let mut fs = MockFs::new();
        fs.expect_is_file().returning(|_| true);
        fs.expect_read_to_string()
            .returning(|_| Ok("{\"version\": 9}".to_owned()));
        let result = ShowReport::read(&fs, Path::new("odd.json"));
        assert!(
            matches!(result, Err(CliError::BadCoverage { path, .. }) if path == Path::new("odd.json"))
        );
    }
}
