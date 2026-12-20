//! Independent Free Play command-transition benchmark using public national APIs.
#[path = "support/command_ux_v11.rs"]
mod workload;

fn main() {
    let game = workload::load();
    let output = std::env::args().nth(1).expect("provide output JSON path");
    let repeats = std::env::args()
        .nth(2)
        .map(|arg| arg.parse::<usize>().unwrap())
        .unwrap_or(3);
    let results = workload::run(&game, repeats);
    std::fs::write(output, serde_json::to_vec_pretty(&results).unwrap()).unwrap();
}
