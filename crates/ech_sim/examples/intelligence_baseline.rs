//! Copy this file and support/intelligence_workloads.rs onto the pre-intelligence
//! revision to measure identical headless workloads, with no new API required.
#[path = "support/intelligence_workloads.rs"]
mod workloads;

#[derive(Default)]
struct Manual;

impl workloads::Probe for Manual {}

fn main() -> Result<(), String> {
    workloads::run::<Manual>("manual")
}
