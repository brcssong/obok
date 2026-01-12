# OBOK: Ultra-Low Latency Matching Engine in Rust

**OBOK** is a high-frequency limit order book (LOB) engine written in Rust. It is designed to minimize cache misses and avoid heap allocations in the hot path, achieving throughputs exceeding **12 million orders per second** on chaotic data flows and **55 million+ OPS** on linear data.

(* Generating this README and benchmark/stress tests was partly performed by AI tools (Gemini 3 Pro). The core engine logic was not. *)

## 🚀 Performance Metrics

Benchmarks run on Apple Silicon (M-Series), single-core, single-threaded.

| Benchmark Scenario | Throughput | Latency (Avg) |
| :--- | :--- | :--- |
| **Linear "Ping-Pong"** (Ideal Case) | **55,210,871 OPS** | **18.11 ns** |
| **Random Walk Stress** (Real World) | **12,793,102 OPS** | **78.17 ns** |

*Note: Latency includes order parsing, validation, matching logic, and execution reporting.*

## 🧠 Architecture

OBOK ignores standard object-oriented design patterns in favor of **Data-Oriented Design**:

### 1. Memory Arenas (Zero-Allocation)
Instead of allocating `Order` objects on the heap individually (which causes fragmentation and cache misses), OBOK pre-allocates contiguous blocks of memory (`Vec<Order>`) called **Arenas**.
* **Pointers are Indices:** Pointers are replaced by `u32` indices, reducing memory footprint and allowing essentially "free" serialization.
* **Cache Locality:** Orders in the same arena are more likely to be loaded into the L3 cache together.

### 2. Hybrid Indexing System
The engine uses a dual-index approach to satisfy the two distinct needs of a matching engine:
* **BTreeMap for Price Levels:** Provides $O(\log N)$ access to the "Best Bid/Ask" and keeps prices sorted for iteration.
* **Open Addressing Hash Map for Order IDs:** Provides $O(1)$ lookup for order cancellation without pointer chasing.

### 3. Intrusive Linked Lists
Queue management is embedded directly into the `Order` struct using integer indices (`prev`, `next`). This removes the need for a separate `std::collections::VecDeque` for every price level, saving thousands of allocations.

### Extra considerations
Core affinity/pinning was also a potential optimization I sought to experiment with. Although MacOS does not allow core pinning, the Dockerfile provides a way to run this code in a Linux environment where such behavior is allowed.

Struct field packing was also added to the project - aligning struct fields along common 64b cachelines to increase L1/L2/L3 caches' spatial locality.

## 🛠 Usage

### Run Benchmarks
To reproduce the performance numbers:
```bash
# MUST use --release for HFT optimizations (inlining, bounds check removal)
cargo run --release
```

To simulate in a single-core environment, use the Dockerfile:
```bash
docker build -t obok-engine .
docker run --rm -it --cpuset-cpus="0-1" obok-engine
```

## Future milestones
Ideally, the overarching goal is to support more types of orders within the engine (i.e. market, fill-or-kill, immediate-or-cancel) and still maintain a similar plane of speed. Moreover, while I currently support user_id as an order struct field for wash-sale checks, it would be prudent to add more functionality (like keeping a running portfolio for each user_id). It would be interesting to examine design hurdles to add those extra features. Long-term, I'd like to maintain similar benchmark results while seeing successive improvements to the engine!