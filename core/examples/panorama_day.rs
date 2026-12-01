//! The Panorama from a body of the duck-os saved in a file, as the shell builds it:
//! `cargo run -p argos-core --example panorama_day -- <jobs.json> <offset seconds> [<rail.json>]`,
//! the rail as the window sends it. `ARGOS_ONLY=1`: the lens with the duck-os down.
//! For a capture of the lens with a real day (plan 2026-11-25), which stays out of the repository.

use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let read = |i: usize| std::fs::read_to_string(&args[i]).unwrap_or_default();
    let offset = args.get(1).and_then(|o| o.parse().ok()).unwrap_or(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let rail: argos_core::panorama::Rail = args
        .get(2)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let j = read(0);
    let day = if std::env::var("ARGOS_ONLY").is_ok_and(|v| v == "1") {
        argos_core::panorama::argos_only(now, offset, &rail)
    } else {
        argos_core::panorama::build(now, offset, Ok(&j), &rail)
    };
    println!("{}", serde_json::to_string(&day).unwrap_or_default());
}
