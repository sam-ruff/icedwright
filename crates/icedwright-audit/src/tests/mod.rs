//! Unit tests over hand-built trees and frames.

mod audit;
mod contrast;
mod drive;
mod keyboard;
mod names;
mod pointer;
mod target;

use icedwright_check::Rgba;
use icedwright_semantics::{NodePath, SemanticTree, WindowId};
use icedwright_types::{Frame, Logical, Physical, Point, Rect, Role, ScaleFactor, Size};

use crate::{Audit, AuditInput, AuditReport, Finding, Rule};

pub type TestResult = Result<(), Box<dyn std::error::Error>>;

pub fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(width, height))
}

pub fn logical(x: f32, y: f32, width: f32, height: f32) -> Logical<Rect> {
    Logical(rect(x, y, width, height))
}

/// A frame at `scale` where `paint` gives each physical pixel's colour.
pub fn frame_at(
    width: u32,
    height: u32,
    scale: ScaleFactor,
    paint: impl Fn(u32, u32) -> Rgba,
) -> Frame {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            rgba.extend_from_slice(&paint(x, y).0);
        }
    }
    match Frame::new(rgba, Physical::new(Size::new(width, height)), scale) {
        Ok(frame) => frame,
        Err(error) => panic!("test frame: {error}"),
    }
}

pub fn frame(width: u32, height: u32, paint: impl Fn(u32, u32) -> Rgba) -> Frame {
    frame_at(width, height, ScaleFactor::ONE, paint)
}

pub fn window(tree: &SemanticTree) -> WindowId {
    tree.iter()
        .next()
        .map(|n| n.window)
        .unwrap_or_else(|| panic!("empty tree"))
}

/// The path of the only node with this role and name.
pub fn path(tree: &SemanticTree, role: Role, name: &str) -> NodePath {
    let found: Vec<_> = tree
        .iter()
        .filter(|n| n.role == role && n.name.as_deref().unwrap_or("") == name)
        .collect();
    assert_eq!(
        found.len(),
        1,
        "expected one {role:?} {name:?} in {tree:#?}"
    );
    found[0].path.clone()
}

/// Runs one rule over `input`.
pub fn run(rule: Rule, input: &AuditInput<'_>) -> AuditReport {
    match Audit::wcag22_aa()
        .only(&[rule])
        .probe_pointer(true)
        .evaluate(input)
    {
        Ok(report) => report,
        Err(error) => panic!("audit: {error}"),
    }
}

/// The findings of one rule over a tree alone.
pub fn tree_findings(rule: Rule, tree: &SemanticTree) -> Vec<Finding> {
    run(rule, &AuditInput::new(tree)).findings
}
