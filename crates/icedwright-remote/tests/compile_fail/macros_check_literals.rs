// Only icedwright-remote's own macros are named, which also proves their `$crate` paths
// resolve in a crate that depends on it alone.

fn main() {
    let _ = icedwright_remote::chord!(Ctrl + Nope);
    let _ = icedwright_remote::sel!("role=buton");
}
