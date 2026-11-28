// The wrappers as icedwright defines them, so the case needs no icedwright dependency.
mod __private {
    pub use icedwright_locator::__private as locator;
    pub use icedwright_macros::sel_impl;
}

macro_rules! sel {
    ($selector:literal) => {
        $crate::__private::sel_impl!($crate, $selector)
    };
}

use icedwright_locator::{Locator, role};

fn main() {
    let _: Locator<role::Button> = sel!("role=checkbox");
}
