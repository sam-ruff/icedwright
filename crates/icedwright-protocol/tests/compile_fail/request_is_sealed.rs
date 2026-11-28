use icedwright_protocol::{Done, Request};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Teleport;

impl Request for Teleport {
    type Response = Done;
    const METHOD: &'static str = "teleport";
}

fn main() {}
