//! A hand-written recursive descent parser over byte offsets. It never panics on any input,
//! and every error points at the problem.

use std::fmt;

use icedwright_semantics::yaml::STATE_NAMES;
use icedwright_types::{Role, StateValue};

use super::{AstAttribute, AstEngine, AstRelation, AstStep, AstText, AstTextKind, SelectorAst};

/// A selector that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub struct ParseError {
    /// The whole selector.
    pub input: String,
    /// The byte offset of the problem.
    pub offset: usize,
    /// How many bytes the problem spans.
    pub len: usize,
    /// What would have been accepted there.
    pub expected: Vec<&'static str>,
    /// What went wrong.
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let before = self.input.get(..self.offset).unwrap_or(&self.input);
        let spanned = self
            .input
            .get(self.offset..self.offset + self.len)
            .map_or(1, |s| s.chars().count().max(1));
        write!(
            f,
            "{}\n{}\n{}{}",
            self.message,
            self.input,
            " ".repeat(before.chars().count()),
            "^".repeat(spanned)
        )
    }
}

const STEP_NAMES: &[&str] = &[
    "page",
    "role",
    "text",
    "label",
    "placeholder",
    "tooltip",
    "test-id",
    "id",
    "type",
    "has-text",
    "has-not-text",
    "has",
    "has-not",
    "and",
    "or",
    "right-of",
    "left-of",
    "above",
    "below",
    "near",
    "visible",
    "as-role",
    "first",
    "last",
    "nth",
];

fn attribute_names() -> Vec<&'static str> {
    let mut names = vec!["name", "description", "level", "include-hidden"];
    names.extend(STATE_NAMES.iter().map(|(_, n)| *n));
    names
}

fn nearest(wanted: &str, candidates: &[&'static str]) -> Option<&'static str> {
    candidates
        .iter()
        .map(|c| (strsim::normalized_damerau_levenshtein(wanted, c), *c))
        .filter(|(score, _)| *score >= 0.5)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c)| c)
}

fn did_you_mean(wanted: &str, candidates: &[&'static str]) -> String {
    nearest(wanted, candidates).map_or_else(String::new, |c| format!(". Did you mean \"{c}\"?"))
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

type Result<T> = std::result::Result<T, ParseError>;

impl<'a> Parser<'a> {
    fn error(
        &self,
        offset: usize,
        len: usize,
        expected: &[&'static str],
        message: String,
    ) -> ParseError {
        ParseError {
            input: self.input.to_owned(),
            offset,
            len,
            expected: expected.to_vec(),
            message,
        }
    }

    fn rest(&self) -> &'a str {
        self.input.get(self.pos..).unwrap_or_default()
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn eat(&mut self, prefix: &str) -> bool {
        if self.rest().starts_with(prefix) {
            self.pos += prefix.len();
            return true;
        }
        false
    }

    fn expect(&mut self, prefix: &'static str) -> Result<()> {
        if self.eat(prefix) {
            return Ok(());
        }
        Err(self.error(self.pos, 1, &[prefix], format!("expected `{prefix}`")))
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|c: char| !keep(c)).unwrap_or(rest.len());
        self.pos += end;
        rest.get(..end).unwrap_or_default()
    }

    fn spaces(&mut self) {
        self.take_while(|c| c == ' ');
    }

    fn selector(&mut self, nested: bool) -> Result<SelectorAst> {
        let start = self.pos;
        let first = self.step()?;
        if !matches!(first, AstStep::Scope { .. }) {
            return Err(self.error(
                start,
                self.pos - start,
                &[
                    "page",
                    "role",
                    "text",
                    "label",
                    "placeholder",
                    "tooltip",
                    "test-id",
                    "id",
                    "type",
                ],
                "a selector starts with a scope step such as `role=button`".to_owned(),
            ));
        }
        let mut steps = vec![first];
        loop {
            self.spaces();
            if self.eat(">>") {
                self.spaces();
                steps.push(self.step()?);
                continue;
            }
            if self.rest().is_empty() || (nested && self.peek() == Some(')')) {
                return Ok(SelectorAst { steps });
            }
            return Err(self.error(
                self.pos,
                1,
                &[">>"],
                "expected `>>` between steps".to_owned(),
            ));
        }
    }

    fn step(&mut self) -> Result<AstStep> {
        let start = self.pos;
        let word = self.take_while(|c| c.is_ascii_lowercase() || c == '-');
        match word {
            "first" => return Ok(AstStep::First),
            "last" => return Ok(AstStep::Last),
            "page" => {
                return Ok(AstStep::Scope {
                    engine: AstEngine::Page,
                    attributes: self.attributes()?,
                });
            }
            "" => {
                return Err(self.error(
                    start,
                    1,
                    STEP_NAMES,
                    "expected a step such as `role=button`".to_owned(),
                ));
            }
            _ => {}
        }
        if !STEP_NAMES.contains(&word) {
            return Err(self.error(
                start,
                word.len(),
                STEP_NAMES,
                format!("unknown step \"{word}\"{}", did_you_mean(word, STEP_NAMES)),
            ));
        }
        self.expect("=")?;
        match word {
            "nth" => Ok(AstStep::Nth(self.integer()?)),
            "role" => {
                let role = self.role()?;
                Ok(AstStep::Scope {
                    engine: AstEngine::Role(role),
                    attributes: self.attributes()?,
                })
            }
            "text" | "label" | "placeholder" | "tooltip" => {
                let text = self.text()?;
                let engine = match word {
                    "text" => AstEngine::Text(text),
                    "label" => AstEngine::Label(text),
                    "placeholder" => AstEngine::Placeholder(text),
                    _ => AstEngine::Tooltip(text),
                };
                Ok(AstStep::Scope {
                    engine,
                    attributes: self.attributes()?,
                })
            }
            "test-id" | "id" | "type" => {
                let value = self.string()?;
                let engine = match word {
                    "test-id" => AstEngine::TestId(value),
                    "id" => AstEngine::WidgetId(value),
                    _ => AstEngine::Type(value),
                };
                Ok(AstStep::Scope {
                    engine,
                    attributes: self.attributes()?,
                })
            }
            "has-text" => Ok(AstStep::HasText {
                negate: false,
                text: self.text()?,
            }),
            "has-not-text" => Ok(AstStep::HasText {
                negate: true,
                text: self.text()?,
            }),
            "has" => Ok(AstStep::Has {
                negate: false,
                inner: self.group()?,
            }),
            "has-not" => Ok(AstStep::Has {
                negate: true,
                inner: self.group()?,
            }),
            "and" => Ok(AstStep::And(self.group()?)),
            "or" => Ok(AstStep::Or(self.group()?)),
            "visible" => Ok(AstStep::Visible(self.boolean()?)),
            "as-role" => {
                let role = self.role()?;
                Ok(AstStep::AsRole {
                    role,
                    attributes: self.attributes()?,
                })
            }
            _ => {
                let relation = match word {
                    "right-of" => AstRelation::RightOf,
                    "left-of" => AstRelation::LeftOf,
                    "above" => AstRelation::Above,
                    "below" => AstRelation::Below,
                    _ => AstRelation::Near,
                };
                let anchor = self.group()?;
                let distance = if relation == AstRelation::Near && self.eat(",") {
                    Some(self.number()?)
                } else {
                    None
                };
                Ok(AstStep::Layout {
                    relation,
                    anchor,
                    distance,
                })
            }
        }
    }

    fn group(&mut self) -> Result<SelectorAst> {
        self.expect("(")?;
        self.spaces();
        let inner = self.selector(true)?;
        self.spaces();
        self.expect(")")?;
        Ok(inner)
    }

    fn integer<T: std::str::FromStr>(&mut self) -> Result<T> {
        let start = self.pos;
        let digits = self.take_while(|c| c.is_ascii_digit());
        digits.parse().map_err(|_| {
            self.error(
                start,
                digits.len().max(1),
                &["integer"],
                "expected a whole number".to_owned(),
            )
        })
    }

    fn number(&mut self) -> Result<f32> {
        let start = self.pos;
        let text = self.take_while(|c| c.is_ascii_digit() || c == '.');
        text.parse::<f32>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(|| {
                self.error(
                    start,
                    text.len().max(1),
                    &["number"],
                    "expected a number".to_owned(),
                )
            })
    }

    fn boolean(&mut self) -> Result<bool> {
        let start = self.pos;
        let word = self.take_while(|c| c.is_ascii_alphabetic());
        match word {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(self.error(
                start,
                word.len().max(1),
                &["true", "false"],
                "expected `true` or `false`".to_owned(),
            )),
        }
    }

    fn role(&mut self) -> Result<Role> {
        let start = self.pos;
        let name = self.take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        name.parse::<Role>().map_err(|error| {
            let hint = error
                .suggestions()
                .first()
                .map_or_else(String::new, |s| format!(". Did you mean \"{s}\"?"));
            self.error(
                start,
                name.len().max(1),
                &["role name"],
                format!("unknown role \"{name}\"{hint}"),
            )
        })
    }

    fn attributes(&mut self) -> Result<Vec<AstAttribute>> {
        let mut out = Vec::new();
        while self.eat("[") {
            let start = self.pos;
            let name = self.take_while(|c| c.is_ascii_lowercase() || c == '-');
            let has_value = self.eat("=");
            let attribute = match name {
                "name" if has_value => AstAttribute::Name(self.text()?),
                "description" if has_value => AstAttribute::Description(self.text()?),
                "level" if has_value => AstAttribute::Level(self.integer()?),
                "include-hidden" if has_value => AstAttribute::IncludeHidden(self.boolean()?),
                "include-hidden" => AstAttribute::IncludeHidden(true),
                "name" | "description" | "level" => {
                    return Err(self.error(self.pos, 1, &["="], format!("`{name}` needs a value")));
                }
                _ => {
                    let Some((state, _)) = STATE_NAMES.iter().find(|(_, n)| *n == name) else {
                        let names = attribute_names();
                        return Err(self.error(
                            start,
                            name.len().max(1),
                            &["attribute name"],
                            format!("unknown attribute \"{name}\"{}", did_you_mean(name, &names)),
                        ));
                    };
                    let value = if has_value {
                        let at = self.pos;
                        let word = self.take_while(|c| c.is_ascii_alphabetic());
                        word.parse::<StateValue>().map_err(|e| {
                            self.error(
                                at,
                                word.len().max(1),
                                &["true", "false", "mixed"],
                                e.to_string(),
                            )
                        })?
                    } else {
                        StateValue::Bool(true)
                    };
                    AstAttribute::State(*state, value)
                }
            };
            self.expect("]")?;
            out.push(attribute);
        }
        Ok(out)
    }

    fn string(&mut self) -> Result<String> {
        let start = self.pos;
        self.expect("\"")?;
        let mut out = String::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(self.error(
                    start,
                    self.pos - start,
                    &["\""],
                    "unterminated string".to_owned(),
                ));
            };
            self.pos += c.len_utf8();
            match c {
                '"' => return Ok(out),
                '\\' => out.push(self.escape()?),
                c => out.push(c),
            }
        }
    }

    fn escape(&mut self) -> Result<char> {
        let at = self.pos - 1;
        let Some(c) = self.peek() else {
            return Err(self.error(at, 1, &["escape"], "unterminated escape".to_owned()));
        };
        self.pos += c.len_utf8();
        match c {
            '"' => Ok('"'),
            '\\' => Ok('\\'),
            'n' => Ok('\n'),
            't' => Ok('\t'),
            'u' => {
                self.expect("{")?;
                let hex = self.take_while(|c| c.is_ascii_hexdigit());
                self.expect("}")?;
                u32::from_str_radix(hex, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| {
                        self.error(
                            at,
                            self.pos - at,
                            &["character"],
                            format!("`\\u{{{hex}}}` is not a character"),
                        )
                    })
            }
            other => Err(self.error(
                at,
                2,
                &["\\\"", "\\\\", "\\n", "\\t", "\\u{..}"],
                format!("unknown escape `\\{other}`"),
            )),
        }
    }

    fn text(&mut self) -> Result<AstText> {
        let mut text = AstText {
            kind: AstTextKind::Whole,
            text: String::new(),
            ignore_case: false,
            preserve_whitespace: false,
            multi_line: false,
            dot_all: false,
            verbose: false,
        };
        match self.peek() {
            Some('"') => {
                text.text = self.string()?;
                loop {
                    let at = self.pos;
                    match self.peek() {
                        Some('c') => text.kind = AstTextKind::Contains,
                        Some('i') => text.ignore_case = true,
                        Some('w') => text.preserve_whitespace = true,
                        Some('s') => {
                            return Err(self.error(
                                at,
                                1,
                                &["c", "i", "w"],
                                "the `s` flag is not needed: quoted strings are already exact"
                                    .to_owned(),
                            ));
                        }
                        Some(c) if c.is_ascii_alphanumeric() => {
                            return Err(self.error(
                                at,
                                1,
                                &["c", "i", "w"],
                                format!("unknown flag `{c}`"),
                            ));
                        }
                        _ => return Ok(text),
                    }
                    self.pos += 1;
                }
            }
            Some('/') => {
                let start = self.pos;
                self.pos += 1;
                let mut source = String::new();
                loop {
                    let Some(c) = self.peek() else {
                        return Err(self.error(
                            start,
                            self.pos - start,
                            &["/"],
                            "unterminated regex".to_owned(),
                        ));
                    };
                    self.pos += c.len_utf8();
                    match c {
                        '/' => break,
                        '\\' => {
                            let Some(next) = self.peek() else { continue };
                            self.pos += next.len_utf8();
                            if next != '/' {
                                source.push('\\');
                            }
                            source.push(next);
                        }
                        c => source.push(c),
                    }
                }
                text.kind = AstTextKind::Regex;
                text.text = source;
                loop {
                    match self.peek() {
                        Some('i') => text.ignore_case = true,
                        Some('m') => text.multi_line = true,
                        Some('s') => text.dot_all = true,
                        Some('x') => text.verbose = true,
                        Some('w') => text.preserve_whitespace = true,
                        Some(c) if c.is_ascii_alphanumeric() => {
                            return Err(self.error(
                                self.pos,
                                1,
                                &["i", "m", "s", "x", "w"],
                                format!("unknown regex flag `{c}`"),
                            ));
                        }
                        _ => break,
                    }
                    self.pos += 1;
                }
                let built = regex::RegexBuilder::new(&text.text)
                    .case_insensitive(text.ignore_case)
                    .multi_line(text.multi_line)
                    .dot_matches_new_line(text.dot_all)
                    .ignore_whitespace(text.verbose)
                    .build();
                if let Err(error) = built {
                    return Err(self.error(
                        start,
                        self.pos - start,
                        &["regex"],
                        format!("invalid regex {:?}: {error}", text.text),
                    ));
                }
                Ok(text)
            }
            _ => {
                let start = self.pos;
                let rest = self.rest();
                let end = [
                    rest.find(">>"),
                    rest.find(')'),
                    rest.find('['),
                    rest.find(']'),
                ]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or(rest.len());
                let bare = rest.get(..end).unwrap_or_default();
                let trimmed = bare.trim_end();
                self.pos += trimmed.len();
                if trimmed.trim().is_empty() {
                    return Err(self.error(
                        start,
                        1,
                        &["\"", "/", "text"],
                        "expected text".to_owned(),
                    ));
                }
                text.text = trimmed.trim().to_owned();
                Ok(text)
            }
        }
    }
}

/// Parses a selector string.
pub fn parse(input: &str) -> std::result::Result<SelectorAst, ParseError> {
    let mut parser = Parser { input, pos: 0 };
    parser.spaces();
    let ast = parser.selector(false)?;
    parser.spaces();
    if !parser.rest().is_empty() {
        return Err(parser.error(
            parser.pos,
            1,
            &[">>"],
            "unexpected text after the selector".to_owned(),
        ));
    }
    Ok(ast)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_selectors_print_back_unchanged() {
        for selector in [
            r#"role=button[name="Delete"]"#,
            r#"role=dialog[name="Delete Buy milk?"] >> role=button[name="Delete"]"#,
            r#"test-id="todo-list" >> role=listitem >> has-text="Buy milk"c >> nth=0"#,
            r#"role=textbox >> right-of=(text="Server") >> first"#,
            r#"role=treeitem[name="Roadmap"][expanded=false]"#,
            r#"text="Show completed" >> as-role=checkbox"#,
            r#"text=/^\d+ items left$/"#,
            r#"role=menuitem[name="copy"i][include-hidden]"#,
            r#"role=button >> near=(role=link),80 >> last"#,
            r#"role=list >> has=(role=button[disabled]) >> has-not=(text="x") >> visible=false"#,
            r#"id="main" >> type="iced_cube::tree" >> and=(role=tree) >> or=(label="a"ciw)"#,
            r#"role=checkbox[checked=mixed][level=2] >> has-not-text=/a\/b/imsxw"#,
            "page",
            r#"page[name="Todo"] >> role=button >> has=(page)"#,
            r#"role=button >> page >> role=textbox"#,
        ] {
            let ast = parse(selector);
            assert_eq!(ast.map(|a| a.to_string()).as_deref(), Ok(selector));
        }
    }

    #[test]
    fn loose_forms_parse_to_the_canonical_one() {
        for (loose, canonical) in [
            ("text=Sign in", r#"text="Sign in""#),
            ("role=button[name=Delete]", r#"role=button[name="Delete"]"#),
            (
                "role=button[name=Delete all][disabled] >> first",
                r#"role=button[name="Delete all"][disabled] >> first"#,
            ),
            ("role=TextInput", "role=textbox"),
            ("role=button  >>  first", "role=button >> first"),
            ("role=button[disabled=true]", "role=button[disabled]"),
            (
                r#"role=button[name="x"c][disabled]"#,
                r#"role=button[name="x"c][disabled]"#,
            ),
            (
                r#"role=button[disabled][name="x"]"#,
                r#"role=button[name="x"][disabled]"#,
            ),
            (
                "role=list >> has=( text=Go )",
                r#"role=list >> has=(text="Go")"#,
            ),
        ] {
            assert_eq!(
                parse(loose).map(|a| a.to_string()).as_deref(),
                Ok(canonical),
                "{loose}"
            );
        }
    }

    fn error_at(input: &str) -> (usize, String) {
        match parse(input) {
            Err(error) => (error.offset, error.message),
            Ok(ast) => panic!("{input} parsed as {ast}"),
        }
    }

    #[test]
    fn errors_point_at_the_problem() {
        let (offset, message) = error_at(r#"role=buton[name="Delete"]"#);
        assert_eq!(offset, 5);
        assert_eq!(message, r#"unknown role "buton". Did you mean "button"?"#);
        assert_eq!(
            error_at(r#"text="x"s"#),
            (
                8,
                "the `s` flag is not needed: quoted strings are already exact".to_owned()
            )
        );
        assert_eq!(error_at("role=button[nmae=\"x\"]").0, 12);
        assert!(
            error_at("role=button[nmae=\"x\"]")
                .1
                .contains("Did you mean \"name\"?")
        );
        assert_eq!(error_at("role=button[checked=maybe]").0, 20);
        assert_eq!(error_at("text=/(unclosed/").0, 5);
        assert_eq!(error_at("text=\"open").0, 5);
        assert_eq!(error_at("role=button >> nth=x").0, 19);
        assert_eq!(error_at("role=button role=link").0, 12);
        assert_eq!(error_at("rol=button").0, 0);
        assert_eq!(error_at("has=(role=button").0, 16);
        assert_eq!(error_at("").0, 0);
        assert_eq!(error_at("text=").0, 5);
        assert_eq!(error_at(r#"text="\q""#).0, 6);
        assert_eq!(error_at("page=x").0, 4);
        assert!(error_at("pag").1.contains("Did you mean \"page\"?"));
    }

    #[test]
    fn errors_show_a_caret() {
        let Err(error) = parse(r#"role=buton[name="Delete"]"#) else {
            panic!("parsed");
        };
        assert_eq!(
            error.to_string(),
            "unknown role \"buton\". Did you mean \"button\"?\nrole=buton[name=\"Delete\"]\n     ^^^^^"
        );
    }

    #[test]
    fn escapes_round_trip() {
        let selector = r#"text="a \"b\" \\ \n \t \u{1}""#;
        let ast = parse(selector);
        assert!(
            matches!(&ast, Ok(a) if matches!(&a.steps[0], AstStep::Scope { engine: AstEngine::Text(t), .. } if t.text == "a \"b\" \\ \n \t \u{1}"))
        );
        assert_eq!(ast.map(|a| a.to_string()).as_deref(), Ok(selector));
    }

    #[test]
    fn result_role_follows_the_last_scope_step() {
        let role_of = |s: &str| parse(s).ok().and_then(|a| a.result_role());
        assert_eq!(role_of("role=button"), Some(Role::Button));
        assert_eq!(role_of("role=list >> text=x"), None);
        assert_eq!(
            role_of("text=x >> as-role=checkbox >> first"),
            Some(Role::CheckBox)
        );
        assert_eq!(
            role_of("role=dialog >> has=(role=button)"),
            Some(Role::Dialog)
        );
        assert_eq!(role_of("page"), Some(Role::Window));
        assert_eq!(role_of("page >> text=x"), None);
    }
}
