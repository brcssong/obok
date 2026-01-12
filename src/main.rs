mod engine;

use mimalloc::MiMalloc;
use std::thread;
use core_affinity;
use crate::engine::core_engine::{run_benchmark, run_correctness_test, run_stress_test};

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

fn main() {
    let core_ids = core_affinity::get_core_ids().unwrap_or_else(|| {
        eprintln!("WARNING: Core IDs could not be fetched successfully");
        Vec::new()
    });

    let core_to_pin = 1;

    if !(core_ids.is_empty()) {
        let handle = thread::spawn(move || {
            let res = core_affinity::set_for_current(core_ids[core_to_pin]);

            if res {
                println!("Engine pinned!");
            } else {
                eprintln!("Failed to successfully pin engine.");
            }

            println!("Starting up engine with sample records...");

            run_correctness_test();

            run_benchmark();

            run_stress_test();
        });
        handle.join().unwrap();
    }
}
