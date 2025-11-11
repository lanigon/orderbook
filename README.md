# Orderbook Program

This Anchor program implements a minimal on-chain limit-order book using a reusable B+ tree engine. The program exposes the following instructions:

- `init_market` – bootstrap a market PDA together with bid/ask books and two vaults that hold the pooled base/quote tokens.
- `deposit` / `withdraw` – move user funds between their SPL token account and the market vaults while updating their balance manager.
- `settle` – pop up to `limit` fill events from the settlement queue and credit the provided balance-manager accounts with their newly acquired base/quote funds.
- `place_limit_order` – insert a new order with FIFO semantics at a specific price level. Callers can supply an `expiry_seconds` argument (0 = never expire) and the engine records the corresponding absolute timestamp. Matching now runs inline whenever a new order crosses the book; no separate matching instruction exists.
- `cancel_limit_order` – remove an existing resting order, releasing its storage slot back to the freelist and shrinking the price level if it becomes empty.

## High-Level Architecture

- **Clients** craft CPI-safe instructions (init, deposit, place/cancel) via the Anchor IDL. They pass in market PDAs, the two book accounts, trader balance managers, and vault authority seeds.
- **Orderbook program** owns all matching logic. Each market has two zero-copy books, one settlement queue, and per-trader balance managers. Matching happens inline in `place_limit_order`; only settlement is deferred.
- **B+ tree engine** backs each side of the book with deterministic storage. Inserts/cancels mutate a shared order pool while keeping the account size constant.
- **Vaults + balance managers** enforce custody. Vaults hold real SPL tokens, whereas the balance manager mirrors free/locked balances and outstanding order ids per trader/market.
- **Settlement queue** decouples matching from accounting. Matches append fills immediately; a later `settle` drains the queue and updates balance managers in capped batches.

## How to Build & Test

```bash
# Build the Anchor workspace (IDL + Solana program)
anchor build

# Run Rust unit/integration tests for the on-chain program
anchor test

```

> **Note:** In some sandboxed environments the test run may fail when rustc tries to link artefacts (`Invalid cross-device link`). When that happens re-run the command in a writable workspace or provide a custom `--target-dir`.

## Accounts & Data Layout

- **Market PDA** (`[b"market", market_id]`)
  - Tracks the market authority, PDA bumps, associated bid/ask book accounts, and a monotonically increasing sequence used for the 64-bit time component of order IDs.
- **Book PDAs** (`[b"book", market.key(), b"bids"|b"asks"]`)
  - Zero-copy accounts storing a `Book` structure. Each side maintains:
    - A B+ tree built over *order keys* (price key + sequence). Every leaf stores up to 48 order indices in sorted order; internal nodes host the separator keys.
    - A ring-scanned order pool (`N_ORDERS = 4096`) that reuses slots once an order is cancelled.
    - Side flag controlling how prices are mapped into the shared key-space (bids map to descending keys).
- **Order IDs**
  - 128-bit layout: `side_bit | price_bits (63) | sequence_bits (64)`. Helpers in `utils::decoder` handle composition and decoding.
- **Balance Manager**
  - Per-user account that tracks free/locked balances and up to 32 open order ids for a given market.
- **Fees**
  - `maker_fee_bps` / `taker_fee_bps` are stored on the market and can be used during matching to price trades.

All arithmetic uses checked operations with custom `OrderbookError` variants for overflows, ownership violations, and missing capacity.

## B+ Tree Engine

- **Node layout:** Leaves store `OrderIndex` entries plus metadata (price, FIFO head/tail pointers). Internal nodes only carry separator keys and child offsets, giving a fan-out ≥ 16 so inserts/cancels touch at most two nodes.
- **Key construction:** Each order key is a 128-bit tuple (`side_bit | price_bits | sequence_bits`). The price uses 63 bits which leaves one bit to encode side; the remaining 64-bit monotonically increasing sequence enforces FIFO ordering for ties.
- **Storage pool:** Orders live in a fixed-size ring buffer (`N_ORDERS = 4096`). Cancels push the slot index into a freelist so subsequent inserts can recycle space without reallocating the account.
- **Rebalancing:** Overflowing leaves split, pushing their median key into the parent. Underflowing leaves borrow from siblings before merging, keeping the tree height stable and guaranteeing logarithmic search cost.

## Balance Manager

- Each trader/market pair owns a `BalanceManager` account storing `free_base/quote`, `locked_base/quote`, and up to 32 outstanding order IDs.
- `deposit` and `withdraw` mutate the free balances after verifying the caller’s SPL accounts. `place_limit_order` moves funds from free → locked; `cancel_limit_order` and `settle` release or credit balances accordingly.
- Because locked balances always cover open orders, the balance manager doubles as the program’s risk module—attempts to place or settle orders without sufficient balances fail deterministically.

## Settlement Queue

- Matching appends `FillEvent` records to a bounded ring buffer owned by the market PDA. Each entry stores maker/taker order IDs, filled base size, quote amount, and fee side.
- The `settle(limit)` instruction pops up to `limit` entries, credits each participant’s balance manager, and applies maker/taker fee bps. This separation keeps `place_limit_order` deterministic while allowing operators to batch settlement work.
- Because the queue is capped, callers are incentivised to settle regularly; otherwise matching pauses once the buffer is full, providing natural back-pressure.

## Example Flow

1. **Initialise a market**
   ```text
   init_market(payer, market_id = [u8;32], market_pda, bids_book_pda, asks_book_pda)
   ```
2. **Place orders**
   ```text
   place_limit_order(trader, market_pda, bids_book_pda, asks_book_pda, Side::Bid, price, qty, expiry_seconds)
   place_limit_order(other_trader, market_pda, bids_book_pda, asks_book_pda, Side::Ask, price, qty, expiry_seconds)
   ```
   Orders at the same price are queued FIFO within the leaf node. Setting `expiry_seconds = 0` keeps an order resting indefinitely; otherwise it expires at `Clock::unix_timestamp + expiry_seconds`.
3. **Cancel an order**
   ```text
   cancel_limit_order(owner, market_pda, bids_book_pda, asks_book_pda, Side::Bid, order_id)
   ```
   The call verifies the caller owns the resting order and frees its slot.

The program emits `DepositEvent`, `WithdrawEvent`, `LimitPlaced`, `OrderCancelled`, and `OrderFilled` so off-chain consumers can track state transitions.
