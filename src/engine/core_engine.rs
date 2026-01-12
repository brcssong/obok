use crate::engine::structs::{Engine, FilledOrder};

pub struct FrontFacingOrder {
    user_id: u64,
    order_id: u64,
    price: u64,
    qty: u32,
    is_bid: bool,
    is_cancel: bool, /* If this field is true, ignore everything but order_id */
}

pub fn create_engine() -> Engine {
    Engine::new()
}

pub fn create_order_struct(user_id: u64, order_id: u64, price: u64, qty: u32, is_bid: bool) -> FrontFacingOrder {
    FrontFacingOrder { user_id, order_id, price: price * 100, qty, is_bid, is_cancel: false }
}

pub fn cancel_order_struct(order_id: u64) -> FrontFacingOrder {
    FrontFacingOrder { user_id: 0, order_id, price: 0, qty: 0, is_bid: false, is_cancel: true }
}

pub fn process_order_records_slow(engine: &mut Engine, order_records: Vec<FrontFacingOrder>) {
    /* The IO here will involve a sizable amount of latency and can worsen benchmark results. */
    let mut match_buffer: Vec<FilledOrder> = Vec::with_capacity(1024);
    let mut visit_buffer: Vec<(u64, u32)> = Vec::with_capacity(128);

    for (idx, record) in order_records.iter().enumerate() {
        println!("==> Currently processing entry {}", idx);
        let FrontFacingOrder { user_id: uid, order_id: oid, price: pr, qty: qt, is_bid: ib, is_cancel: ic } = record;
        if *ic {
            /* Cancel existing order */
            println!("Cancelling order {}...", *oid);
            engine.cancel_order(*oid);
            println!("Order cancelled.");
        } else {
            /* Create new order */
            println!("Creating new order...");
            engine.create_order(*uid, *oid, *pr, *qt, *ib, &mut match_buffer, &mut visit_buffer);
            if match_buffer.len() > 0 {
                println!("Some previous orders have been filled upon completion of this order!");
                println!("Details:");
                for order in match_buffer.iter() {
                    println!("{:?}", order);
                }
            }
            println!("Order created.");
        }

    }
}

use std::time::Instant;

pub fn run_benchmark() {
    println!("Preparing benchmark data...");
    let n_orders = 1_000_000;
    let mut engine = Engine::new();

    let mut total_trades = 0;
    let mut match_buffer: Vec<FilledOrder> = Vec::with_capacity(1024);
    let mut visit_buffer: Vec<(u64, u32)> = Vec::with_capacity(128);

    let mut order_flow = Vec::with_capacity(n_orders);

    for i in 1..n_orders {
        let is_bid = i % 2 == 0;
        let price = 100;
        let qty = 1;

        order_flow.push((i as u64, price, qty, is_bid));
    }

    println!("Starting warm-up...");

    for i in n_orders + 100..n_orders + 10_100 {
        engine.create_order(1, i as u64, 100, 1, true, &mut match_buffer, &mut visit_buffer);
    }

    println!("Starting timer for {} orders...", n_orders);

    let start = Instant::now();

    for (id, price, qty, is_bid) in order_flow {
        engine.create_order(id, id, price, qty, is_bid, &mut match_buffer, &mut visit_buffer);
        total_trades += match_buffer.len();
    }
    let duration = start.elapsed();

    let seconds = duration.as_secs_f64();
    let ops = n_orders as f64 / seconds;

    println!("--------------------------------------------------");
    println!("Time Elapsed: {:.4}s", seconds);
    println!("Throughput:   {:.0} Orders/Sec", ops);
    println!("Latency per Order (Avg): {:.2} ns", duration.as_nanos() as f64 / n_orders as f64);
    println!("Total Trades Executed: {}", total_trades);
    println!("--------------------------------------------------");
}

use rand::prelude::*;

pub fn run_stress_test() {
    println!("Preparing stress test data (Random Walk)...");
    let n_orders = 1_000_000;
    let mut engine = Engine::new();

    let mut match_buffer: Vec<FilledOrder> = Vec::with_capacity(1024);
    let mut visit_buffer: Vec<(u64, u32)> = Vec::with_capacity(128);
    let mut total_trades = 0;

    let mut rng = StdRng::seed_from_u64(42);
    let mut order_flow = Vec::with_capacity(n_orders);

    for i in 1..n_orders {
        let id = i as u64;

        let price = rng.random_range(50..150);

        let is_bid = rng.random_bool(0.5);

        let qty = 1;

        order_flow.push((id, price, qty, is_bid));
    }

    println!("Starting warm-up...");
    for i in n_orders..n_orders + 10_000 {
        engine.create_order(1, i as u64, 100, 1, true, &mut match_buffer, &mut visit_buffer);
    }

    println!("Starting timer for {} random orders...", n_orders);

    let start = Instant::now();

    for (id, price, qty, is_bid) in order_flow {
        engine.create_order(id, id, price, qty, is_bid, &mut match_buffer, &mut visit_buffer);
        total_trades += match_buffer.len();
    }
    let duration = start.elapsed();

    let seconds = duration.as_secs_f64();
    let ops = n_orders as f64 / seconds;

    println!("--------------------------------------------------");
    println!("Type:         STRESS TEST (Random Data)");
    println!("Time Elapsed: {:.4}s", seconds);
    println!("Throughput:   {:.0} Orders/Sec", ops);
    println!("Latency:      {:.2} ns", duration.as_nanos() as f64 / n_orders as f64);
    println!("Total Trades: {}", total_trades); // Should be > 0
    println!("--------------------------------------------------");
}

pub fn run_correctness_test() {
    println!("Running Logic/Correctness Verification...");
    let mut engine = Engine::new();
    let mut match_buf = Vec::with_capacity(1024);
    let mut visit_buf = Vec::with_capacity(128);

    // SCENARIO 1: Simple Fill
    // Sell 10 @ 100
    engine.create_order(1, 101, 100, 10, false, &mut match_buf, &mut visit_buf);
    assert_eq!(match_buf.len(), 0, "Passive Sell should not match yet");

    // Buy 5 @ 100 (Should Match)
    engine.create_order(2, 201, 100, 5, true, &mut match_buf, &mut visit_buf);
    assert_eq!(match_buf.len(), 1, "Buy should trigger 1 trade event");
    assert_eq!(match_buf[0].new_qty, 5, "Sell order should have 5 remaining");

    // Buy 5 @ 100 (Should Match and Clear the Sell)
    engine.create_order(3, 202, 100, 5, true, &mut match_buf, &mut visit_buf);
    assert_eq!(match_buf[0].new_qty, 0, "Sell order should be fully filled");

    println!("  [PASS] Scenario 1: Basic Fill");

    // SCENARIO 2: Price Priority
    // Sell @ 100, Sell @ 101
    let mut engine = Engine::new();
    engine.create_order(1, 101, 100, 10, false, &mut match_buf, &mut visit_buf); // Cheap Sell
    engine.create_order(1, 102, 101, 10, false, &mut match_buf, &mut visit_buf); // Expensive Sell

    // Buy @ 102 (Should match the 100 first, NOT the 101)
    engine.create_order(2, 201, 102, 5, true, &mut match_buf, &mut visit_buf);

    let trade = &match_buf[0];
    assert_eq!(trade.price, 100, "Buyer matched with wrong seller! Should get best price (100).");

    println!("  [PASS] Scenario 2: Price Priority");

    // SCENARIO 3: Time Priority (FIFO)
    // Sell #1 @ 100, Sell #2 @ 100
    let mut engine = Engine::new();
    engine.create_order(1, 101, 100, 10, false, &mut match_buf, &mut visit_buf); // Oldest
    engine.create_order(1, 102, 100, 10, false, &mut match_buf, &mut visit_buf); // Newest

    // Buy 10 @ 100
    engine.create_order(2, 201, 100, 10, true, &mut match_buf, &mut visit_buf);

    let trade = &match_buf[0];
    assert_eq!(trade.order_id, 101, "FIFO Violation! Should match Oldest order (101) first.");

    println!("  [PASS] Scenario 3: Time Priority");
    println!("--------------------------------------------------");
    println!("All Logic Tests Passed.");
    println!("--------------------------------------------------");
}