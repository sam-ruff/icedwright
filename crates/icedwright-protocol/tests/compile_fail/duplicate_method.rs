use icedwright_protocol::__private::methods_unique;

const METHODS: &[&str] = &["hello", "snapshot", "hello"];

const _: () = assert!(methods_unique(METHODS), "two requests share a METHOD");

fn main() {}
