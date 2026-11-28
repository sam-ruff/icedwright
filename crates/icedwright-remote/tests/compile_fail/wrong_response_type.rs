use icedwright_protocol::{Snapshot, Welcome};
use icedwright_remote::{Connection, ConnectionExt, Result};

async fn uses(connection: &dyn Connection) -> Result {
    let _: Welcome = connection.call(Snapshot::default()).await?;
    Ok(())
}

fn main() {}
