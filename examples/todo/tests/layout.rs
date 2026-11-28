//! The layout at phone and desktop widths: the toolbar wraps at 360 px, which the tree's
//! bounds show.

mod common;

use icedwright::prelude::*;
use icedwright::snapshot::YamlOptions;
use icedwright_semantics::yaml;
use todo::Annotations;
use todo::store::MemoryStore;

fn tree_at(width: f32) -> icedwright::Result<String> {
    let mut h = common::builder(MemoryStore::with_titles(["Buy milk"]), Annotations::On)
        .size(common::width(width))
        .build()?;
    let tree = h.tree()?;
    let options = YamlOptions {
        include_bounds: true,
        ..YamlOptions::default()
    };
    Ok(tree
        .roots()
        .iter()
        .map(|root| yaml::write(&tree, *root, &options))
        .collect())
}

fn top(h: &mut Harness<impl TestProgram>, locator: Locator) -> icedwright::Result<f32> {
    let resolved = h.locate(locator).resolve()?;
    Ok(resolved.node().map_or(0.0, |node| node.bounds.y))
}

// milestone: Core
#[test]
fn the_toolbar_wraps_on_a_phone_and_not_on_a_desktop() -> icedwright::Result {
    let all = || get_by_role(role::ToggleButton).name("All").any_role();
    let reload = || get_by_role(role::Button).name("Reload").any_role();

    let mut desktop = common::builder(MemoryStore::default(), Annotations::On)
        .size(common::width(1024.0))
        .build()?;
    assert_eq!(top(&mut desktop, all())?, top(&mut desktop, reload())?);

    let mut phone = common::builder(MemoryStore::default(), Annotations::On)
        .size(common::width(360.0))
        .build()?;
    assert!(top(&mut phone, reload())? > top(&mut phone, all())?);
    Ok(())
}

// milestone: Core
#[test]
fn the_tree_at_each_size_shows_the_wrap() -> icedwright::Result {
    insta::assert_snapshot!("desktop", tree_at(1024.0)?);
    insta::assert_snapshot!("phone", tree_at(360.0)?);
    Ok(())
}
