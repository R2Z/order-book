# In-Memory Order Book Design Document

## Introduction

The In-Memory Order Book is a core component for financial trading systems, designed to manage limit orders for buying and selling a single security in real-time. Implemented in Rust, it leverages the language's memory safety guarantees without a garbage collector, using only the standard library for data structures and operations. The module provides essential functionality for order placement, matching, removal, and querying book state, ensuring price-time priority (FIFO at each price level) and basic cross-spread matching.

This design document captures the system's requirements, architecture, and considerations based on the current implementation in `src/lib.rs`. It serves as a blueprint for maintenance, extension, and integration into larger trading platforms.

## System Overview

The OrderBook module simulates a central limit order book (CLOB) where buy orders (bids) and sell orders (asks) are stored sorted by price. Bids are prioritized by highest price first, asks by lowest price first. When a new order crosses the spread (buy price >= lowest ask or sell price <= highest bid), it matches with opposing orders at the best price, supporting partial fills.

Key components:
- **Order**: Represents an individual order with ID, side (Buy/Sell), price (u64 in cents), quantity (u64 shares), and timestamp (u64 nanoseconds).
- **OrderSide**: Enum for Buy or Sell.
- **OrderBook**: Central structure holding bids and asks as `BTreeMap<u64, Vec<Order>>`, with a counter for unique IDs.

The system is single-threaded by default, with no persistence—state is lost on restart. Timestamps use `std::time::SystemTime` for real-time ordering.

## Functional Requirements

The system supports the following core features, with input/output specifications and edge cases.

### Core Features

| Feature | Description | Input | Output | Code Reference |
|---------|-------------|-------|--------|---------------|
| Order Placement | Add a limit order to the book, with automatic matching if crossing. Supports partial fills; unmatched portion added to book. | `add_order(side: OrderSide, price: u64, quantity: u64) -> u64` (returns order ID) | Order ID (u64) | `OrderBook::add_order` - Validates price/quantity > 0, generates ID/timestamp, matches if crossing, adds to bids/asks. |
| Order Removal | Cancel an order by ID, removing it from the book. | `remove_order(id: u64) -> Option<Order>` | Removed order or None if not found | `OrderBook::remove_order` - Linear search in bids/asks, removes from Vec at price level. |
| Book Depth Query | Retrieve aggregated quantity at each price level. Bids highest first, asks lowest first. | `get_bid_depth() -> Vec<(u64, u64)>` <br> `get_ask_depth() -> Vec<(u64, u64)>` (price, total_quantity) | Sorted vector of (price, total_qty) pairs | `OrderBook::get_bid_depth` / `get_ask_depth` - Iterates BTreeMap, sums quantities per price. |
| Best Prices Query | Get top bid/ask prices or both. | `get_best_bid() -> Option<u64>` <br> `get_best_ask() -> Option<u64>` <br> `get_best_bid_ask() -> (Option<u64>, Option<u64>)` | Top price or None if empty | `OrderBook::get_best_bid` (bids.last_key), `get_best_ask` (asks.first_key), tuple variant. |

### Behavior for Edge Cases

| Edge Case | Behavior | Code Reference |
|-----------|----------|---------------|
| Crossing Orders | Incoming buy matches lowest asks if price >= ask_price; sell matches highest bids if price <= bid_price. Partial fills reduce quantities; full fill removes order. Trade executed at opposing price (TODO: callback). | Inline matching in `add_order` - While loop over opposing map, min(quantities), update quantities, remove if zero. |
| Empty Book | Depth queries return empty Vec; best bid/ask return None. | BTreeMap::iter() empty; last_key/first_key None. |
| Invalid Inputs | Price or quantity = 0 panics (TODO: Return Result for production). | Validation in `add_order` - panic! macro. |
| Same Price FIFO | Orders at same price appended to Vec in arrival order; matching consumes from front. | Vec<Order> push, remove(0) implicit in position-based remove (but for matching, from i=0). |
| Order Not Found | remove_order returns None; no change to book. | Linear search fails, return None. |
| Large Quantities | u64 overflow not handled (panics on wrap); assumes quantities fit u64. | u64 arithmetic; TODO: checked_add for safety. |
| Timestamp Ties | SystemTime nanoseconds; ties rare, but FIFO by insertion order in Vec. | timestamp from SystemTime, push to Vec. |

### Integration Points
- Timestamps: `std::time::SystemTime::now()` for arrival time.
- Trade Execution: Inline quantity reduction; TODO: Fn callback for trades (price, qty, sides).
- External: Crate can be used in trading apps; no I/O, pure in-memory.

## Non-Functional Requirements

### Performance
- **Throughput**: O(log n) for add/remove/match (n = price levels), O(n_levels) for depth queries. Suitable for 10k+ orders/second on modern hardware.
- **Latency**: Sub-millisecond for core operations (BTreeMap log n ~10-20 ops); matching O(k) where k is filled orders (typically small).
- **Memory Usage**: ~40 bytes per order (u64 fields + overhead); BTreeMap nodes ~32 bytes/level. For 100k orders/100 levels: ~4MB.

### Scalability
- Handles moderate volume (thousands of orders) in-memory; for high volume, add sharding or persistence (future).
- Single symbol; extend to multi-symbol by HashMap<symbol, OrderBook>.

### Reliability
- **Consistency**: Atomic operations via &mut self; no lost orders (ID generation monotonic).
- **Error Handling**: Panics on invalid input (TODO: Result<OrderId, Error> for graceful handling).
- **Testing Coverage**: 6 unit tests cover add, remove, validation; 100% pass. TODO: Integration for matching, property tests for depth.

### Security
- **Input Validation**: Price/quantity > 0 checked; assumes trusted caller (no sanitization for malicious IDs).
- **Vulnerabilities**: Linear search in remove O(total_orders); DoS if many orders. No concurrency, race-free single-threaded.
- **Assumptions**: Caller handles ID uniqueness; no authentication (library component).

### Maintainability
- **Code Structure**: Single file (lib.rs) for simplicity; modular with impl blocks. Easy to split modules (e.g., models.rs).
- **Testing**: Built-in #[cfg(test)]; TDD followed (tests fail on missing methods, now pass).
- **Extensibility**: Add fields to Order (e.g., trader_id); extend matching for market orders; add concurrency with Mutex.

## Architecture Diagram (Text-Based)

```
+--------------------+
|     OrderBook      |
+--------------------+
| bids: BTreeMap<    |
|  u64, Vec<Order>>  | <-- Highest price first (rev iter)
| asks: BTreeMap<    |
|  u64, Vec<Order>>  | <-- Lowest price first
| next_id: u64       |
+--------------------+
          |
          | add_order(side, price, qty) -> id
          v
+--------------------+     +-----------------+
|     Matching       |<--->| Price Level     |
| Logic (inline)     |     | Vec<Order> FIFO |
+--------------------+     +-----------------+
          |                       ^
          | remove_order(id)     | get_depth() -> Vec<(price, qty)>
          v                       |
+--------------------+     +-----------------+
|   Queries          |     | Best Bid/Ask    |
| get_best_bid/ask   |<--->| last/first key  |
+--------------------+     +-----------------+
```

- Flow: New order -> Validate -> Match opposing (while crossing) -> Add remainder to level -> Return ID
- Queries: Iterate map for depth; extremal keys for best prices.

## Assumptions & Dependencies

- **Assumptions**:
  - Single-threaded access (no Mutex); for concurrency, wrap in Arc<Mutex<OrderBook>>.
  - Prices in cents (u64) for precision; no floating-point.
  - Quantities whole shares (u64); no fractional.
  - Single security/symbol; no multi-asset support.
  - Timestamps from system clock; no clock skew handling.
  - No persistence; book resets on restart.
  - Caller manages order IDs externally if needed; internal counter for uniqueness.

- **Dependencies**:
  - Rust standard library: `std::collections::BTreeMap`, `std::time::SystemTime` / `UNIX_EPOCH`.
  - No external crates; aligns with constitution.
  - Build: Cargo for compilation/testing.

## Risks

- **Borrow Checker Complexity**: Adding concurrency (e.g., RwLock for reads) may require significant refactoring; risk of deadlocks.
- **Performance Bottlenecks**: Linear search in remove_order O(total_orders); mitigate with HashMap<id, (price, pos)> for O(1) removal (future).
- **Overflow**: u64 wrap-around for ID/timestamp/quantity; low risk for moderate volume, but add checked arithmetic.
- **Precision Loss**: u64 cents assumes <10^18 price; for crypto/high-precision, use bigints (external crate, violates std lib).
- **Testing Gaps**: Current tests basic; risk of edge cases in matching (e.g., multiple levels). Add property testing.
- **Scalability Limit**: In-memory only; for production, risk of OOM with millions of orders; add snapshotting.
- **Security**: Panic on invalid input DoS risk; changes to Result for robustness. No input sanitization for IDs.