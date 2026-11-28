// The wrappers as icedwright defines them, so the case needs no icedwright dependency.
mod __private {
    pub use icedwright_locator::__private as locator;
    pub use icedwright_macros::{chord_impl, keystroke_impl, sel_impl};
    pub use icedwright_types as types;
}

macro_rules! sel {
    ($selector:literal) => {
        $crate::__private::sel_impl!($crate, $selector)
    };
}

macro_rules! chord {
    ($($chord:tt)*) => {
        $crate::__private::chord_impl!($crate, $($chord)*)
    };
}

macro_rules! keystroke {
    ($($key:tt)*) => {
        $crate::__private::keystroke_impl!($crate, $($key)*)
    };
}

use icedwright_locator::{AnyRole, Locator, Scope, role};
use icedwright_types::input::{Chord, Keystroke, NamedKey};

fn same<R: icedwright_locator::RoleKind>(built: Locator<R>, text: &str) {
    let parsed: Locator = text.parse().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(built.any_role(), parsed, "{text}");
}

fn main() {
    let delete: Locator<role::Button> = sel!(
        r#"test-id="todo-list" >> role=listitem[name="Buy milk"] >> role=button[name="Delete"]"#
    );
    same(
        delete,
        r#"test-id="todo-list" >> role=listitem[name="Buy milk"] >> role=button[name="Delete"]"#,
    );
    let toggle: Locator<role::CheckBox> = sel!(r#"text="Show completed" >> as-role=checkbox"#);
    same(toggle, r#"text="Show completed" >> as-role=checkbox"#);
    let any: Locator<AnyRole> = sel!(r#"role=list >> text=/milk$/i >> nth=0"#);
    same(any, r#"role=list >> text=/milk$/i >> nth=0"#);
    same(
        sel!(r#"role=button[checked=mixed][level=2] >> near=(role=link),80 >> has=(text="x")"#),
        r#"role=button[checked=mixed][level=2] >> near=(role=link),80 >> has=(text="x")"#,
    );

    const SAVE: Chord = chord!(ControlOrMeta + S);
    assert_eq!(SAVE, "ControlOrMeta+S".parse::<Chord>().unwrap());
    assert_eq!(chord!(Ctrl + Shift + K), "Control+Shift+K".parse::<Chord>().unwrap());
    assert_eq!(chord!(Shift + "é"), "Shift+\"é\"".parse::<Chord>().unwrap());
    assert_eq!(chord!(Ctrl + Plus), "Control+Plus".parse::<Chord>().unwrap());
    assert_eq!(chord!(Code(KeyK)), "Code(KeyK)".parse::<Chord>().unwrap());
    assert_eq!(chord!(Key(Shift)), "Key(Shift)".parse::<Chord>().unwrap());
    assert_eq!(keystroke!(Escape), Keystroke::Named(NamedKey::Escape));
    assert_eq!(keystroke!(1), Keystroke::Character('1'));
}
