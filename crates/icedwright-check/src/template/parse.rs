//! The template grammar: the semantic YAML, one entry per line, plus regular expressions in
//! slashes and `/children` directives.

use icedwright_locator::TextMatch;
use icedwright_semantics::yaml::{self, STATE_NAMES};
use icedwright_types::{Role, StateValue};

use super::{Attr, Children, Entry, Level, NumberField, TemplateError};

pub(super) fn parse(source: &str) -> Result<Level, TemplateError> {
    let source = yaml::normalise(source);
    let source = source.as_ref();
    let indent = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    let mut lines = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        if raw.trim().is_empty() {
            continue;
        }
        let line = Line {
            number: index + 1,
            text: raw.to_owned(),
            base: indent,
        };
        if raw.trim_start_matches(' ').starts_with('\t') {
            return Err(line.error(0, "indent with spaces, not tabs"));
        }
        let own = raw.len() - raw.trim_start_matches(' ').len();
        let relative = own - indent.min(own);
        if relative % 2 != 0 {
            return Err(line.error(own, "indentation must be a multiple of two spaces"));
        }
        lines.push((relative / 2, line));
    }
    let mut cursor = 0;
    let level = parse_level(&lines, &mut cursor, 0)?;
    if let Some((_, line)) = lines.get(cursor) {
        return Err(line.error(line.indent(), "entry is indented under nothing"));
    }
    Ok(level)
}

struct Line {
    number: usize,
    text: String,
    base: usize,
}

impl Line {
    fn indent(&self) -> usize {
        self.text.len() - self.text.trim_start_matches(' ').len()
    }

    /// An error at a byte offset into the line.
    fn error(&self, offset: usize, message: &str) -> TemplateError {
        let shown = self.text.get(self.base.min(self.indent())..).unwrap_or("");
        TemplateError {
            line: self.number,
            column: offset.saturating_sub(self.base.min(self.indent())) + 1,
            message: message.to_owned(),
            text: shown.to_owned(),
        }
    }
}

fn parse_level(
    lines: &[(usize, Line)],
    cursor: &mut usize,
    depth: usize,
) -> Result<Level, TemplateError> {
    let mut level = Level::default();
    while let Some((line_depth, line)) = lines.get(*cursor) {
        if *line_depth < depth {
            break;
        }
        if *line_depth > depth {
            let Some(parent) = level.entries.last_mut() else {
                return Err(line.error(line.indent(), "entry is indented under nothing"));
            };
            let mut children = parse_level(lines, cursor, depth + 1)?;
            if parent.text.is_none() {
                parent.text = children.value.take();
            }
            parent.children = children;
            continue;
        }
        *cursor += 1;
        let start = line.indent();
        let Some(item) = line.text.get(start..).and_then(|t| t.strip_prefix("- ")) else {
            return Err(line.error(start, "expected `- ` to start an entry"));
        };
        let item_start = start + 2;
        let first = level.entries.is_empty() && level.mode.is_none() && level.value.is_none();
        if let Some(mode) = item.strip_prefix("/children:") {
            if !first {
                return Err(line.error(item_start, "`/children` must be the first entry"));
            }
            level.mode = Some(match mode.trim() {
                "contain" => Children::Contain,
                "equal" => Children::Equal,
                "deep-equal" => Children::DeepEqual,
                other => {
                    return Err(line.error(
                        item_start + 11,
                        &format!("`/children` is contain, equal or deep-equal, not `{other}`"),
                    ));
                }
            });
            level.directive_line = Some(line.number);
            continue;
        }
        if let Some(value) = item.strip_prefix("/value:") {
            if depth == 0 || !level.entries.is_empty() || level.value.is_some() {
                return Err(line.error(item_start, "`/value` must be the first child of a node"));
            }
            let mut scanner = Scanner::new(value.trim_start());
            let offset = item_start + 7 + (value.len() - value.trim_start().len());
            let text = scanner
                .scalar()
                .map_err(|(at, message)| line.error(offset + at, &message))?;
            level.value = Some(text);
            continue;
        }
        let entry = parse_entry(item, line.number)
            .map_err(|(at, message)| line.error(item_start + at, &message))?;
        level.entries.push(entry);
    }
    Ok(level)
}

fn parse_entry(item: &str, line: usize) -> Result<Entry, (usize, String)> {
    let mut scanner = Scanner::new(item);
    let word = scanner.take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    let role = Role::from_selector_name(word).ok_or_else(|| {
        let known = Role::ALL.iter().map(|r| r.selector_name());
        let closest = known
            .map(|name| (strsim::levenshtein(word, name), name))
            .min()
            .filter(|(distance, _)| *distance <= 2)
            .map(|(_, name)| format!("; did you mean `{name}`?"))
            .unwrap_or_default();
        (0, format!("unknown role `{word}`{closest}"))
    })?;
    let mut entry = Entry {
        line,
        key: String::new(),
        role,
        name: None,
        attrs: Vec::new(),
        text: None,
        children: Level::default(),
    };
    if scanner.eat(" ") {
        match scanner.peek() {
            Some('"' | '/') => entry.name = Some(scanner.text_match()?),
            Some('[') => scanner.offset -= 1,
            _ => {
                return Err((
                    scanner.offset,
                    "expected a quoted name, `/regex/` or `[`".into(),
                ));
            }
        }
    }
    while scanner.eat(" [") {
        entry.attrs.push(parse_attr(&mut scanner)?);
        if !scanner.eat("]") {
            return Err((scanner.offset, "expected `]`".to_owned()));
        }
    }
    entry.key = item.get(..scanner.offset).unwrap_or(item).to_owned();
    if scanner.eat(": ") {
        let text = scanner.scalar()?;
        entry.text = Some(text);
    } else {
        scanner.eat(":");
    }
    if !scanner.rest().is_empty() {
        return Err((scanner.offset, format!("unexpected `{}`", scanner.rest())));
    }
    Ok(entry)
}

const OTHER_ATTRIBUTES: &[&str] = &[
    "level",
    "position",
    "set-size",
    "description",
    "placeholder",
    "tooltip",
    "value",
    "min",
    "max",
    "step",
];

fn parse_attr(scanner: &mut Scanner<'_>) -> Result<Attr, (usize, String)> {
    let at = scanner.offset;
    let name = scanner.take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'));
    let has_value = scanner.eat("=");
    if let Some(prop) = name.strip_prefix("prop:") {
        if !has_value {
            return Err((scanner.offset, "expected `=` after a prop".to_owned()));
        }
        return Ok(Attr::Prop(prop.to_owned(), scanner.text_match()?));
    }
    if let Some((state, _)) = STATE_NAMES.iter().find(|(_, n)| *n == name) {
        let value = if has_value {
            let at = scanner.offset;
            let word = scanner.take_while(|c| c.is_ascii_alphabetic());
            word.parse::<StateValue>()
                .map_err(|error| (at, error.to_string()))?
        } else {
            StateValue::Bool(true)
        };
        return Ok(Attr::State(*state, value));
    }
    if !OTHER_ATTRIBUTES.contains(&name) {
        let known = STATE_NAMES
            .iter()
            .map(|(_, n)| *n)
            .chain(OTHER_ATTRIBUTES.iter().copied());
        let closest = known
            .map(|known| (strsim::levenshtein(name, known), known))
            .min()
            .filter(|(distance, _)| *distance <= 2)
            .map(|(_, known)| format!("; did you mean `{known}`?"))
            .unwrap_or_default();
        return Err((at, format!("unknown attribute `{name}`{closest}")));
    }
    if !has_value {
        return Err((
            scanner.offset,
            format!("`{name}` needs a value, as `{name}=..`"),
        ));
    }
    let attr = match name {
        "level" => Attr::Level(scanner.unsigned()?),
        "position" => Attr::Position(scanner.unsigned()?),
        "set-size" => Attr::SetSize(scanner.unsigned()?),
        "description" => Attr::Description(scanner.text_match()?),
        "placeholder" => Attr::Placeholder(scanner.text_match()?),
        "tooltip" => Attr::Tooltip(scanner.text_match()?),
        "min" => Attr::Number(NumberField::Min, scanner.number()?),
        "max" => Attr::Number(NumberField::Max, scanner.number()?),
        "step" => Attr::Number(NumberField::Step, scanner.number()?),
        _ => Attr::Number(NumberField::Value, scanner.number()?),
    };
    Ok(attr)
}

struct Scanner<'a> {
    input: &'a str,
    offset: usize,
}

impl<'a> Scanner<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, offset: 0 }
    }

    fn rest(&self) -> &'a str {
        self.input.get(self.offset..).unwrap_or_default()
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn eat(&mut self, prefix: &str) -> bool {
        if self.rest().starts_with(prefix) {
            self.offset += prefix.len();
            return true;
        }
        false
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|c: char| !keep(c)).unwrap_or(rest.len());
        self.offset += end;
        rest.get(..end).unwrap_or_default()
    }

    fn unsigned<T: std::str::FromStr>(&mut self) -> Result<T, (usize, String)> {
        let at = self.offset;
        self.take_while(|c| c.is_ascii_digit())
            .parse()
            .map_err(|_| (at, "expected a whole number".to_owned()))
    }

    fn number(&mut self) -> Result<f64, (usize, String)> {
        let at = self.offset;
        let text =
            self.take_while(|c| c.is_ascii_digit() || matches!(c, '-' | '.' | 'e' | 'E' | '+'));
        text.parse()
            .map_err(|_| (at, format!("`{text}` is not a number")))
    }

    /// A quoted string, matched exactly after collapsing whitespace, or a `/regex/`.
    fn text_match(&mut self) -> Result<TextMatch, (usize, String)> {
        let at = self.offset;
        if self.peek() == Some('/') {
            let pattern = self.regex()?;
            return TextMatch::try_regex(&pattern).map_err(|error| (at, error.to_string()));
        }
        Ok(TextMatch::exact(self.quoted()?))
    }

    /// The rest of the line: a quoted string, a `/regex/`, or plain text.
    fn scalar(&mut self) -> Result<TextMatch, (usize, String)> {
        let rest = self.rest();
        let regex_like = rest.len() > 1 && rest.starts_with('/') && rest.ends_with('/');
        if rest.starts_with('"') || regex_like {
            let text = self.text_match()?;
            if self.rest().is_empty() {
                return Ok(text);
            }
            let message = if rest.starts_with('"') {
                "unexpected text after the closing quote"
            } else {
                "unexpected text after the closing `/` of the regex; quote text that starts and \
                 ends with `/`"
            };
            return Err((self.offset, message.into()));
        }
        self.offset = self.input.len();
        Ok(TextMatch::exact(rest))
    }

    fn regex(&mut self) -> Result<String, (usize, String)> {
        let start = self.offset;
        self.eat("/");
        let mut pattern = String::new();
        loop {
            let Some(c) = self.peek() else {
                return Err((start, "unterminated `/regex/`".to_owned()));
            };
            self.offset += c.len_utf8();
            match c {
                '/' => return Ok(pattern),
                '\\' if self.peek() == Some('/') => {
                    self.offset += 1;
                    pattern.push('/');
                }
                '\\' => {
                    pattern.push('\\');
                    if let Some(next) = self.peek() {
                        self.offset += next.len_utf8();
                        pattern.push(next);
                    }
                }
                c => pattern.push(c),
            }
        }
    }

    fn quoted(&mut self) -> Result<String, (usize, String)> {
        let start = self.offset;
        if !self.eat("\"") {
            return Err((start, "expected `\"`".to_owned()));
        }
        let mut out = String::new();
        loop {
            let Some(c) = self.peek() else {
                return Err((start, "unterminated string".to_owned()));
            };
            self.offset += c.len_utf8();
            match c {
                '"' => return Ok(out),
                '\\' => out.push(self.escape()?),
                c => out.push(c),
            }
        }
    }

    fn escape(&mut self) -> Result<char, (usize, String)> {
        let at = self.offset.saturating_sub(1);
        let Some(c) = self.peek() else {
            return Err((at, "unterminated escape".to_owned()));
        };
        self.offset += c.len_utf8();
        match c {
            '"' => Ok('"'),
            '\\' => Ok('\\'),
            'n' => Ok('\n'),
            't' => Ok('\t'),
            'r' => Ok('\r'),
            'u' if !self.rest().starts_with('{') => {
                let digits = self.rest().get(..4).unwrap_or_default();
                let code = digits
                    .chars()
                    .all(|c| c.is_ascii_hexdigit())
                    .then(|| u32::from_str_radix(digits, 16).ok())
                    .flatten()
                    .and_then(char::from_u32)
                    .ok_or((at, "expected `{` or four hex digits after `\\u`".to_owned()))?;
                self.offset += 4;
                Ok(code)
            }
            'u' => {
                self.eat("{");
                let digits = self.take_while(|c| c.is_ascii_hexdigit());
                if !self.eat("}") {
                    return Err((at, "expected `}` to close `\\u{..}`".to_owned()));
                }
                u32::from_str_radix(digits, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or((at, format!("`\\u{{{digits}}}` is not a character")))
            }
            other => Err((at, format!("unknown escape `\\{other}`"))),
        }
    }
}
