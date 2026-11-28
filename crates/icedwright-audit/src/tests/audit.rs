use icedwright_locator::{Scope, get_by_role};
use icedwright_semantics::{SemanticTree, TreeBuilder};
use icedwright_types::role;

use super::TestResult;
use crate::{
    Audit, AuditError, AuditInput, CustomRule, Finding, Level, Needs, Rule, RuleInfo, RuleRef,
};

/// An unnamed button in a toolbar and another in a dialog, both large enough.
fn tree() -> SemanticTree {
    TreeBuilder::window("Editor")
        .child(role::Toolbar, "Formatting", |t| {
            t.child(role::Button, "", |b| b.bounds(0.0, 0.0, 30.0, 30.0))
        })
        .child(role::Dialog, "Settings", |d| {
            d.child(role::Button, "", |b| b.bounds(0.0, 100.0, 30.0, 30.0))
        })
        .build()
}

#[test]
fn rule_ids_round_trip() {
    for rule in Rule::ALL {
        assert_eq!(rule.to_string().parse::<Rule>().ok(), Some(*rule));
        assert_eq!(rule.to_string(), rule.info().id);
    }
    let mut ids: Vec<_> = Rule::ALL.iter().map(|r| r.info().id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), Rule::ALL.len());
}

#[test]
fn an_unknown_id_suggests_the_closest() {
    let error = "target-sise".parse::<Rule>().err();
    assert!(matches!(
        &error,
        Some(AuditError::UnknownRule { id, closest: Some("target-size") }) if id == "target-sise"
    ));
    assert_eq!(
        error.map(|e| e.to_string()).as_deref(),
        Some("unknown audit rule `target-sise`; did you mean `target-size`?")
    );
    assert!(matches!(
        "nothing-like-it-at-all".parse::<Rule>(),
        Err(AuditError::UnknownRule { closest: None, .. })
    ));
}

#[test]
fn errors_fail_and_the_report_prints_a_table() -> TestResult {
    let tree = tree();
    let report = Audit::wcag22_aa().evaluate(&AuditInput::new(&tree))?;
    assert!(!report.passed());
    assert_eq!(report.errors().count(), 2);
    let text = report.to_string();
    assert!(
        text.starts_with(
            "accessibility audit: 2 errors, 0 warnings, 0 allowed\n\n  error  unlabelled-control  "
        ),
        "{text}"
    );
    assert!(
        text.contains("not run, for want of input:\n  text-contrast: needs a rendered frame"),
        "{text}"
    );
    let Err(AuditError::Failed(failed)) = report.into_result() else {
        panic!("expected a failure");
    };
    assert_eq!(failed.findings.len(), 2);
    let check = Audit::wcag22_aa().check(&AuditInput::new(&tree));
    assert!(format!("{check:?}").contains("unlabelled-control"));
    Ok(())
}

#[test]
fn an_allowed_rule_keeps_its_reason() -> TestResult {
    let tree = tree();
    let report = Audit::wcag22_aa()
        .allow(Rule::UnlabelledControl, "icon names land in issue 41")
        .evaluate(&AuditInput::new(&tree))?;
    assert!(report.passed());
    assert!(report.findings.is_empty());
    assert_eq!(report.allowed.len(), 2);
    assert!(
        report
            .allowed
            .iter()
            .all(|(_, reason)| *reason == "icon names land in issue 41")
    );
    assert!(report.unused_allows.is_empty());
    assert!(report.to_string().contains("allowed:\n"));
    Ok(())
}

#[test]
fn an_allow_within_a_scope_covers_only_that_scope() -> TestResult {
    let tree = tree();
    let toolbar = get_by_role(role::Toolbar).any_role();
    let report = Audit::wcag22_aa()
        .allow_within(
            &toolbar,
            Rule::UnlabelledControl,
            "toolbar icons are tracked",
        )
        .evaluate(&AuditInput::new(&tree))?;
    assert_eq!(report.allowed.len(), 1);
    assert_eq!(report.findings.len(), 1);
    assert!(!report.passed());
    Ok(())
}

#[test]
fn an_unused_allow_is_reported() -> TestResult {
    let tree = tree();
    let report = Audit::wcag22_aa()
        .allow(Rule::TargetSize, "toolbar icons are 20px")
        .evaluate(&AuditInput::new(&tree))?;
    assert_eq!(report.unused_allows.len(), 1);
    assert!(
        report
            .to_string()
            .contains("unused allows, which may be stale:\n  target-size: toolbar icons are 20px"),
        "{report}"
    );
    Ok(())
}

#[test]
fn an_empty_reason_is_refused() {
    let tree = tree();
    let result = Audit::wcag22_aa()
        .allow(Rule::UnlabelledControl, "  ")
        .evaluate(&AuditInput::new(&tree));
    let Err(error) = result else {
        panic!("expected an error");
    };
    assert!(matches!(
        error,
        AuditError::EmptyReason {
            rule: Rule::UnlabelledControl
        }
    ));
    assert_eq!(
        error.to_string(),
        "allowing `unlabelled-control` needs a reason, such as an issue to fix it in"
    );
}

#[test]
fn within_limits_the_audit_to_a_scope() -> TestResult {
    let tree = tree();
    let dialog = get_by_role(role::Dialog).name("Settings").any_role();
    let report = Audit::wcag22_aa()
        .within(&dialog)
        .evaluate(&AuditInput::new(&tree))?;
    assert_eq!(report.findings.len(), 1);

    let missing = get_by_role(role::Menu).any_role();
    assert!(matches!(
        Audit::wcag22_aa()
            .within(&missing)
            .evaluate(&AuditInput::new(&tree)),
        Err(AuditError::ScopeNotFound { .. })
    ));
    Ok(())
}

#[test]
fn only_runs_the_rules_named() -> TestResult {
    let tree = tree();
    let audit = Audit::wcag22_aa().only(&[Rule::TargetSize, Rule::FocusVisible]);
    assert_eq!(audit.rules(), [Rule::FocusVisible, Rule::TargetSize]);
    assert_eq!(audit.needs(), [Needs::Tree, Needs::FocusFrames]);
    let report = audit.evaluate(&AuditInput::new(&tree))?;
    assert!(report.passed());
    Ok(())
}

#[test]
fn the_report_counts_roleless_nodes() -> TestResult {
    let tree = TreeBuilder::window("Plain")
        .generic(|g| g.text("Hello"))
        .build();
    let report = Audit::wcag22_aa().evaluate(&AuditInput::new(&tree))?;
    assert!(report.roleless > 0);
    assert!(
        report
            .to_string()
            .contains("no role, so the name, keyboard and target rules")
    );
    Ok(())
}

#[derive(Debug, Clone, Copy)]
struct NoDialogs;

const NO_DIALOGS: RuleInfo = RuleInfo {
    id: "no-dialogs",
    summary: "this app shows no dialogs",
    criteria: &[],
    level: Level::Warning,
    needs: Needs::Tree,
};

impl CustomRule for NoDialogs {
    fn info(self) -> &'static RuleInfo {
        &NO_DIALOGS
    }

    fn check(self, input: &AuditInput<'_>) -> Vec<Finding> {
        let tree = input.tree();
        tree.iter()
            .filter(|n| n.role == icedwright_types::Role::Dialog)
            .map(|n| Finding::new(RuleRef::Custom(&NO_DIALOGS), tree, n, "a dialog"))
            .collect()
    }
}

#[test]
fn custom_rules_run_beside_the_built_in_ones() -> TestResult {
    let tree = tree();
    let report = Audit::wcag22_aa()
        .only(&[])
        .with_rule(NoDialogs)
        .evaluate(&AuditInput::new(&tree))?;
    assert_eq!(report.findings.len(), 1);
    assert!(report.passed(), "a warning does not fail the audit");
    assert_eq!(
        report
            .findings
            .first()
            .map(|f| f.rule.to_string())
            .as_deref(),
        Some("no-dialogs")
    );
    Ok(())
}
