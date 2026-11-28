//! Runs the app with a ticker thread that sends one tick per line read from standard input.

use std::io::BufRead;
use std::sync::mpsc;

use iced::futures::channel::mpsc::unbounded;

fn main() -> iced::Result {
    let (ticks, receiver) = unbounded();
    std::thread::spawn(move || {
        let lines = std::io::stdin().lock().lines();
        for (value, _) in (1..).zip(lines.map_while(Result::ok)) {
            if ticks.unbounded_send(value).is_err() {
                break;
            }
        }
    });
    let (_keep_gate_open, gate) = mpsc::channel();
    leaky::program(leaky::Feeds {
        ticks: receiver,
        gate,
    })
    .run()
}
