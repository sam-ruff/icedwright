// `Rule` is non-exhaustive, so code outside the crate keeps a wildcard arm and a new rule is
// not a breaking change.
use icedwright_audit::Rule;

fn name(rule: Rule) -> &'static str {
    match rule {
        Rule::UnlabelledControl => "unlabelled",
        Rule::UnannotatedControl => "unannotated",
        Rule::PlaceholderOnlyLabel => "placeholder",
        Rule::TextContrast => "text",
        Rule::ControlContrast => "control",
        Rule::ContrastIndeterminate => "indeterminate",
        Rule::KeyboardReachable => "reachable",
        Rule::TabMovesFocus => "tab",
        Rule::FocusOrder => "order",
        Rule::FocusVisible => "visible",
        Rule::FocusNotObscured => "obscured",
        Rule::TargetSize => "size",
        Rule::DuplicateName => "duplicate",
    }
}

fn main() {
    let _ = name(Rule::TargetSize);
}
