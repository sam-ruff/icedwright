//! `icedwright-mcp`: an MCP server over stdio that drives running iced apps through
//! `icedwright-remote`, in the style of Playwright MCP. An agent takes a snapshot, reads
//! element refs from it, and acts on refs.
//!
//! ```text
//! icedwright-mcp --allow target/debug/my-app
//! ```

mod codegen;
mod render;
mod rpc;
mod server;
mod tools;
mod validate;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use icedwright_remote::{RemoteConfig, RemoteHub};

/// The programs `app_launch` may start, from `--allow <path>` arguments.
fn allowlist(args: impl Iterator<Item = String>) -> Result<Vec<PathBuf>, String> {
    let mut allow = Vec::new();
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--allow" => {
                let path = args
                    .next()
                    .ok_or_else(|| "--allow needs a program path after it".to_owned())?;
                allow.push(PathBuf::from(path));
            }
            other => return Err(format!("unknown argument {other:?}; use --allow <path>")),
        }
    }
    Ok(allow)
}

fn main() -> ExitCode {
    let allow = match allowlist(std::env::args().skip(1)) {
        Ok(allow) => allow,
        Err(message) => {
            eprintln!("icedwright-mcp: {message}");
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("icedwright-mcp: the runtime did not start: {error}");
            return ExitCode::FAILURE;
        }
    };
    let server = server::Server::new(Arc::new(RemoteHub::new(RemoteConfig::from_env())), allow);
    let io = rpc::Stdio::new();
    match runtime.block_on(rpc::serve(&io, &server)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("icedwright-mcp: stdio failed: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_allowlist_comes_from_allow_flags() {
        let args = ["--allow", "a", "--allow", "b"].map(str::to_owned);
        assert_eq!(
            allowlist(args.into_iter()),
            Ok(vec![PathBuf::from("a"), PathBuf::from("b")])
        );
        assert!(allowlist(["--allow".to_owned()].into_iter()).is_err());
        assert!(allowlist(["--nope".to_owned()].into_iter()).is_err());
    }
}
