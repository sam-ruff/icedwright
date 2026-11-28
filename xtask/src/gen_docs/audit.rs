//! The rule table in "Accessibility audits", from `Rule::ALL` and each rule's `RuleInfo`.

use icedwright_audit::Rule;

use super::{Generator, code, table};

/// One audit rule as the table shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRow {
    pub variant: String,
    pub id: &'static str,
    pub level: String,
    pub criteria: Vec<&'static str>,
    pub summary: &'static str,
    pub needs: String,
}

impl RuleRow {
    pub fn of(rule: Rule) -> Self {
        let info = rule.info();
        Self {
            variant: format!("{rule:?}"),
            id: info.id,
            level: info.level.to_string(),
            criteria: info.criteria.to_vec(),
            summary: info.summary,
            needs: info.needs.to_string(),
        }
    }

    pub fn all() -> Vec<Self> {
        Rule::ALL.iter().copied().map(Self::of).collect()
    }
}

#[derive(Debug)]
pub struct AuditGenerator {
    rows: Vec<RuleRow>,
}

impl AuditGenerator {
    pub const PAGE: &str = "site/guides/accessibility-audits.md";

    pub fn new(rows: Vec<RuleRow>) -> Self {
        Self { rows }
    }
}

impl Generator for AuditGenerator {
    fn name(&self) -> &'static str {
        "audit"
    }

    fn page(&self) -> &str {
        Self::PAGE
    }

    fn render(&self) -> String {
        let rows: Vec<Vec<String>> = self
            .rows
            .iter()
            .map(|row| {
                vec![
                    code(&format!("Rule::{}", row.variant)),
                    code(row.id),
                    row.level.clone(),
                    row.criteria.join(", "),
                    row.summary.to_owned(),
                    row.needs.clone(),
                ]
            })
            .collect();
        table(&["Rule", "Id", "Level", "WCAG", "Finds", "Reads"], &rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_rules_render_from_their_info() {
        let rows = vec![
            RuleRow::of(Rule::UnlabelledControl),
            RuleRow {
                variant: "Made".to_owned(),
                id: "made-up",
                level: "warning".to_owned(),
                criteria: vec!["1.1.1", "2.2.2"],
                summary: "a rule | with a pipe",
                needs: "a rendered frame".to_owned(),
            },
        ];
        assert_eq!(
            AuditGenerator::new(rows).render(),
            "| Rule | Id | Level | WCAG | Finds | Reads |\n|---|---|---|---|---|---|\n\
             | `Rule::UnlabelledControl` | `unlabelled-control` | error | 4.1.2 | an interactive node with an empty accessible name, such as an icon-only button | the semantic tree |\n\
             | `Rule::Made` | `made-up` | warning | 1.1.1, 2.2.2 | a rule \\| with a pipe | a rendered frame |\n"
        );
    }

    #[test]
    fn every_rule_is_listed() {
        assert_eq!(RuleRow::all().len(), Rule::ALL.len());
    }
}
