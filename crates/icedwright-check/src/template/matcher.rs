//! Matching a parsed template against the YAML view of a tree.

use icedwright_locator::TextMatch;
use icedwright_semantics::yaml::{self, YamlOptions};
use icedwright_semantics::{Node, NodeId, SemanticTree, Value};
use icedwright_types::Role;

use super::{
    Attr, Children, Entry, Level, MatchReport, Mismatch, NumberField, Reason, Template, key_line,
};

pub(super) fn run(template: &Template, tree: &SemanticTree, root: NodeId) -> MatchReport {
    let options = YamlOptions::default();
    let actual = yaml::write(tree, root, &options);
    let report = |mismatch| MatchReport {
        mismatch,
        template: template.source.clone(),
        actual: actual.clone(),
    };
    let view = match yaml::read(&actual) {
        Ok(view) => view,
        Err(error) => {
            return report(Some(Mismatch {
                line: 1,
                template_index: 1,
                expected: String::new(),
                found: None,
                reason: Reason::Unreadable(error.to_string()),
                scope: actual.clone(),
            }));
        }
    };
    let Some(window) = view.roots().first().copied() else {
        return report(None);
    };
    let whole_window = tree
        .get(root)
        .is_some_and(|node| node.role == Role::Window && node.parent.is_none());
    let subject = if whole_window {
        window
    } else {
        children(&view, window).first().copied().unwrap_or(window)
    };
    let matcher = Matcher { view: &view };
    let outcome = match template.root.mode.unwrap_or(Children::Contain) {
        Children::Contain => {
            let candidates: Vec<NodeId> = std::iter::once(subject)
                .filter(|id| *id != window)
                .chain(view.descendants(subject))
                .collect();
            matcher.contain(&template.root.entries, &candidates, subject, false)
        }
        mode => matcher.exact(
            &template.root,
            subject,
            mode == Children::DeepEqual,
            template.root.directive_line.unwrap_or(1),
        ),
    };
    let Err(fail) = outcome else {
        return report(None);
    };
    let template_index = template
        .line_numbers
        .iter()
        .position(|line| *line == fail.line)
        .map_or(1, |index| index + 1);
    report(Some(Mismatch {
        line: fail.line,
        template_index,
        expected: fail.expected,
        found: fail.found.map(|id| key_line(&view, id)),
        reason: fail.reason,
        scope: yaml::write(&view, fail.scope, &options),
    }))
}

struct Fail {
    line: usize,
    expected: String,
    found: Option<NodeId>,
    reason: Reason,
    scope: NodeId,
}

struct Matcher<'t> {
    view: &'t SemanticTree,
}

fn children(view: &SemanticTree, id: NodeId) -> &[NodeId] {
    view.get(id)
        .map(|n| n.children.as_slice())
        .unwrap_or_default()
}

fn is_text_role(role: Role) -> bool {
    matches!(role, Role::Text | Role::Paragraph)
}

impl Matcher<'_> {
    /// Each entry takes the earliest candidate after the one before it that it matches.
    fn contain(
        &self,
        entries: &[Entry],
        candidates: &[NodeId],
        scope: NodeId,
        deep: bool,
    ) -> Result<(), Fail> {
        let mut next = 0;
        let mut previous: Option<usize> = None;
        for entry in entries {
            let rest = candidates.get(next..).unwrap_or_default();
            let found = rest
                .iter()
                .position(|id| self.entry(entry, *id, deep).is_ok());
            let Some(offset) = found else {
                return Err(self.diagnose(entry, candidates, next, previous, scope, deep));
            };
            next += offset + 1;
            previous = Some(entry.line);
        }
        Ok(())
    }

    /// The children of `parent` are exactly the level's entries, in order.
    fn exact(
        &self,
        level: &Level,
        parent: NodeId,
        deep: bool,
        owner_line: usize,
    ) -> Result<(), Fail> {
        let actual = children(self.view, parent);
        for (index, entry) in level.entries.iter().enumerate() {
            let Some(id) = actual.get(index) else {
                return Err(Fail {
                    line: entry.line,
                    expected: entry.key.clone(),
                    found: None,
                    reason: Reason::Missing,
                    scope: parent,
                });
            };
            self.entry(entry, *id, deep)?;
        }
        if let Some(extra) = actual.get(level.entries.len()) {
            return Err(Fail {
                line: level.directive_line.unwrap_or(owner_line),
                expected: String::new(),
                found: Some(*extra),
                reason: Reason::Extra,
                scope: parent,
            });
        }
        Ok(())
    }

    fn entry(&self, entry: &Entry, id: NodeId, deep: bool) -> Result<(), Fail> {
        let fail = |reason| Fail {
            line: entry.line,
            expected: entry.key.clone(),
            found: Some(id),
            reason,
            scope: self.view.get(id).and_then(|n| n.parent).unwrap_or(id),
        };
        let Some(node) = self.view.get(id) else {
            return Err(fail(Reason::Missing));
        };
        if let Some(reason) = self.own_fields(entry, node) {
            return Err(fail(reason));
        }
        let default = if deep {
            Children::DeepEqual
        } else {
            Children::Contain
        };
        match entry.children.mode.unwrap_or(default) {
            Children::Contain => self.contain(&entry.children.entries, &node.children, id, false),
            mode => self.exact(&entry.children, id, mode == Children::DeepEqual, entry.line),
        }
    }

    /// Why the node's own fields do not match the entry, ignoring children.
    fn own_fields(&self, entry: &Entry, node: &Node) -> Option<Reason> {
        if entry.role != node.role {
            return Some(Reason::Role { found: node.role });
        }
        if let Some(name) = &entry.name
            && !node.name.as_deref().is_some_and(|n| name.matches(n))
        {
            return Some(Reason::Name {
                found: node.name.clone(),
            });
        }
        if let Some(reason) = entry.attrs.iter().find_map(|attr| attr_differs(attr, node)) {
            return Some(reason);
        }
        if let Some(text) = &entry.text {
            let found = self.text(node);
            if !text.matches(&found) {
                return Some(Reason::Text { found });
            }
        }
        None
    }

    /// A text node's text, a node's text value, or else the text of the text nodes below it.
    fn text(&self, node: &Node) -> String {
        if is_text_role(node.role) {
            return node.name.clone().unwrap_or_default();
        }
        if let Some(Value::Text(value)) = &node.value {
            return value.clone();
        }
        let mut parts = Vec::new();
        self.collect_text(node, &mut parts);
        parts.join(" ")
    }

    fn collect_text(&self, node: &Node, parts: &mut Vec<String>) {
        for child in node.children.iter().filter_map(|id| self.view.get(*id)) {
            if is_text_role(child.role) {
                parts.extend(child.name.clone());
                continue;
            }
            self.collect_text(child, parts);
        }
    }

    /// The most useful failure for an entry no candidate matched: an order violation, the
    /// reason the closest candidate failed, or a plain miss.
    fn diagnose(
        &self,
        entry: &Entry,
        candidates: &[NodeId],
        next: usize,
        previous: Option<usize>,
        scope: NodeId,
        deep: bool,
    ) -> Fail {
        let earlier = candidates.get(..next).unwrap_or_default();
        if let (Some(after), Some(id)) = (
            previous,
            earlier
                .iter()
                .find(|id| self.entry(entry, **id, deep).is_ok()),
        ) {
            return Fail {
                line: entry.line,
                expected: entry.key.clone(),
                found: Some(*id),
                reason: Reason::OutOfOrder { after },
                scope,
            };
        }
        let rest = candidates.get(next..).unwrap_or_default();
        let closest = rest
            .iter()
            .filter_map(|id| {
                self.view
                    .get(*id)
                    .map(|node| (*id, self.closeness(entry, node)))
            })
            .filter(|(_, score)| *score > 0)
            .fold(
                None,
                |best: Option<(NodeId, u32)>, (id, score)| match best {
                    Some((_, top)) if top >= score => best,
                    _ => Some((id, score)),
                },
            );
        if let Some((id, _)) = closest
            && let Err(mut fail) = self.entry(entry, id, deep)
        {
            if fail.line == entry.line {
                fail.scope = scope;
            }
            return fail;
        }
        Fail {
            line: entry.line,
            expected: entry.key.clone(),
            found: None,
            reason: Reason::Missing,
            scope,
        }
    }

    /// How close a node comes to an entry: zero unless the role is the same.
    fn closeness(&self, entry: &Entry, node: &Node) -> u32 {
        if entry.role != node.role {
            return 0;
        }
        let name = entry
            .name
            .as_ref()
            .is_none_or(|name| node.name.as_deref().is_some_and(|n| name.matches(n)));
        let attrs = entry
            .attrs
            .iter()
            .filter(|attr| attr_differs(attr, node).is_none())
            .count();
        let text = entry
            .text
            .as_ref()
            .is_some_and(|text| text.matches(&self.text(node)));
        1 + 8 * u32::from(name) + 2 * u32::from(text) + u32::try_from(attrs).unwrap_or(u32::MAX / 2)
    }
}

fn text_differs(name: &str, expected: &TextMatch, found: Option<&String>) -> Option<Reason> {
    if found.is_some_and(|f| expected.matches(f)) {
        return None;
    }
    Some(Reason::Attribute {
        name: name.to_owned(),
        expected: expected.to_string(),
        found: found.map(|f| format!("{f:?}")),
    })
}

fn attr_differs(attr: &Attr, node: &Node) -> Option<Reason> {
    let whole = |name: &str, expected: Option<u32>, found: Option<u32>| {
        (expected != found).then(|| Reason::Attribute {
            name: name.to_owned(),
            expected: expected.map(|e| e.to_string()).unwrap_or_default(),
            found: found.map(|f| f.to_string()),
        })
    };
    match attr {
        Attr::State(state, expected) => {
            let found = node.states.get(*state);
            (found != Some(*expected)).then_some(Reason::State {
                state: *state,
                expected: *expected,
                found,
            })
        }
        Attr::Level(level) => whole(
            "level",
            Some(u32::from(*level)),
            node.set.level.map(u32::from),
        ),
        Attr::Position(position) => whole("position", Some(*position), node.set.position),
        Attr::SetSize(size) => whole("set-size", Some(*size), node.set.size),
        Attr::Description(text) => text_differs("description", text, node.description.as_ref()),
        Attr::Placeholder(text) => text_differs("placeholder", text, node.placeholder.as_ref()),
        Attr::Tooltip(text) => text_differs("tooltip", text, node.tooltip.as_ref()),
        Attr::Prop(prop, text) => text_differs(&format!("prop:{prop}"), text, node.props.get(prop)),
        Attr::Number(field, expected) => {
            let found = match &node.value {
                Some(Value::Number {
                    now,
                    min,
                    max,
                    step,
                }) => match field {
                    NumberField::Value => Some(*now),
                    NumberField::Min => *min,
                    NumberField::Max => *max,
                    NumberField::Step => *step,
                },
                _ => None,
            };
            (found != Some(*expected)).then(|| Reason::Attribute {
                name: field.name().to_owned(),
                expected: expected.to_string(),
                found: found.map(|f| f.to_string()),
            })
        }
    }
}
