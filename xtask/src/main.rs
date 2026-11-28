//! Repository tasks: `cargo xtask <task>`. Each check prints one line per problem and exits
//! non-zero when it finds any.

mod determinism;
mod docs_check;
mod error;
mod gen_docs;
mod lint_must_use;
mod lint_seeds;
mod lint_tags;
mod lint_waits;
mod markers;
mod milestones;
mod probe;
mod rust;
mod studio_review;
mod tree;
mod upstream;

use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use error::{Error, Result};
use tree::DiskTree;

const USAGE: &str = "usage: cargo xtask <task>

  lint-waits          allowlisted disallowed_methods exceptions
  lint-seeds          every proptest is seeded
  lint-must-use       #[must_use] placement on public types
  lint-tags           every end-to-end test carries its milestone tag
  docs-check          docs coverage, snippets, navigation and generated pages
  gen-docs [name..]   regenerate generated pages, or only the named generators
  status              regenerate the Status page's upstream table
  determinism         run the end-to-end suite twice and compare traces
  burn                keep every core busy until stdin closes
  probe-deps          the probe's dependency rules
  probe-line-check    probe-line commits match the change
  probe-symbols       no remote endpoint symbols in a release build
  studio-review [--out DIR]
                      render every studio view and state as PNGs for design review";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((task, rest)) = args.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    match run(task, rest) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Prints each problem and returns whether there were none.
fn report(task: &str, problems: &[impl Display]) -> bool {
    for problem in problems {
        eprintln!("error: {problem}");
    }
    if problems.is_empty() {
        println!("{task}: ok");
    } else {
        eprintln!(
            "{task}: {} problem{}",
            problems.len(),
            if problems.len() == 1 { "" } else { "s" }
        );
    }
    problems.is_empty()
}

fn run(task: &str, args: &[String]) -> Result<bool> {
    let root = workspace_root();
    let tree = DiskTree::new(&root);
    match task {
        "lint-waits" => Ok(report(task, &lint_waits::run(&tree)?)),
        "lint-seeds" => Ok(report(task, &lint_seeds::run(&tree)?)),
        "lint-must-use" => Ok(report(task, &lint_must_use::run(&tree)?)),
        "lint-tags" => Ok(report(task, &lint_tags::run(&tree)?)),
        "docs-check" => docs_check(&tree),
        "gen-docs" => gen_docs(&tree, args),
        "status" => gen_docs(&tree, &["status".to_owned()]),
        "determinism" => Ok(report(
            task,
            &determinism::check(&determinism::NextestSuite::new(&root))?,
        )),
        "burn" => determinism::burn().map(|()| true),
        "probe-deps" => Ok(report(task, &probe::run_deps(&root)?)),
        "probe-line-check" => {
            let (problems, notes) = probe::run_line_check(&root)?;
            notes.iter().for_each(|note| println!("note: {note}"));
            Ok(report(task, &problems))
        }
        "probe-symbols" => Ok(report(task, &probe::run_symbols(&root)?)),
        "studio-review" => studio_review::run(&root, args),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            Ok(true)
        }
        other => Err(Error::new(format!("unknown task `{other}`\n\n{USAGE}"))),
    }
}

fn docs_check(tree: &DiskTree) -> Result<bool> {
    let generators = gen_docs::production(tree)?;
    let generators: Vec<&dyn gen_docs::Generator> = generators.iter().map(AsRef::as_ref).collect();
    let config = docs_check::CoverageConfig::load(tree)?;
    let report_ = docs_check::DocsCheck::new(tree, &generators, config).run()?;
    for exclusion in &report_.exclusions {
        println!("excluded: {} ({})", exclusion.name, exclusion.reason);
    }
    Ok(report("docs-check", &report_.problems))
}

fn gen_docs(tree: &DiskTree, names: &[String]) -> Result<bool> {
    let generators = gen_docs::production(tree)?;
    let known: Vec<&str> = generators.iter().map(|g| g.name()).collect();
    if let Some(unknown) = names.iter().find(|name| !known.contains(&name.as_str())) {
        return Err(Error::new(format!(
            "unknown generator `{unknown}`; known: {}",
            known.join(", ")
        )));
    }
    for generator in &generators {
        if !names.is_empty() && !names.iter().any(|name| name == generator.name()) {
            continue;
        }
        let changed = gen_docs::write(tree, generator.as_ref())?;
        let state = if changed { "updated" } else { "unchanged" };
        println!(
            "gen-docs {}: {} {state}",
            generator.name(),
            generator.page()
        );
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree::Tree;

    #[test]
    fn the_root_holds_the_workspace_manifest() {
        assert!(tree::DiskTree::new(workspace_root()).is_file("Cargo.toml"));
    }
}
