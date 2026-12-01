//! Unit tests over synthetic trees built from raw recordings, so every geometry and source is
//! exactly what the test says.

mod actionability;
mod assertion;
mod clicks;
mod expectations;
mod input;
mod report;
mod retry;
mod scroll;
mod slider;

use icedwright_protocol::{
    RawAnnotation, RawCall, RawNode, RawTree, RawWindow, RawWindowInfo, WindowId,
};
use icedwright_semantics::{NodePath, SemanticTree, infer};
use icedwright_types::{Point, Rect, Role, ScaleFactor, Size, StateName, StateValue, Vector};
use proptest::test_runner::{Config, RngSeed};

/// A proptest config with its seed fixed from the test name.
pub fn seeded(name: &str) -> Config {
    let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    Config {
        rng_seed: RngSeed::Fixed(seed),
        cases: 128,
        failure_persistence: None,
        ..Config::default()
    }
}

pub fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(width, height))
}

/// An annotated node.
pub fn annotated(role: Role, name: &str, bounds: Rect) -> RawNode {
    annotated_with(role, name, bounds, |_| {})
}

pub fn annotated_with(
    role: Role,
    name: &str,
    bounds: Rect,
    edit: impl FnOnce(&mut RawAnnotation),
) -> RawNode {
    let mut annotation = RawAnnotation {
        role: Some(role),
        name: (!name.is_empty()).then(|| name.to_owned()),
        ..RawAnnotation::default()
    };
    edit(&mut annotation);
    RawNode::new(RawCall::Annotation(Box::new(annotation)), bounds)
}

pub fn state(annotation: &mut RawAnnotation, state: StateName, on: bool) {
    annotation.states.push((state, StateValue::Bool(on)));
}

pub fn text(content: &str, bounds: Rect) -> RawNode {
    RawNode::new(
        RawCall::Text {
            content: content.to_owned(),
        },
        bounds,
    )
}

pub fn container(bounds: Rect, children: Vec<RawNode>) -> RawNode {
    RawNode::new(RawCall::Container, bounds).with_children(children)
}

pub fn scrollable(
    bounds: Rect,
    content: Size,
    translation: Vector,
    ordinal: u32,
    children: Vec<RawNode>,
) -> RawNode {
    RawNode::new(
        RawCall::Scrollable {
            content_bounds: Rect::new(bounds.position(), content),
            translation,
            ordinal,
        },
        bounds,
    )
    .with_children(children)
}

pub fn overlay(depth: u16, children: Vec<RawNode>) -> RawNode {
    RawNode::new(RawCall::Overlay { depth }, rect(0.0, 0.0, 800.0, 600.0)).with_children(children)
}

/// One 800 by 600 window holding `children`.
pub fn raw(children: Vec<RawNode>) -> RawTree {
    let id = WindowId(0);
    let size = Size::new(800.0, 600.0);
    RawTree {
        windows: vec![RawWindow {
            id: Some(id),
            info: Some(RawWindowInfo {
                id,
                title: "test".to_owned(),
                size,
                scale_factor: ScaleFactor::default(),
            }),
            root: RawNode::new(RawCall::Group, Rect::new(Point::ORIGIN, size))
                .with_children(children),
        }],
    }
}

pub fn tree(children: Vec<RawNode>) -> SemanticTree {
    infer(&raw(children))
}

/// The path of the only node with this role and name.
pub fn path(tree: &SemanticTree, role: Role, name: &str) -> NodePath {
    let found: Vec<_> = tree
        .iter()
        .filter(|n| n.role == role && n.name.as_deref().unwrap_or("") == name)
        .collect();
    assert_eq!(found.len(), 1, "expected one {role} {name:?} in {tree:#?}");
    found[0].path.clone()
}
