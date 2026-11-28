// Coverage needs the variant list `#[derive(Messages)]` generates.

#[derive(Debug, Clone)]
enum Message {
    Tick,
}

fn check(harness: &icedwright::Harness<impl icedwright::TestProgram<Message = Message>>) {
    let _ = harness.coverage();
    let _ = Message::Tick;
}

fn main() {}
