// The wrappers as icedwright defines them, so the case needs no icedwright dependency.
#[allow(unused_imports)]
mod __private {
    pub use icedwright_locator::__private as locator;
    pub use icedwright_macros::sel_impl;
}

macro_rules! sel {
    ($selector:literal) => {
        $crate::__private::sel_impl!($crate, $selector)
    };
}

fn main() {
    let _ = sel!("role=buton[name=\"Save\"]");
}
