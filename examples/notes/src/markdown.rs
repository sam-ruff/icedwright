//! The little Markdown the reader shows: paragraphs separated by blank lines, and inline
//! `[label](url)` links.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Text(String),
    Link { label: String, url: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paragraph {
    pub segments: Vec<Segment>,
}

impl Paragraph {
    pub fn links(&self) -> impl Iterator<Item = (&str, &str)> {
        self.segments.iter().filter_map(|segment| match segment {
            Segment::Link { label, url } => Some((label.as_str(), url.as_str())),
            Segment::Text(_) => None,
        })
    }
}

pub fn parse(body: &str) -> Vec<Paragraph> {
    body.split("\n\n")
        .map(|block| block.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|block| !block.is_empty())
        .map(|block| Paragraph {
            segments: segments(&block),
        })
        .collect()
}

fn segments(block: &str) -> Vec<Segment> {
    let mut found = Vec::new();
    let mut rest = block;
    while let Some((before, label, url, after)) = next_link(rest) {
        if !before.is_empty() {
            found.push(Segment::Text(before.to_owned()));
        }
        found.push(Segment::Link {
            label: label.to_owned(),
            url: url.to_owned(),
        });
        rest = after;
    }
    if !rest.is_empty() {
        found.push(Segment::Text(rest.to_owned()));
    }
    found
}

/// The text before the next link, its label and URL, and the text after it.
fn next_link(text: &str) -> Option<(&str, &str, &str, &str)> {
    let open = text.find('[')?;
    let close = open + text[open..].find("](")?;
    let end = close + text[close..].find(')')?;
    let label = &text[open + 1..close];
    let url = &text[close + 2..end];
    if label.is_empty() || url.is_empty() || label.contains('[') {
        let (skipped, rest) = text.split_at(open + 1);
        let (before, label, url, after) = next_link(rest)?;
        let before = &text[..skipped.len() + before.len()];
        return Some((before, label, url, after));
    }
    Some((&text[..open], label, url, &text[end + 1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Segment {
        Segment::Text(text.to_owned())
    }

    fn link(label: &str, url: &str) -> Segment {
        Segment::Link {
            label: label.to_owned(),
            url: url.to_owned(),
        }
    }

    #[test]
    fn blank_lines_separate_paragraphs_and_lines_join() {
        let paragraphs = parse("Dig the beds.\nThen water.\n\n\nMulch.");
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(paragraphs[0].segments, [text("Dig the beds. Then water.")]);
        assert_eq!(paragraphs[1].segments, [text("Mulch.")]);
    }

    #[test]
    fn links_are_split_out_of_the_text() {
        let paragraphs = parse("See the [Seed catalogue](https://example.org/seeds) first.");
        assert_eq!(
            paragraphs[0].segments,
            [
                text("See the "),
                link("Seed catalogue", "https://example.org/seeds"),
                text(" first.")
            ]
        );
        assert_eq!(
            paragraphs[0].links().collect::<Vec<_>>(),
            [("Seed catalogue", "https://example.org/seeds")]
        );
    }

    #[test]
    fn a_bracket_that_is_not_a_link_stays_text() {
        let paragraphs = parse("Pots [large] and [a](b)");
        assert_eq!(
            paragraphs[0].segments,
            [text("Pots [large] and "), link("a", "b")]
        );
        assert_eq!(parse("Only [half")[0].segments, [text("Only [half")]);
    }

    #[test]
    fn an_empty_body_has_no_paragraphs() {
        assert!(parse("\n\n  \n").is_empty());
    }
}
