//! What the agent reads: the tree as YAML with refs, and screenshots as PNG.

use icedwright_semantics::SemanticTree;
use icedwright_semantics::yaml::{self, YamlOptions};
use icedwright_types::{Frame, Role};

/// Every window's content as YAML, under a line naming the window.
pub fn snapshot_yaml(tree: &SemanticTree, window: Option<u32>) -> String {
    let options = YamlOptions {
        refs: true,
        ..YamlOptions::default()
    };
    let mut out = String::new();
    for root in tree.roots() {
        let Some(node) = tree.get(*root) else {
            continue;
        };
        if window.is_some_and(|w| u64::from(w) != node.window.0) {
            continue;
        }
        if node.role != Role::Window {
            out.push_str(&yaml::write(tree, *root, &options));
            continue;
        }
        let title = node.name.as_deref().unwrap_or("");
        out.push_str(&format!("- window {title:?} [window={}]:\n", node.window.0));
        for line in yaml::write(tree, *root, &options).lines() {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The frame as a PNG.
pub fn png(frame: &Frame) -> Result<Vec<u8>, png::EncodingError> {
    let size = frame.size().get();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, size.width, size.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(frame.rgba())?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use icedwright_types::{Physical, ScaleFactor, Size};

    use super::*;

    #[test]
    fn a_frame_encodes_as_a_png() -> Result<(), Box<dyn std::error::Error>> {
        let frame = Frame::new(
            vec![255; 16],
            Physical::new(Size::new(2, 2)),
            ScaleFactor::default(),
        )?;
        let bytes = png(&frame)?;
        assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
        Ok(())
    }
}
