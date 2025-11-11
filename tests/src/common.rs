use anchor_client::solana_sdk::pubkey::Pubkey;
use orderbook::state::{
    balance_manager::BalanceManager,
    market::Market,
    orderbook::{Book, Side},
    settlement_queue::SettlementQueue,
};
use std::boxed::Box;

pub fn dummy_manager(user: Pubkey, market: Pubkey) -> BalanceManager {
    let mut manager = BalanceManager {
        user: Pubkey::default(),
        market: Pubkey::default(),
        base_free: 0,
        base_locked: 0,
        quote_free: 0,
        quote_locked: 0,
        total_base_filled: 0,
        total_quote_filled: 0,
        open_orders: [0; orderbook::state::balance_manager::MAX_OPEN_ORDERS],
        open_order_next: [0; orderbook::state::balance_manager::MAX_OPEN_ORDERS],
        open_orders_count: 0,
        open_order_free_head: 0,
        padding: [0; 14],
    };
    manager.init(user, market);
    manager
}

pub fn dummy_market(_authority: Pubkey) -> Market {
    Market {
        bump: 0,
        _padding: [0; 7],
        market_id: [0; 32],
        bids_book: Pubkey::default(),
        asks_book: Pubkey::default(),
        base_vault: Pubkey::default(),
        quote_vault: Pubkey::default(),
        settlement_queue: Pubkey::default(),
        sequence: 0,
        base_decimals: 0,
        quote_decimals: 0,
        maker_fee_bps: 0,
        taker_fee_bps: 0,
        reserved: [0; 10],
    }
}

pub fn new_book(side: Side) -> Box<Book> {
    let mut book = Box::new(Book::default());
    book.init(side);
    book
}

pub fn new_settlement_queue() -> SettlementQueue {
    SettlementQueue::default()
}
