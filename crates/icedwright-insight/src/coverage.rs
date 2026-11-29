//! One test's coverage file or a report merged by `cargo icedwright coverage merge`, split
//! into what the tests exercised and what they missed.

use icedwright::CoverageFile;
use icedwright_semantics::{NodePath, Segment};

use crate::error::InsightError;

/// A message variant and how often the tests produced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantCoverage {
    /// The variant, nested ones as `Editor::Bold`.
    pub name: String,
    /// How many times it was seen.
    pub count: u64,
}

/// A semantic node and what the tests did with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeRow {
    /// The node's stable path.
    pub path: String,
    /// The actions performed on it.
    pub acted: Vec<String>,
}

impl NodeRow {
    /// The path, followed by the actions when there are any.
    #[must_use]
    pub fn label(&self) -> String {
        if self.acted.is_empty() {
            return self.path.clone();
        }
        format!("{} ({})", self.path, self.acted.join(", "))
    }
}

/// A coverage file, ready to show.
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageReport {
    /// The test's path, or `merged`.
    pub test: String,
    /// Variants produced at least once, sorted. `None` when the file has no message section.
    pub produced: Option<Vec<VariantCoverage>>,
    /// Variants no test produced, sorted.
    pub unproduced: Vec<String>,
    /// Nodes acted on.
    pub acted: Vec<NodeRow>,
    /// Interactive nodes nothing acted on.
    pub untouched: Vec<NodeRow>,
    /// Every node the tests saw.
    pub seen: usize,
}

/// Whether the node at `path` is interactive, from the role in its last segment. A node named
/// by test id has no role in its path and is left out.
#[must_use]
pub fn interactive(path: &str) -> bool {
    let Ok(path) = path.parse::<NodePath>() else {
        return false;
    };
    match path.segments().last() {
        Some(Segment::Role { role, .. }) => role.is_interactive(),
        _ => false,
    }
}

impl CoverageReport {
    /// Parses a coverage file, refusing a version this reader does not know.
    pub fn load(bytes: &[u8]) -> Result<Self, InsightError> {
        let text = std::str::from_utf8(bytes)
            .map_err(|e| InsightError::Coverage(format!("not a coverage file: {e}")))?;
        let file = CoverageFile::from_json(text)
            .map_err(|e| InsightError::Coverage(format!("not a coverage file: {e}")))?;
        Ok(Self::of(&file))
    }

    /// The report for an already parsed file.
    pub fn of(file: &CoverageFile) -> Self {
        let (produced, unproduced) = match &file.messages {
            None => (None, Vec::new()),
            Some(messages) => {
                let produced = messages
                    .seen
                    .iter()
                    .filter(|(_, count)| **count > 0)
                    .map(|(name, count)| VariantCoverage {
                        name: name.clone(),
                        count: *count,
                    })
                    .collect();
                let unproduced = messages
                    .known
                    .iter()
                    .filter(|variant| messages.seen.get(*variant).is_none_or(|c| *c == 0))
                    .cloned()
                    .collect();
                (Some(produced), unproduced)
            }
        };
        let row = |node: &icedwright::testing::NodeCoverage| NodeRow {
            path: node.path.clone(),
            acted: node.acted.clone(),
        };
        let acted = file
            .nodes
            .iter()
            .filter(|node| !node.acted.is_empty())
            .map(row)
            .collect();
        let untouched = file
            .nodes
            .iter()
            .filter(|node| node.acted.is_empty() && interactive(&node.path))
            .map(row)
            .collect();
        Self {
            test: file.test.clone(),
            produced,
            unproduced,
            acted,
            untouched,
            seen: file.nodes.iter().filter(|node| node.seen).count(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"{
  "version": 1,
  "test": "merged",
  "messages": { "known": ["Add", "Delete", "Toggle"], "seen": { "Add": 3, "Toggle": 1 } },
  "nodes": [
    { "path": "window \"Todo\" / button \"Add\"", "seen": true, "acted": ["click"] },
    { "path": "window \"Todo\" / button \"Clear\"", "seen": true, "acted": [] },
    { "path": "window \"Todo\" / #filter", "seen": true, "acted": [] },
    { "path": "window \"Todo\" / text \"Nothing to do\"", "seen": false, "acted": [] }
  ]
}"#;

    #[test]
    fn variants_and_nodes_split_into_exercised_and_missed() -> Result<(), InsightError> {
        let report = CoverageReport::load(FILE.as_bytes())?;
        assert_eq!(report.test, "merged");
        let produced: Vec<&str> = report
            .produced
            .iter()
            .flatten()
            .map(|v| v.name.as_str())
            .collect();
        assert_eq!(produced, ["Add", "Toggle"]);
        assert_eq!(report.unproduced, ["Delete"]);
        assert_eq!(report.acted.len(), 1);
        assert_eq!(
            report.acted[0].label(),
            "window \"Todo\" / button \"Add\" (click)"
        );
        let untouched: Vec<&str> = report.untouched.iter().map(|n| n.path.as_str()).collect();
        assert_eq!(untouched, ["window \"Todo\" / button \"Clear\""]);
        assert_eq!(report.seen, 3);
        Ok(())
    }

    #[test]
    fn a_file_without_messages_has_no_variant_section() -> Result<(), InsightError> {
        let report = CoverageReport::load(br#"{"version":1,"test":"t","nodes":[]}"#)?;
        assert_eq!(report.produced, None);
        assert!(report.unproduced.is_empty());
        Ok(())
    }

    #[test]
    fn another_version_or_bad_json_is_refused() {
        let newer = CoverageReport::load(br#"{"version":2,"test":"t","nodes":[]}"#);
        assert!(matches!(newer, Err(InsightError::Coverage(_))));
        assert!(CoverageReport::load(b"nope").is_err());
    }

    #[test]
    fn only_a_role_that_takes_input_is_interactive() {
        assert!(interactive("window \"Todo\" / button \"Add\""));
        assert!(!interactive("window \"Todo\" / text \"Nothing to do\""));
        assert!(!interactive("window \"Todo\" / #filter"));
        assert!(!interactive("not a path ///"));
    }
}
