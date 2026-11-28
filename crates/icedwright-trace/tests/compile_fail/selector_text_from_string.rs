use icedwright_trace::SelectorText;

fn main() {
    let _ = SelectorText("role=button".to_owned());
    let _: SelectorText = String::from("role=button").into();
}
