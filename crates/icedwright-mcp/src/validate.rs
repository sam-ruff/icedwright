//! The one boundary where untyped JSON becomes typed calls. Past [`validate`], everything is
//! the typed client API.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use iced_core::mouse::Button;
use icedwright_check::{Assertion, ValueMatch};
use icedwright_locator::{Locator, Scope, TextMatch, get_by_role_dyn, get_by_text, selector};
use icedwright_remote::{AppId, LaunchSpec, RemoteAction, Target, TreeSnapshot};
use icedwright_semantics::Node;
use icedwright_types::role::Capabilities;
use icedwright_types::{Checked, Chord, ModifierSet, Role};
use serde_json::Value;

use crate::tools::{self, ButtonArg, Style, ToolError};

/// A snapshot an agent was shown, numbered per app.
#[derive(Debug, Clone)]
pub struct Shown {
    pub number: u32,
    pub snapshot: TreeSnapshot,
}

/// One recorded step, for `generate_test`.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// A call on a located element, such as `.click()`, and the agent's description of it.
    On {
        locator: Locator,
        call: String,
        element: String,
    },
    /// A key chord, as the agent wrote it.
    Press(String),
    /// An assertion.
    Expect {
        locator: Locator,
        negated: bool,
        matcher: String,
    },
}

/// What the server remembers about one app.
#[derive(Debug, Clone, Default)]
pub struct AppSession {
    pub program: Option<String>,
    pub shown: Option<Shown>,
    pub snapshots: u32,
    pub steps: Vec<Step>,
}

/// Every app the server drives.
#[derive(Debug, Clone, Default)]
pub struct Sessions {
    pub apps: BTreeMap<AppId, AppSession>,
    pub latest: Option<AppId>,
}

/// A validated tool call.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolCall {
    Launch(LaunchSpec),
    AttachSocket(PathBuf),
    AttachApp(String),
    Close(AppId),
    Snapshot {
        app: AppId,
        window: Option<u32>,
    },
    Act {
        app: AppId,
        target: Target,
        action: RemoteAction,
        step: Step,
        submit: bool,
    },
    Press {
        app: AppId,
        chord: Chord,
        step: Step,
    },
    Screenshot {
        app: AppId,
        target: Option<Target>,
    },
    Expect {
        app: AppId,
        locator: Locator,
        assertion: Assertion,
        negated: bool,
        timeout: Option<Duration>,
        step: Step,
        snapshot: bool,
    },
    Generate {
        app: AppId,
        style: Style,
    },
}

fn app(tool: &str, given: Option<u32>, sessions: &Sessions) -> Result<AppId, ToolError> {
    if let Some(id) = given {
        let id = AppId(id);
        if sessions.apps.contains_key(&id) {
            return Ok(id);
        }
        return Err(ToolError::new(
            tool,
            "app",
            format!("there is no app {}", id.0),
        ));
    }
    sessions.latest.ok_or_else(|| {
        ToolError::new(
            tool,
            "app",
            "no app is open; call app_launch or app_attach first",
        )
    })
}

fn session<'s>(tool: &str, id: AppId, sessions: &'s Sessions) -> Result<&'s AppSession, ToolError> {
    sessions
        .apps
        .get(&id)
        .ok_or_else(|| ToolError::new(tool, "app", format!("there is no app {}", id.0)))
}

/// The node an element ref names in the snapshot the agent last saw.
fn element<'s>(
    tool: &str,
    argument: &str,
    reference: &str,
    session: &'s AppSession,
) -> Result<(Target, &'s Node), ToolError> {
    let Some(shown) = &session.shown else {
        return Err(ToolError::new(
            tool,
            argument,
            "no snapshot has been taken; call snapshot first",
        ));
    };
    let tree = &shown.snapshot.tree;
    let refs: Vec<usize> = tree
        .iter()
        .filter(|node| node.role.is_interactive())
        .map(|node| node.id.index())
        .collect();
    let node = reference
        .strip_prefix('e')
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|index| refs.contains(index))
        .and_then(|index| tree.iter().nth(index));
    let Some(node) = node else {
        let range = match (refs.first(), refs.last()) {
            (Some(first), Some(last)) => format!("it has e{first} to e{last}"),
            _ => "it has no elements".to_owned(),
        };
        return Err(ToolError::new(
            tool,
            argument,
            format!(
                "no element {reference} in snapshot {} ({range}); take a new snapshot",
                shown.number
            ),
        ));
    };
    let target = Target::Node {
        path: node.path.clone(),
        generation: shown.snapshot.generation,
    };
    Ok((target, node))
}

/// The locator a generated test uses for a node: its role and exact name.
pub fn locator_for(node: &Node) -> Locator {
    let by_role = get_by_role_dyn(node.role);
    match &node.name {
        Some(name) if !name.is_empty() => by_role.name(name.as_str()),
        _ => by_role,
    }
}

fn chord(tool: &str, argument: &str, text: &str) -> Result<Chord, ToolError> {
    text.parse::<Chord>().map_err(|error| {
        ToolError::new(
            tool,
            argument,
            format!("expected a chord such as `Control+S`, got {text:?}: {error}"),
        )
    })
}

fn modifiers(tool: &str, names: &[String]) -> Result<ModifierSet, ToolError> {
    let mut held = ModifierSet::NONE;
    for (i, name) in names.iter().enumerate() {
        let parsed = format!("{name}+a").parse::<Chord>().map_err(|_| {
            ToolError::new(
                tool,
                &format!("modifiers[{i}]"),
                format!("expected a modifier such as `Control` or `Shift`, got {name:?}"),
            )
        })?;
        held = held | parsed.modifiers();
    }
    Ok(held)
}

fn text_value(tool: &str, value: Option<&Value>) -> Result<TextMatch, ToolError> {
    match value {
        Some(Value::String(text)) => Ok(TextMatch::from(text.as_str())),
        other => Err(ToolError::new(
            tool,
            "value",
            format!("expected a string, got {}", shown_json(other)),
        )),
    }
}

fn number_value(tool: &str, value: Option<&Value>) -> Result<u64, ToolError> {
    value.and_then(Value::as_u64).ok_or_else(|| {
        ToolError::new(
            tool,
            "value",
            format!("expected a whole number, got {}", shown_json(value)),
        )
    })
}

fn shown_json(value: Option<&Value>) -> String {
    value.map_or_else(|| "nothing".to_owned(), ToString::to_string)
}

/// A matcher name and its value as an assertion, the capability its subject needs, and the
/// call a generated test writes.
fn assertion(
    tool: &str,
    name: &str,
    value: Option<&Value>,
) -> Result<(Assertion, Option<Capabilities>, String), ToolError> {
    let plain = |assertion| Ok((assertion, None, format!("{name}()")));
    let gated = |assertion, capability| Ok((assertion, Some(capability), format!("{name}()")));
    match name {
        "to_be_attached" => plain(Assertion::Attached),
        "to_be_visible" => plain(Assertion::Visible),
        "to_be_hidden" => plain(Assertion::Hidden),
        "to_be_enabled" => plain(Assertion::Enabled),
        "to_be_disabled" => plain(Assertion::Disabled),
        "to_be_focused" => plain(Assertion::Focused),
        "to_be_in_viewport" => plain(Assertion::InViewport(None)),
        "to_be_checked" => gated(Assertion::Checked(Checked::True), Capabilities::CHECKABLE),
        "to_be_expanded" => gated(Assertion::Expanded, Capabilities::EXPANDABLE),
        "to_be_selected" => gated(Assertion::Selected, Capabilities::SELECTABLE_ITEM),
        "to_be_pressed" => gated(Assertion::Pressed, Capabilities::PRESSABLE),
        "to_be_editable" => gated(Assertion::Editable, Capabilities::EDITABLE),
        "to_have_text" | "to_contain_text" | "to_have_accessible_name" => {
            let text = text_value(tool, value)?;
            let call = format!("{name}({:?})", text_literal(value));
            let assertion = match name {
                "to_have_text" => Assertion::Text(text),
                "to_contain_text" => Assertion::ContainText(text),
                _ => Assertion::AccessibleName(text),
            };
            Ok((assertion, None, call))
        }
        "to_have_count" => {
            let count = number_value(tool, value)?;
            let count = usize::try_from(count).unwrap_or(usize::MAX);
            Ok((Assertion::Count(count), None, format!("{name}({count})")))
        }
        "to_have_level" => {
            let level = number_value(tool, value)?;
            let level = u16::try_from(level)
                .map_err(|_| ToolError::new(tool, "value", "a level fits in 16 bits"))?;
            Ok((
                Assertion::Level(level),
                Some(Capabilities::LEVELED),
                format!("{name}({level})"),
            ))
        }
        "to_have_value" => {
            let (matcher, call) = match value {
                Some(Value::String(text)) => {
                    (ValueMatch::from(text.as_str()), format!("{name}({text:?})"))
                }
                Some(Value::Number(n)) => {
                    let n = n.as_f64().unwrap_or(f64::NAN);
                    (ValueMatch::from(n), format!("{name}({n:?})"))
                }
                other => {
                    return Err(ToolError::new(
                        tool,
                        "value",
                        format!("expected a string or a number, got {}", shown_json(other)),
                    ));
                }
            };
            Ok((
                Assertion::Value(matcher),
                Some(Capabilities::HAS_VALUE),
                call,
            ))
        }
        other => Err(ToolError::new(
            tool,
            "assertion",
            format!("expected a matcher such as to_be_visible or to_have_text, got {other:?}"),
        )),
    }
}

fn text_literal(value: Option<&Value>) -> String {
    value.and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn check_role(
    tool: &str,
    argument: &str,
    role: Option<Role>,
    capability: Option<Capabilities>,
    matcher: &str,
) -> Result<(), ToolError> {
    let Some(capability) = capability else {
        return Ok(());
    };
    match role {
        Some(role) if role.capabilities().contains(capability) => Ok(()),
        Some(role) => Err(ToolError::new(
            tool,
            argument,
            format!("{matcher} needs a role that has that state, and this is a {role}"),
        )),
        None => Err(ToolError::new(
            tool,
            argument,
            format!("{matcher} needs a locator that ends in a role= step"),
        )),
    }
}

fn parse_locator(tool: &str, text: &str) -> Result<(Locator, Option<Role>), ToolError> {
    let locator = text
        .parse::<Locator>()
        .map_err(|error| ToolError::new(tool, "locator", format!("not a selector: {error}")))?;
    let role = selector::parse(text).ok().and_then(|ast| ast.result_role());
    Ok((locator, role))
}

fn timeout(ms: Option<u64>) -> Option<Duration> {
    ms.map(Duration::from_millis)
}

fn allowed(command: &str, allow: &[PathBuf]) -> bool {
    let canonical =
        |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let wanted = canonical(Path::new(command));
    allow.iter().any(|entry| canonical(entry) == wanted)
}

/// Turns a tool name and its JSON arguments into a typed call, or the argument at fault.
pub fn validate(
    name: &str,
    arguments: Value,
    sessions: &Sessions,
    allow: &[PathBuf],
) -> Result<ToolCall, ToolError> {
    match name {
        "app_launch" => {
            let args: tools::AppLaunch = tools::parse(name, arguments)?;
            if !allowed(&args.command, allow) {
                let listed: Vec<String> = allow.iter().map(|p| p.display().to_string()).collect();
                return Err(ToolError::new(
                    name,
                    "command",
                    format!(
                        "{:?} is not on the allowlist ({}); start the server with --allow for it",
                        args.command,
                        if listed.is_empty() {
                            "empty".to_owned()
                        } else {
                            listed.join(", ")
                        }
                    ),
                ));
            }
            Ok(ToolCall::Launch(LaunchSpec {
                program: PathBuf::from(args.command),
                args: args.args,
                env: args.env.into_iter().collect(),
            }))
        }
        "app_attach" => {
            let args: tools::AppAttach = tools::parse(name, arguments)?;
            match (args.socket, args.app) {
                (Some(socket), None) => Ok(ToolCall::AttachSocket(PathBuf::from(socket))),
                (None, Some(app)) => Ok(ToolCall::AttachApp(app)),
                _ => Err(ToolError::new(
                    name,
                    "",
                    "give exactly one of `socket` and `app`",
                )),
            }
        }
        "app_close" => {
            let args: tools::AppClose = tools::parse(name, arguments)?;
            Ok(ToolCall::Close(app(name, args.app, sessions)?))
        }
        "snapshot" => {
            let args: tools::SnapshotArgs = tools::parse(name, arguments)?;
            Ok(ToolCall::Snapshot {
                app: app(name, args.app, sessions)?,
                window: args.window,
            })
        }
        "click" => {
            let args: tools::Click = tools::parse(name, arguments)?;
            let id = app(name, args.app, sessions)?;
            let (target, node) =
                element(name, "ref", &args.reference, session(name, id, sessions)?)?;
            let button = match args.button.unwrap_or(ButtonArg::Left) {
                ButtonArg::Left => Button::Left,
                ButtonArg::Right => Button::Right,
                ButtonArg::Middle => Button::Middle,
            };
            let modifiers = modifiers(name, &args.modifiers)?;
            let call = if button == Button::Right {
                ".right_click()"
            } else {
                ".click()"
            };
            Ok(ToolCall::Act {
                app: id,
                target,
                action: RemoteAction::Click { button, modifiers },
                step: Step::On {
                    locator: locator_for(node),
                    call: call.to_owned(),
                    element: args.element,
                },
                submit: false,
            })
        }
        "fill" => {
            let args: tools::Fill = tools::parse(name, arguments)?;
            let id = app(name, args.app, sessions)?;
            let (target, node) =
                element(name, "ref", &args.reference, session(name, id, sessions)?)?;
            if !node.role.capabilities().contains(Capabilities::EDITABLE) {
                return Err(ToolError::new(
                    name,
                    "ref",
                    format!("{} is a {}, which takes no text", args.reference, node.role),
                ));
            }
            Ok(ToolCall::Act {
                app: id,
                target,
                step: Step::On {
                    locator: locator_for(node),
                    call: format!(".fill({:?})", args.text),
                    element: args.element,
                },
                action: RemoteAction::Fill(args.text),
                submit: args.submit,
            })
        }
        "hover" => {
            let args: tools::Hover = tools::parse(name, arguments)?;
            let id = app(name, args.app, sessions)?;
            let (target, node) =
                element(name, "ref", &args.reference, session(name, id, sessions)?)?;
            Ok(ToolCall::Act {
                app: id,
                target,
                action: RemoteAction::Hover,
                step: Step::On {
                    locator: locator_for(node),
                    call: ".hover()".to_owned(),
                    element: args.element,
                },
                submit: false,
            })
        }
        "drag" => {
            let args: tools::Drag = tools::parse(name, arguments)?;
            let id = app(name, args.app, sessions)?;
            let session = session(name, id, sessions)?;
            let (target, node) = element(name, "ref", &args.reference, session)?;
            let (_, onto) = element(name, "target_ref", &args.target_ref, session)?;
            let onto = locator_for(onto);
            Ok(ToolCall::Act {
                app: id,
                target,
                step: Step::On {
                    locator: locator_for(node),
                    call: format!(".drag_to({})", onto.to_rust_string("")),
                    element: args.element,
                },
                action: RemoteAction::DragTo(onto),
                submit: false,
            })
        }
        "press" => {
            let args: tools::Press = tools::parse(name, arguments)?;
            let id = app(name, args.app, sessions)?;
            Ok(ToolCall::Press {
                app: id,
                chord: chord(name, "key", &args.key)?,
                step: Step::Press(args.key),
            })
        }
        "screenshot" => {
            let args: tools::ScreenshotArgs = tools::parse(name, arguments)?;
            let id = app(name, args.app, sessions)?;
            let target = match &args.reference {
                Some(reference) => {
                    Some(element(name, "ref", reference, session(name, id, sessions)?)?.0)
                }
                None => None,
            };
            Ok(ToolCall::Screenshot { app: id, target })
        }
        "expect" => {
            let args: tools::Expect = tools::parse(name, arguments)?;
            let id = app(name, args.app, sessions)?;
            let (assertion, capability, matcher) =
                assertion(name, &args.assertion, args.value.as_ref())?;
            let locator = match (&args.locator, &args.reference) {
                (Some(text), None) => {
                    let (locator, role) = parse_locator(name, text)?;
                    check_role(name, "locator", role, capability, &args.assertion)?;
                    locator
                }
                (None, Some(reference)) => {
                    let (_, node) = element(name, "ref", reference, session(name, id, sessions)?)?;
                    check_role(name, "ref", Some(node.role), capability, &args.assertion)?;
                    if node.name.as_deref().is_none_or(str::is_empty) {
                        return Err(ToolError::new(
                            name,
                            "ref",
                            format!("{reference} has no name to find it by again; use `locator`"),
                        ));
                    }
                    locator_for(node)
                }
                _ => {
                    return Err(ToolError::new(
                        name,
                        "",
                        "give exactly one of `locator` and `ref`",
                    ));
                }
            };
            Ok(ToolCall::Expect {
                app: id,
                step: Step::Expect {
                    locator: locator.clone(),
                    negated: args.not,
                    matcher,
                },
                locator,
                assertion,
                negated: args.not,
                timeout: timeout(args.timeout_ms),
                snapshot: false,
            })
        }
        "wait_for" => {
            let args: tools::WaitFor = tools::parse(name, arguments)?;
            let id = app(name, args.app, sessions)?;
            let (locator, assertion, negated, matcher) = match (
                args.text,
                args.text_gone,
                args.locator,
            ) {
                (Some(text), None, None) => (
                    get_by_text(text.as_str()),
                    Assertion::Visible,
                    false,
                    "to_be_visible",
                ),
                (None, Some(text), None) => (
                    get_by_text(text.as_str()),
                    Assertion::Hidden,
                    false,
                    "to_be_hidden",
                ),
                (None, None, Some(text)) => {
                    let (locator, _) = parse_locator(name, &text)?;
                    let state = args.state.as_deref().unwrap_or("visible");
                    let (assertion, negated, matcher) = match state {
                        "visible" => (Assertion::Visible, false, "to_be_visible"),
                        "hidden" => (Assertion::Hidden, false, "to_be_hidden"),
                        "attached" => (Assertion::Attached, false, "to_be_attached"),
                        "detached" => (Assertion::Attached, true, "to_be_attached"),
                        other => {
                            return Err(ToolError::new(
                                name,
                                "state",
                                format!(
                                    "expected visible, hidden, attached or detached, got {other:?}"
                                ),
                            ));
                        }
                    };
                    (locator, assertion, negated, matcher)
                }
                _ => {
                    return Err(ToolError::new(
                        name,
                        "",
                        "give exactly one of `text`, `text_gone` and `locator`",
                    ));
                }
            };
            Ok(ToolCall::Expect {
                app: id,
                step: Step::Expect {
                    locator: locator.clone(),
                    negated,
                    matcher: format!("{matcher}()"),
                },
                locator,
                assertion,
                negated,
                timeout: timeout(args.timeout_ms),
                snapshot: true,
            })
        }
        "generate_test" => {
            let args: tools::GenerateTest = tools::parse(name, arguments)?;
            Ok(ToolCall::Generate {
                app: app(name, args.app, sessions)?,
                style: args.style,
            })
        }
        other => Err(ToolError::new(other, "", "there is no such tool")),
    }
}
