use icedwright_protocol::{Request, Snapshot, Welcome};

fn read<R: Request>(_: R, response: R::Response) -> R::Response {
    response
}

fn main() {
    let welcome = Welcome {
        protocol: (1, 0),
        app: String::new(),
        pid: 0,
        iced: String::new(),
        semantics: true,
        windows: Vec::new(),
    };
    let _ = read(Snapshot::default(), welcome);
}
