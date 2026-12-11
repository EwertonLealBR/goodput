pub mod auth;
pub mod billing;
pub mod chat;
pub mod estimate;
pub mod guards;
pub mod keys;
pub mod outcomes;
pub mod receipts;
pub mod runs;
pub mod workloads;

use std::io::Read;

/// Read all of stdin, trimmed.
pub fn read_stdin() -> anyhow::Result<String> {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s)?;
    Ok(s.trim().to_string())
}
