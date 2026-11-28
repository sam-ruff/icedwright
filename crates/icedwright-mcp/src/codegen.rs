//! `generate_test`: the session so far as Rust.

use crate::tools::Style;
use crate::validate::Step;

fn chord_tokens(chord: &str) -> String {
    chord
        .split('+')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" + ")
}

fn line(step: &Step, receiver: &str) -> String {
    match step {
        Step::On {
            locator,
            call,
            element,
        } => {
            let comment = element.replace('\n', " ");
            format!(
                "// {comment}\n    let _ = {}{call}?;",
                locator.to_rust_string(receiver)
            )
        }
        Step::Press(chord) => format!(
            "let _ = {receiver}.keyboard().press(chord!({}))?;",
            chord_tokens(chord)
        ),
        Step::Expect {
            locator,
            negated,
            matcher,
        } => {
            let not = if *negated { ".not()" } else { "" };
            format!(
                "expect({}){not}.{matcher}?;",
                locator.to_rust_string(receiver)
            )
        }
    }
}

/// The steps as a test of `style`.
pub fn generate(style: Style, program: Option<&str>, steps: &[Step]) -> String {
    let receiver = match style {
        Style::Remote => "app",
        Style::Harness => "ui",
    };
    let body: Vec<String> = steps
        .iter()
        .map(|step| format!("    {}", line(step, receiver)))
        .collect();
    let body = body.join("\n");
    match style {
        Style::Remote => {
            let program = program.unwrap_or("path/to/app");
            format!(
                "use std::ops::Not as _;\n\nuse icedwright_remote::prelude::*;\n\n#[test]\n\
                 #[ignore = \"display: starts the real binary\"]\nfn recorded_session() -> Result {{\n    \
                 let mut app = RemoteApp::launch(std::process::Command::new({program:?}), RemoteConfig::default())?;\n\
                 {body}\n    let _ = app.close()?;\n    Ok(())\n}}\n"
            )
        }
        Style::Harness => format!(
            "use icedwright::prelude::*;\n\nfn recorded_session<P: TestProgram>(ui: &mut Harness<P>) -> Result {{\n\
             {body}\n    Ok(())\n}}\n"
        ),
    }
}

#[cfg(test)]
mod tests {
    use icedwright_locator::{Scope, get_by_role_dyn};
    use icedwright_types::Role;

    use super::*;

    #[test]
    fn a_session_becomes_a_remote_test() {
        let steps = vec![
            Step::On {
                locator: get_by_role_dyn(Role::TextBox).name("New item"),
                call: ".fill(\"Milk\")".to_owned(),
                element: "the new item box".to_owned(),
            },
            Step::Press("Enter".to_owned()),
            Step::Expect {
                locator: get_by_role_dyn(Role::ListItem).name("Milk"),
                negated: false,
                matcher: "to_be_visible()".to_owned(),
            },
        ];
        let code = generate(Style::Remote, Some("target/debug/remote-demo"), &steps);
        assert!(
            code.contains(
                "let _ = app.get_by_role(role::TextBox).name(\"New item\").fill(\"Milk\")?;"
            ),
            "{code}"
        );
        assert!(
            code.contains("app.keyboard().press(chord!(Enter))?;"),
            "{code}"
        );
        assert!(
            code.contains(
                "expect(app.get_by_role(role::ListItem).name(\"Milk\")).to_be_visible()?;"
            ),
            "{code}"
        );
        assert!(
            code.contains("Command::new(\"target/debug/remote-demo\")"),
            "{code}"
        );
    }

    #[test]
    fn chords_split_into_macro_tokens() {
        assert_eq!(chord_tokens("Control+Shift+K"), "Control + Shift + K");
    }
}
