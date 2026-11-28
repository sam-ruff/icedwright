//! `sel!`, `chord!` and `keystroke!`: declarative wrappers that pass this crate's `$crate` to
//! the procedural macros in `icedwright-macros`, so the expansion names only paths under
//! `$crate::__private` and resolves in a crate that depends on `icedwright-remote` alone.

/// A [`Locator`](icedwright_locator::Locator) from a selector string checked at compile time.
///
/// A syntax error, an unknown role or attribute, or an invalid regex fails the build with the
/// parser's message. The locator is typed by the last `role=` step, or an `as-role=` after it,
/// and is `Locator<AnyRole>` otherwise.
#[macro_export]
macro_rules! sel {
    ($selector:literal) => {
        $crate::__private::sel_impl!($crate, $selector)
    };
}

/// A [`Chord`](icedwright_types::Chord) checked at compile time, such as
/// `chord!(Ctrl + Shift + K)` or `chord!(Enter)`.
#[macro_export]
macro_rules! chord {
    ($($chord:tt)*) => {
        $crate::__private::chord_impl!($crate, $($chord)*)
    };
}

/// A single [`Keystroke`](icedwright_types::Keystroke) checked at compile time.
#[macro_export]
macro_rules! keystroke {
    ($($key:tt)*) => {
        $crate::__private::keystroke_impl!($crate, $($key)*)
    };
}

/// What the macros above expand to. Not a stable API.
#[doc(hidden)]
pub mod __private {
    pub use icedwright_locator::__private as locator;
    pub use icedwright_macros::{chord_impl, keystroke_impl, sel_impl};
    pub use icedwright_types as types;
}
