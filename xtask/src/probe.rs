//! Checks on the probe line, the four crates linked into users' apps: `probe-deps`,
//! `probe-line-check` and `probe-symbols`.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::error::{Error, Result};

/// The probe-line crates and the commit scope each uses.
pub const LINE: [(&str, &str); 4] = [
    ("icedwright-types", "types"),
    ("icedwright-probe-macros", "probe-macros"),
    ("icedwright-probe", "probe"),
    ("icedwright-protocol", "protocol"),
];

const FEATURELESS_DEPS: [&str; 3] = ["iced_core", "icedwright-probe-macros", "icedwright-types"];
const RELEASING_TYPES: [&str; 4] = ["feat", "fix", "perf", "refactor"];
const DEFER_TRAILER: &str = "Probe-Line: defer";

/// Package names in `cargo tree --prefix depth --format {p}` output at the given depth.
pub fn tree_names(output: &str, depth: Option<usize>) -> BTreeSet<String> {
    output
        .lines()
        .filter_map(|line| {
            let digits = line.chars().take_while(char::is_ascii_digit).count();
            let level: usize = line[..digits].parse().ok()?;
            if depth.is_some_and(|d| d != level) {
                return None;
            }
            line[digits..].split_whitespace().next().map(str::to_owned)
        })
        .collect()
}

/// The featureless probe may depend on exactly `iced_core`, `icedwright-types` and its macros.
pub fn check_featureless(direct: &BTreeSet<String>) -> Vec<String> {
    let allowed: BTreeSet<String> = FEATURELESS_DEPS.iter().map(|s| (*s).to_owned()).collect();
    let mut problems: Vec<String> = direct
        .difference(&allowed)
        .map(|extra| format!("the featureless probe depends on `{extra}`; it may depend only on {FEATURELESS_DEPS:?}"))
        .collect();
    problems.extend(allowed.difference(direct).map(|missing| format!("the featureless probe no longer depends on `{missing}`; update the rule if that is intended")));
    problems
}

pub fn check_no_tokio(feature: &str, names: &BTreeSet<String>) -> Option<String> {
    names.contains("tokio").then(|| {
        format!("the probe with `{feature}` pulls in tokio, which must stay out of apps' builds")
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Compatible,
    Breaking,
    NoBaseline,
    /// A proc-macro crate, which has no library API for `cargo semver-checks` to compare.
    NoLibrary,
}

/// Reads `cargo semver-checks`' exit status and output; `None` when it failed for another reason.
pub fn classify(success: bool, output: &str) -> Option<Verdict> {
    if success {
        return Some(Verdict::Compatible);
    }
    if output.contains("semver requires new") {
        return Some(Verdict::Breaking);
    }
    if output.contains("no crates with library targets selected") {
        return Some(Verdict::NoLibrary);
    }
    if output.contains("not found") || output.contains("no matching package") {
        return Some(Verdict::NoBaseline);
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Header<'a> {
    kind: &'a str,
    scope: Option<&'a str>,
    breaking: bool,
}

fn parse_header(message: &str) -> Option<Header<'_>> {
    let subject = message.lines().next()?;
    let (head, _) = subject.split_once(": ")?;
    let (head, bang) = head.strip_suffix('!').map_or((head, false), |h| (h, true));
    let (kind, scope) = match head.split_once('(') {
        Some((kind, rest)) => (kind, Some(rest.strip_suffix(')')?)),
        None => (head, None),
    };
    let footer = message
        .lines()
        .any(|line| line.starts_with("BREAKING CHANGE:") || line.starts_with("BREAKING-CHANGE:"));
    Some(Header {
        kind,
        scope,
        breaking: bang || footer,
    })
}

fn scoped_to_line(header: &Header<'_>) -> bool {
    header
        .scope
        .is_some_and(|scope| LINE.iter().any(|(_, s)| *s == scope))
}

/// Decides whether the commits since the last probe-line release describe the change honestly.
/// `verdicts` pairs each crate with what `cargo semver-checks` found; `changed` is every path
/// changed since the tag.
pub fn decide(
    verdicts: &[(&str, Verdict)],
    commits: &[String],
    changed: &[String],
) -> (Vec<String>, Vec<String>) {
    let headers: Vec<Header<'_>> = commits.iter().filter_map(|c| parse_header(c)).collect();
    let breaking = headers.iter().any(|h| scoped_to_line(h) && h.breaking);
    let releasing = headers
        .iter()
        .any(|h| scoped_to_line(h) && RELEASING_TYPES.contains(&h.kind));
    let deferred = commits
        .iter()
        .any(|c| c.lines().any(|line| line.trim() == DEFER_TRAILER));
    let mut problems = Vec::new();
    let mut notes = Vec::new();
    for (krate, verdict) in verdicts {
        let scope = LINE
            .iter()
            .find(|(name, _)| name == krate)
            .map_or("probe", |(_, s)| *s);
        match verdict {
            Verdict::NoBaseline => notes.push(format!("{krate} has no published baseline yet; semver check skipped")),
            Verdict::NoLibrary => notes.push(format!("{krate} is a proc-macro crate with no library API; semver check skipped")),
            Verdict::Breaking if !breaking => problems.push(format!(
                "cargo semver-checks finds a breaking change in {krate}, but no probe-line commit is marked breaking; use `feat({scope})!:` or a BREAKING CHANGE footer"
            )),
            Verdict::Breaking | Verdict::Compatible => {}
        }
    }
    for (krate, scope) in LINE {
        let prefix = format!("crates/{krate}/");
        let touched = changed.iter().any(|path| {
            path.strip_prefix(&prefix)
                .is_some_and(|rest| rest.starts_with("src/") || rest == "Cargo.toml")
        });
        if touched && !releasing && !deferred {
            problems.push(format!(
                "{krate} changed since the last probe-line release, but no feat, fix, perf or refactor commit is scoped to the probe line; use `fix({scope}): ...` for a patch bump, or add a `{DEFER_TRAILER}` trailer"
            ));
        }
    }
    (problems, notes)
}

/// Any symbol from the probe's remote endpoint, after demangling.
pub fn remote_symbols<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut found: Vec<String> = names
        .into_iter()
        .map(|name| format!("{:#}", rustc_demangle::demangle(name)))
        .filter(|name| name.contains("icedwright_probe::remote"))
        .collect();
    found.sort();
    found.dedup();
    found
}

fn cargo(root: &Path) -> Command {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command.current_dir(root);
    command
}

fn output(command: &mut Command, what: &str) -> Result<Output> {
    let output = command.stderr(Stdio::inherit()).output()?;
    if !output.status.success() {
        return Err(Error::new(format!("{what} failed")));
    }
    Ok(output)
}

fn probe_tree(
    root: &Path,
    features: Option<&str>,
    depth: Option<usize>,
) -> Result<BTreeSet<String>> {
    let mut command = cargo(root);
    command.args([
        "tree",
        "-p",
        "icedwright-probe",
        "-e",
        "normal,build",
        "--no-default-features",
        "--prefix",
        "depth",
        "--format",
        "{p}",
    ]);
    if let Some(features) = features {
        command.args(["--features", features]);
    }
    if let Some(depth) = depth {
        command.args(["--depth", &depth.to_string()]);
    }
    let out = output(&mut command, "cargo tree")?;
    Ok(tree_names(&String::from_utf8_lossy(&out.stdout), depth))
}

pub fn run_deps(root: &Path) -> Result<Vec<String>> {
    let mut problems = check_featureless(&probe_tree(root, None, Some(1))?);
    for feature in ["semantics", "control"] {
        problems.extend(check_no_tokio(
            feature,
            &probe_tree(root, Some(feature), None)?,
        ));
    }
    Ok(problems)
}

fn git(root: &Path, args: &[&str]) -> Result<Option<String>> {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .stderr(Stdio::null())
        .output()?;
    Ok(out
        .status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned()))
}

pub fn run_line_check(root: &Path) -> Result<(Vec<String>, Vec<String>)> {
    let Some(tag) = git(
        root,
        &["describe", "--tags", "--abbrev=0", "--match", "probe-v*"],
    )?
    else {
        return Ok((
            Vec::new(),
            vec!["no probe-v tag exists yet, so there is no release to compare against".to_owned()],
        ));
    };
    let tag = tag.trim().to_owned();
    let baseline = tag.trim_start_matches("probe-v").to_owned();
    let range = format!("{tag}..HEAD");
    let log = git(root, &["log", "--format=%B%x1e", &range])?
        .ok_or_else(|| Error::new("git log failed"))?;
    let commits: Vec<String> = log
        .split('\u{1e}')
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
        .collect();
    let diff = git(root, &["diff", "--name-only", &range])?
        .ok_or_else(|| Error::new("git diff failed"))?;
    let changed: Vec<String> = diff.lines().map(str::to_owned).collect();
    let mut verdicts = Vec::new();
    for (krate, _) in LINE {
        let out = cargo(root)
            .args([
                "semver-checks",
                "--package",
                krate,
                "--baseline-version",
                &baseline,
            ])
            .output()?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let Some(verdict) = classify(out.status.success(), &text) else {
            eprintln!("{text}");
            return Err(Error::new(format!(
                "cargo semver-checks failed for {krate}"
            )));
        };
        verdicts.push((krate, verdict));
    }
    Ok(decide(&verdicts, &commits, &changed))
}

pub fn run_symbols(root: &Path) -> Result<Vec<String>> {
    let out = output(
        cargo(root).args([
            "build",
            "--locked",
            "--release",
            "-p",
            "examples-notes",
            "--message-format",
            "json",
        ]),
        "cargo build of examples-notes",
    )?;
    let mut binaries = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if let Some(path) = message
            .get("executable")
            .and_then(serde_json::Value::as_str)
        {
            binaries.push(path.to_owned());
        }
    }
    if binaries.is_empty() {
        return Err(Error::new("examples-notes built no binary to inspect"));
    }
    let mut problems = Vec::new();
    for binary in binaries {
        let data = std::fs::read(&binary)?;
        let file = object::File::parse(&*data)?;
        let names: Vec<&str> = object::Object::symbols(&file)
            .filter_map(|s| object::ObjectSymbol::name(&s).ok())
            .collect();
        problems.extend(
            remote_symbols(names)
                .into_iter()
                .map(|s| format!("{binary} contains {s} without the remote feature")),
        );
    }
    Ok(problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEATURELESS: &str = "0icedwright-probe v0.1.0 (/w/crates/icedwright-probe)\n1iced_core v0.14.0\n1icedwright-probe-macros v0.1.0 (proc-macro) (/w/crates/icedwright-probe-macros)\n1icedwright-types v0.1.0 (/w/crates/icedwright-types)\n";

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_featureless_probe_passes_with_exactly_its_three_dependencies() {
        let direct = tree_names(FEATURELESS, Some(1));
        assert_eq!(
            direct,
            set(&["iced_core", "icedwright-probe-macros", "icedwright-types"])
        );
        assert_eq!(check_featureless(&direct), Vec::<String>::new());
    }

    #[test]
    fn a_fourth_direct_dependency_fails() {
        let direct = tree_names(&format!("{FEATURELESS}1serde v1.0.0\n"), Some(1));
        let problems = check_featureless(&direct);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("`serde`"));
    }

    #[test]
    fn tokio_under_semantics_fails() {
        let names = tree_names(
            "0icedwright-probe v0.1.0\n1iced_runtime v0.14.0\n2tokio v1.0.0\n",
            None,
        );
        assert!(check_no_tokio("semantics", &names).is_some());
        assert!(check_no_tokio("semantics", &tree_names(FEATURELESS, None)).is_none());
    }

    fn commits(messages: &[&str]) -> Vec<String> {
        messages.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_breaking_verdict_passes_with_a_breaking_scoped_commit() {
        let (problems, _) = decide(
            &[("icedwright-types", Verdict::Breaking)],
            &commits(&["feat(types)!: rename Role::Link"]),
            &[],
        );
        assert_eq!(problems, Vec::<String>::new());
    }

    #[test]
    fn a_breaking_footer_counts() {
        let (problems, _) = decide(
            &[("icedwright-probe", Verdict::Breaking)],
            &commits(&["feat(probe): x\n\nBREAKING CHANGE: y"]),
            &[],
        );
        assert_eq!(problems, Vec::<String>::new());
    }

    #[test]
    fn a_breaking_verdict_fails_with_only_a_feature() {
        let (problems, _) = decide(
            &[("icedwright-types", Verdict::Breaking)],
            &commits(&["feat(types): rename Role::Link"]),
            &[],
        );
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("feat(types)!:"), "{problems:?}");
    }

    #[test]
    fn a_source_change_without_a_scoped_releasing_commit_fails() {
        let changed = vec!["crates/icedwright-protocol/src/lib.rs".to_owned()];
        let (problems, _) = decide(
            &[],
            &commits(&["feat(locator): add nth", "docs(protocol): typo"]),
            &changed,
        );
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].contains("icedwright-protocol") && problems[0].contains("fix(protocol)"),
            "{problems:?}"
        );
        let (fixed, _) = decide(&[], &commits(&["fix(protocol): handshake"]), &changed);
        assert_eq!(fixed, Vec::<String>::new());
    }

    #[test]
    fn tests_and_benches_do_not_need_a_release() {
        let changed = vec![
            "crates/icedwright-probe/tests/a.rs".to_owned(),
            "crates/icedwright-probe/benches/b.rs".to_owned(),
        ];
        assert_eq!(
            decide(&[], &commits(&["test(probe): more"]), &changed).0,
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_defer_trailer_excuses_a_source_change() {
        let changed = vec!["crates/icedwright-types/src/role.rs".to_owned()];
        let (problems, _) = decide(
            &[],
            &commits(&["docs(types): fix rustdoc\n\nProbe-Line: defer"]),
            &changed,
        );
        assert_eq!(problems, Vec::<String>::new());
    }

    #[test]
    fn semver_checks_output_is_classified() {
        assert_eq!(classify(true, ""), Some(Verdict::Compatible));
        assert_eq!(
            classify(false, "--- failure ...\nsemver requires new major version"),
            Some(Verdict::Breaking)
        );
        assert_eq!(
            classify(
                false,
                "error: no crates with library targets selected, nothing to semver-check"
            ),
            Some(Verdict::NoLibrary)
        );
        assert_eq!(
            classify(false, "error: package `icedwright-insight` not found"),
            Some(Verdict::NoBaseline)
        );
        assert_eq!(classify(false, "error: could not compile"), None);
    }

    #[test]
    fn a_proc_macro_crate_is_skipped_with_a_note() {
        let (problems, notes) =
            decide(&[("icedwright-probe-macros", Verdict::NoLibrary)], &[], &[]);
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(
            notes,
            [
                "icedwright-probe-macros is a proc-macro crate with no library API; semver check skipped"
            ]
        );
    }

    #[test]
    fn a_crate_without_a_baseline_is_skipped_by_name() {
        let (problems, notes) = decide(&[("icedwright-protocol", Verdict::NoBaseline)], &[], &[]);
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(
            notes,
            ["icedwright-protocol has no published baseline yet; semver check skipped"]
        );
    }

    #[test]
    fn remote_endpoint_symbols_are_found_after_demangling() {
        let names = [
            "_ZN16icedwright_probe6remote8Endpoint5start17h0123456789abcdefE",
            "_ZN16icedwright_probe8semantic17h0123456789abcdefE",
            "main",
        ];
        assert_eq!(
            remote_symbols(names),
            ["icedwright_probe::remote::Endpoint::start"]
        );
        assert_eq!(remote_symbols(["main"]), Vec::<String>::new());
    }
}
