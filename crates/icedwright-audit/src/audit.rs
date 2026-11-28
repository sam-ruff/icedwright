//! The [`Audit`] builder: which rules run, what is allowed and why, and where.

use core::fmt;

use icedwright_locator::{Locator, resolve_all};
use icedwright_semantics::{NodeId, NodePath, SemanticTree};
use icedwright_types::Role;

use crate::error::AuditError;
use crate::finding::{Finding, RuleRef};
use crate::input::AuditInput;
use crate::report::{AuditReport, Skipped, UnusedAllow};
use crate::rule::{Needs, Rule, RuleInfo};
use crate::rules::{self, offscreen};

/// A rule an app defines itself; its id lives in the app's own enum.
pub trait CustomRule: Copy + fmt::Debug + 'static {
    /// The rule's description.
    fn info(self) -> &'static RuleInfo;
    /// The rule's findings.
    fn check(self, input: &AuditInput<'_>) -> Vec<Finding>;
}

trait ErasedRule: fmt::Debug {
    fn info(&self) -> &'static RuleInfo;
    fn check(&self, input: &AuditInput<'_>) -> Vec<Finding>;
}

impl<T: CustomRule> ErasedRule for T {
    fn info(&self) -> &'static RuleInfo {
        CustomRule::info(*self)
    }

    fn check(&self, input: &AuditInput<'_>) -> Vec<Finding> {
        CustomRule::check(*self, input)
    }
}

#[derive(Debug)]
struct Allow {
    rule: Rule,
    reason: &'static str,
    within: Option<Locator>,
}

/// Which rules to run and what to allow. Built once, run against any number of inputs.
#[derive(Debug)]
#[must_use]
pub struct Audit {
    rules: Vec<Rule>,
    custom: Vec<Box<dyn ErasedRule>>,
    allows: Vec<Allow>,
    scope: Option<Locator>,
    probe_pointer: bool,
}

impl Audit {
    /// Every built-in rule, for WCAG 2.2 level AA. `UnannotatedControl` runs only with
    /// [`probe_pointer`](Audit::probe_pointer).
    pub fn wcag22_aa() -> Self {
        Self {
            rules: Rule::ALL.to_vec(),
            custom: Vec::new(),
            allows: Vec::new(),
            scope: None,
            probe_pointer: false,
        }
    }

    /// Runs only these built-in rules.
    pub fn only(mut self, rules: &[Rule]) -> Self {
        self.rules = Rule::ALL
            .iter()
            .copied()
            .filter(|rule| rules.contains(rule))
            .collect();
        self
    }

    /// Adds a rule the app defines.
    pub fn with_rule(mut self, rule: impl CustomRule) -> Self {
        self.custom.push(Box::new(rule));
        self
    }

    /// Allows a rule's findings anywhere, with the reason the report shows.
    pub fn allow(mut self, rule: Rule, reason: &'static str) -> Self {
        self.allows.push(Allow {
            rule,
            reason,
            within: None,
        });
        self
    }

    /// Allows a rule's findings inside the nodes `scope` matches.
    pub fn allow_within(mut self, scope: &Locator, rule: Rule, reason: &'static str) -> Self {
        self.allows.push(Allow {
            rule,
            reason,
            within: Some(scope.clone()),
        });
        self
    }

    /// Audits only inside the nodes `scope` matches.
    pub fn within(mut self, scope: &Locator) -> Self {
        self.scope = Some(scope.clone());
        self
    }

    /// Hovers each roleless leaf container to find unannotated controls. Off by default,
    /// because it sends real cursor events.
    pub fn probe_pointer(mut self, on: bool) -> Self {
        self.probe_pointer = on;
        self
    }

    /// The built-in rules that will run.
    #[must_use]
    pub fn rules(&self) -> Vec<Rule> {
        self.rules
            .iter()
            .copied()
            .filter(|rule| *rule != Rule::UnannotatedControl || self.probe_pointer)
            .collect()
    }

    /// What the harness must record for the rules that will run, each once.
    #[must_use]
    pub fn needs(&self) -> Vec<Needs> {
        let mut needs: Vec<Needs> = self
            .rules()
            .iter()
            .map(|rule| rule.info().needs)
            .chain(self.custom.iter().map(|rule| rule.info().needs))
            .collect();
        needs.sort();
        needs.dedup();
        needs
    }

    /// Runs the audit over what the harness recorded. A rule whose input is missing is
    /// skipped and listed; the report is returned whether or not anything failed.
    pub fn evaluate(&self, input: &AuditInput<'_>) -> Result<AuditReport, AuditError> {
        if let Some(allow) = self.allows.iter().find(|a| a.reason.trim().is_empty()) {
            return Err(AuditError::EmptyReason { rule: allow.rule });
        }
        let tree = input.tree();
        let scope = match &self.scope {
            Some(locator) => {
                let roots = resolve_all(tree, locator).matches;
                if roots.is_empty() {
                    return Err(AuditError::ScopeNotFound {
                        scope: locator.to_string(),
                    });
                }
                Some(roots)
            }
            None => None,
        };

        let mut findings = Vec::new();
        let mut skipped = Vec::new();
        for rule in self.rules() {
            let needs = rule.info().needs;
            if !input.has(needs) {
                skipped.push(Skipped {
                    rule: RuleRef::Builtin(rule),
                    needs,
                });
                continue;
            }
            findings.extend(rules::run(rule, input));
        }
        for rule in &self.custom {
            let needs = rule.info().needs;
            if !input.has(needs) {
                skipped.push(Skipped {
                    rule: RuleRef::Custom(rule.info()),
                    needs,
                });
                continue;
            }
            findings.extend(rule.check(input));
        }
        if let Some(roots) = &scope {
            findings.retain(|finding| in_scope(tree, &finding.node, roots));
        }

        let mut used = vec![false; self.allows.len()];
        let mut kept = Vec::new();
        let mut allowed = Vec::new();
        for finding in findings {
            let matched = self.allows.iter().enumerate().find(|(_, allow)| {
                finding.rule == RuleRef::Builtin(allow.rule)
                    && allow.within.as_ref().is_none_or(|within| {
                        in_scope(tree, &finding.node, &resolve_all(tree, within).matches)
                    })
            });
            match matched {
                Some((index, allow)) => {
                    if let Some(flag) = used.get_mut(index) {
                        *flag = true;
                    }
                    allowed.push((finding, allow.reason));
                }
                None => kept.push(finding),
            }
        }
        let unused_allows = self
            .allows
            .iter()
            .zip(&used)
            .filter(|(_, used)| !**used)
            .map(|(allow, _)| UnusedAllow {
                rule: allow.rule,
                reason: allow.reason,
                within: allow.within.as_ref().map(ToString::to_string),
            })
            .collect();

        let audited = |id: NodeId| {
            scope
                .as_ref()
                .is_none_or(|roots| in_scope_id(tree, id, roots))
        };
        Ok(AuditReport {
            findings: kept,
            allowed,
            unused_allows,
            skipped,
            offscreen: tree
                .iter()
                .filter(|node| audited(node.id) && offscreen(node))
                .filter(|node| rules::interactive(node.role) || rules::is_text(node.role))
                .count(),
            roleless: tree
                .iter()
                .filter(|node| audited(node.id))
                .filter(|node| matches!(node.role, Role::Generic | Role::Unknown))
                .count(),
            hover_messages: Vec::new(),
        })
    }

    /// [`evaluate`](Audit::evaluate), failing with [`AuditError::Failed`] when any error is
    /// left after allows.
    pub fn check(&self, input: &AuditInput<'_>) -> Result<(), AuditError> {
        self.evaluate(input)?.into_result().map(|_| ())
    }
}

/// Whether the node is a scope root or below one. Window-wide findings, on a window root,
/// always count.
fn in_scope(tree: &SemanticTree, path: &NodePath, roots: &[NodeId]) -> bool {
    let Some(id) = tree.find_path(path) else {
        return false;
    };
    let window = tree
        .get(id)
        .is_some_and(|n| n.role == Role::Window && n.parent.is_none());
    window || in_scope_id(tree, id, roots)
}

fn in_scope_id(tree: &SemanticTree, id: NodeId, roots: &[NodeId]) -> bool {
    roots.contains(&id) || tree.ancestors(id).any(|a| roots.contains(&a))
}
