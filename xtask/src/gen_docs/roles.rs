//! The Roles and states reference and the Snapshots state-name table, from `Role::ALL`,
//! `Capabilities::NAMED` and `yaml::STATE_NAMES`, with descriptions from the doc comments in
//! `icedwright-types`.

use std::collections::BTreeMap;

use icedwright_semantics::yaml::STATE_NAMES;
use icedwright_types::role::{Capabilities, Role};
use syn::parse::{Parse, ParseStream};

use super::{Generator, code, table};
use crate::error::{Error, Result};
use crate::rust;
use crate::tree::Tree;

const ROLE_SOURCE: &str = "crates/icedwright-types/src/role.rs";
const STATE_SOURCE: &str = "crates/icedwright-types/src/state.rs";
const ROLES_PAGE: &str = "site/reference/roles-and-states.md";

/// One row of the role table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleRow {
    pub type_name: &'static str,
    pub selector: &'static str,
    pub aria: Option<&'static str>,
    pub accesskit: &'static str,
    pub capabilities: Vec<&'static str>,
    pub click_target: bool,
}

impl RoleRow {
    pub fn of(role: Role) -> Self {
        Self {
            type_name: role.type_name(),
            selector: role.selector_name(),
            aria: role.aria_name(),
            accesskit: role.accesskit_name(),
            capabilities: role.capabilities().names().collect(),
            click_target: role.is_click_target(),
        }
    }

    pub fn all() -> Vec<Self> {
        Role::ALL.iter().copied().map(Self::of).collect()
    }
}

/// Every role with its names, capabilities and whether it is a click target.
#[derive(Debug)]
pub struct RolesGenerator {
    rows: Vec<RoleRow>,
}

impl RolesGenerator {
    pub fn new(rows: Vec<RoleRow>) -> Self {
        Self { rows }
    }
}

impl Generator for RolesGenerator {
    fn name(&self) -> &'static str {
        "roles"
    }

    fn page(&self) -> &str {
        ROLES_PAGE
    }

    fn render(&self) -> String {
        let rows: Vec<Vec<String>> = self
            .rows
            .iter()
            .map(|row| {
                vec![
                    code(row.type_name),
                    code(row.selector),
                    row.aria.map(code).unwrap_or_default(),
                    code(row.accesskit),
                    row.capabilities
                        .iter()
                        .map(|name| code(name))
                        .collect::<Vec<_>>()
                        .join(", "),
                    if row.click_target { "yes" } else { "" }.to_owned(),
                ]
            })
            .collect();
        table(
            &[
                "Role type",
                "Selector",
                "ARIA",
                "AccessKit",
                "Capabilities",
                "Click target",
            ],
            &rows,
        )
    }
}

/// One capability trait, what its doc comment says it unlocks, and the roles that have it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityRow {
    pub name: &'static str,
    pub doc: String,
    pub roles: Vec<&'static str>,
}

impl CapabilityRow {
    /// Every capability in `Capabilities::NAMED`, each with its trait's doc comment.
    pub fn load(tree: &dyn Tree) -> Result<Vec<Self>> {
        let docs = trait_docs(&tree.read(ROLE_SOURCE)?)?;
        Capabilities::NAMED
            .iter()
            .map(|(capability, name)| {
                let doc = docs.get(*name).cloned().ok_or_else(|| {
                    Error::new(format!(
                        "{ROLE_SOURCE}: capability `{name}` has no documented trait"
                    ))
                })?;
                let roles = Role::ALL
                    .iter()
                    .filter(|role| role.capabilities().contains(*capability))
                    .map(|role| role.type_name())
                    .collect();
                Ok(Self { name, doc, roles })
            })
            .collect()
    }
}

/// The doc comment of every trait in a source file, by trait name.
fn trait_docs(source: &str) -> Result<BTreeMap<String, String>> {
    let file = rust::parse(ROLE_SOURCE, source)?;
    Ok(file
        .items
        .iter()
        .filter_map(|item| match item {
            syn::Item::Trait(item) => Some((item.ident.to_string(), rust::doc_text(&item.attrs))),
            _ => None,
        })
        .collect())
}

/// The capability traits, what each unlocks and which roles implement it.
#[derive(Debug)]
pub struct CapabilitiesGenerator {
    rows: Vec<CapabilityRow>,
}

impl CapabilitiesGenerator {
    pub fn new(rows: Vec<CapabilityRow>) -> Self {
        Self { rows }
    }
}

impl Generator for CapabilitiesGenerator {
    fn name(&self) -> &'static str {
        "capabilities"
    }

    fn page(&self) -> &str {
        ROLES_PAGE
    }

    fn render(&self) -> String {
        let rows: Vec<Vec<String>> = self
            .rows
            .iter()
            .map(|row| {
                vec![
                    code(row.name),
                    row.doc.clone(),
                    row.roles
                        .iter()
                        .map(|name| code(name))
                        .collect::<Vec<_>>()
                        .join(", "),
                ]
            })
            .collect();
        table(&["Trait", "What it is for", "Roles"], &rows)
    }
}

/// One state: its `StateName` variant, the name YAML and selectors use, and its meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateRow {
    pub variant: String,
    pub name: &'static str,
    pub meaning: String,
}

impl StateRow {
    /// Every entry of `yaml::STATE_NAMES`, with the doc comment of its `StateName` variant.
    pub fn load(tree: &dyn Tree) -> Result<Vec<Self>> {
        let meanings = state_docs(&tree.read(STATE_SOURCE)?)?;
        STATE_NAMES
            .iter()
            .map(|(state, name)| {
                let variant = format!("{state:?}");
                let meaning = meanings.get(&variant).cloned().ok_or_else(|| {
                    Error::new(format!(
                        "{STATE_SOURCE}: state `{variant}` has no doc comment in `state_names!`"
                    ))
                })?;
                Ok(Self {
                    variant,
                    name,
                    meaning,
                })
            })
            .collect()
    }
}

/// One `/// doc` `Variant => "name",` entry of the `state_names!` table.
struct StateEntry {
    variant: String,
    doc: String,
}

struct StateEntries(Vec<StateEntry>);

impl Parse for StateEntries {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut entries = Vec::new();
        while !input.is_empty() {
            let attrs = syn::Attribute::parse_outer(input)?;
            let variant: syn::Ident = input.parse()?;
            input.parse::<syn::Token![=>]>()?;
            input.parse::<syn::LitStr>()?;
            input.parse::<syn::Token![,]>()?;
            entries.push(StateEntry {
                variant: variant.to_string(),
                doc: rust::doc_text(&attrs),
            });
        }
        Ok(Self(entries))
    }
}

/// The doc comment of each variant in the `state_names!` invocation, by variant.
fn state_docs(source: &str) -> Result<BTreeMap<String, String>> {
    let file = rust::parse(STATE_SOURCE, source)?;
    let invocation = file
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Macro(item) if item.mac.path.is_ident("state_names") => Some(&item.mac),
            _ => None,
        })
        .ok_or_else(|| Error::new(format!("{STATE_SOURCE}: no `state_names!` invocation")))?;
    let entries: StateEntries = invocation
        .parse_body()
        .map_err(|e| Error::new(format!("{STATE_SOURCE}: cannot read `state_names!`: {e}")))?;
    Ok(entries
        .0
        .into_iter()
        .map(|entry| (entry.variant, entry.doc))
        .collect())
}

/// Every state name with what it means, on the Roles and states page.
#[derive(Debug)]
pub struct StatesGenerator {
    rows: Vec<StateRow>,
}

impl StatesGenerator {
    pub fn new(rows: Vec<StateRow>) -> Self {
        Self { rows }
    }
}

impl Generator for StatesGenerator {
    fn name(&self) -> &'static str {
        "states"
    }

    fn page(&self) -> &str {
        ROLES_PAGE
    }

    fn render(&self) -> String {
        let rows: Vec<Vec<String>> = self
            .rows
            .iter()
            .map(|row| vec![code(row.name), row.meaning.clone()])
            .collect();
        table(&["State", "Meaning"], &rows)
    }
}

/// The state names the YAML writer and template reader use, on the Snapshots reference.
#[derive(Debug)]
pub struct YamlGenerator {
    rows: Vec<StateRow>,
}

impl YamlGenerator {
    pub const PAGE: &str = "site/reference/snapshots.md";

    pub fn new(rows: Vec<StateRow>) -> Self {
        Self { rows }
    }
}

impl Generator for YamlGenerator {
    fn name(&self) -> &'static str {
        "yaml"
    }

    fn page(&self) -> &str {
        Self::PAGE
    }

    fn render(&self) -> String {
        let rows: Vec<Vec<String>> = self
            .rows
            .iter()
            .map(|row| vec![code(&format!("StateName::{}", row.variant)), code(row.name)])
            .collect();
        table(&["State", "Name"], &rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::memory::MemTree;

    #[test]
    fn roles_render_one_row_each_with_blank_cells_for_missing_names() {
        let rows = vec![RoleRow::of(Role::Window), RoleRow::of(Role::TreeItem)];
        assert_eq!(
            RolesGenerator::new(rows).render(),
            "| Role type | Selector | ARIA | AccessKit | Capabilities | Click target |\n\
             |---|---|---|---|---|---|\n\
             | `Window` | `window` | | `Window` | | |\n\
             | `TreeItem` | `treeitem` | `treeitem` | `TreeItem` | `Checkable`, `Expandable`, `SelectableItem`, `Leveled` | yes |\n"
        );
    }

    #[test]
    fn every_role_is_listed() {
        assert_eq!(RoleRow::all().len(), Role::ALL.len());
    }

    #[test]
    fn capabilities_take_their_text_from_the_trait_docs() {
        let source = "/// Roles that have a checked state: `check`.\npub trait Checkable {}\n";
        let tree = MemTree::new(&[(ROLE_SOURCE, source)]);
        let Err(error) = CapabilityRow::load(&tree) else {
            panic!("a capability with no trait loaded");
        };
        assert!(error.to_string().contains("`Editable`"), "{error}");

        let docs = trait_docs(source).unwrap();
        assert_eq!(
            docs["Checkable"],
            "Roles that have a checked state: `check`."
        );
        let rows = vec![CapabilityRow {
            name: "Checkable",
            doc: docs["Checkable"].clone(),
            roles: vec!["CheckBox", "Switch"],
        }];
        assert_eq!(
            CapabilitiesGenerator::new(rows).render(),
            "| Trait | What it is for | Roles |\n|---|---|---|\n\
             | `Checkable` | Roles that have a checked state: `check`. | `CheckBox`, `Switch` |\n"
        );
    }

    #[test]
    fn state_meanings_come_from_the_state_names_table() {
        let source = "state_names! {\n    /// The node takes no input.\n    Disabled => \"disabled\",\n    /// Checked, unchecked\n    /// or mixed.\n    Checked => \"checked\",\n}\n";
        let docs = state_docs(source).unwrap();
        assert_eq!(docs["Disabled"], "The node takes no input.");
        assert_eq!(docs["Checked"], "Checked, unchecked or mixed.");
        let rows = vec![
            StateRow {
                variant: "Disabled".to_owned(),
                name: "disabled",
                meaning: docs["Disabled"].clone(),
            },
            StateRow {
                variant: "Checked".to_owned(),
                name: "checked",
                meaning: docs["Checked"].clone(),
            },
        ];
        assert_eq!(
            StatesGenerator::new(rows.clone()).render(),
            "| State | Meaning |\n|---|---|\n\
             | `disabled` | The node takes no input. |\n\
             | `checked` | Checked, unchecked or mixed. |\n"
        );
        assert_eq!(
            YamlGenerator::new(rows).render(),
            "| State | Name |\n|---|---|\n\
             | `StateName::Disabled` | `disabled` |\n\
             | `StateName::Checked` | `checked` |\n"
        );
    }

    #[test]
    fn a_state_with_no_doc_comment_is_an_error() {
        let tree = MemTree::new(&[(STATE_SOURCE, "state_names! {}\n")]);
        let Err(error) = StateRow::load(&tree) else {
            panic!("states loaded with no docs");
        };
        assert!(error.to_string().contains("`Disabled`"), "{error}");
    }
}
