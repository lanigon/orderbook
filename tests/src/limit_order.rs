use anchor_client::solana_sdk::pubkey::Pubkey;
use orderbook::{
    error::OrderbookError,
    state::{balance_manager::MAX_OPEN_ORDERS, orderbook::Side},
};

use crate::common::{dummy_manager, dummy_market, new_book, new_settlement_queue};

// Ensures placing then cancelling updates open order counts.
#[test]
fn place_and_cancel_updates_balance_manager() {
    let authority = Pubkey::new_unique();
    let mut market = dummy_market(authority);
    let market_key = Pubkey::new_unique();
    let owner = Pubkey::new_unique();

    let mut bids_book = new_book(Side::Bid);
    let mut asks_book = new_book(Side::Ask);
    let mut settlement_queue = new_settlement_queue();
    let mut manager = dummy_manager(owner, market_key);
    let now_ts = 1_000i64;

    let order_id = market
        .place_limit_order(
            market_key,
            Side::Bid,
            120,
            5,
            owner,
            0,
            bids_book.as_mut(),
            asks_book.as_mut(),
            &mut manager,
            &mut settlement_queue,
            now_ts,
        )
        .unwrap();
    assert_eq!(manager.open_orders_count, 1);

    market
        .cancel_limit_order(Side::Bid, order_id, owner, bids_book.as_mut(), &mut manager)
        .unwrap();
    assert_eq!(manager.open_orders_count, 0);
}

// Validates crossed orders match inline when the taker hits the book.
#[test]
fn inline_matching_clears_crossed_book() {
    let authority = Pubkey::new_unique();
    let mut market = dummy_market(authority);
    let market_key = Pubkey::new_unique();

    let mut bids = new_book(Side::Bid);
    let mut asks = new_book(Side::Ask);
    let mut settlement_queue = new_settlement_queue();

    let mut bid_manager = dummy_manager(Pubkey::new_unique(), market_key);
    let mut ask_manager = dummy_manager(Pubkey::new_unique(), market_key);
    let now_ts = 2_000i64;
    let expiration = now_ts + 10;
    market
        .place_limit_order(
            market_key,
            Side::Bid,
            101,
            3,
            bid_manager.user,
            expiration,
            bids.as_mut(),
            asks.as_mut(),
            &mut bid_manager,
            &mut settlement_queue,
            now_ts,
        )
        .unwrap();
    market
        .place_limit_order(
            market_key,
            Side::Ask,
            100,
            3,
            ask_manager.user,
            expiration,
            bids.as_mut(),
            asks.as_mut(),
            &mut ask_manager,
            &mut settlement_queue,
            now_ts + 1,
        )
        .unwrap();

    assert!(bids.best_order_snapshot(Side::Bid).is_none());
    assert!(asks.best_order_snapshot(Side::Ask).is_none());
    assert_eq!(settlement_queue.count, 1);
}

// Checks the inline matcher correctly performs partial fills when quantities differ.
#[test]
fn inline_matching_handles_partial_fills() {
    let authority = Pubkey::new_unique();
    let mut market = dummy_market(authority);
    let market_key = Pubkey::new_unique();

    let mut bids = new_book(Side::Bid);
    let mut asks = new_book(Side::Ask);
    let mut settlement_queue = new_settlement_queue();
    let now_ts = 3_000i64;

    let bid_owner = Pubkey::new_unique();
    let ask_owner = Pubkey::new_unique();
    let mut bid_manager = dummy_manager(bid_owner, market_key);
    let mut ask_manager = dummy_manager(ask_owner, market_key);
    let expiration = now_ts + 100;

    market
        .place_limit_order(
            market_key,
            Side::Bid,
            105,
            10,
            bid_owner,
            expiration,
            bids.as_mut(),
            asks.as_mut(),
            &mut bid_manager,
            &mut settlement_queue,
            now_ts,
        )
        .unwrap();
    assert_eq!(bid_manager.open_orders_count, 1);

    market
        .place_limit_order(
            market_key,
            Side::Ask,
            100,
            4,
            ask_owner,
            expiration,
            bids.as_mut(),
            asks.as_mut(),
            &mut ask_manager,
            &mut settlement_queue,
            now_ts + 1,
        )
        .unwrap();

    let bid_snapshot = bids.best_order_snapshot(Side::Bid).unwrap();
    assert_eq!(bid_snapshot.qty, 6);
    assert!(asks.best_order_snapshot(Side::Ask).is_none());
    assert_eq!(settlement_queue.count, 1);
    assert_eq!(bid_manager.open_orders_count, 1);
    assert_eq!(ask_manager.open_orders_count, 0);
}

// Confirms a trader cannot exceed the configured open-order capacity.
#[test]
fn cannot_overrun_open_order_capacity() {
    let authority = Pubkey::new_unique();
    let mut market = dummy_market(authority);
    let market_key = Pubkey::new_unique();
    let owner = Pubkey::new_unique();
    let mut book = new_book(Side::Bid);
    let mut asks_book = new_book(Side::Ask);
    let mut settlement_queue = new_settlement_queue();
    let mut manager = dummy_manager(owner, market_key);
    let now_ts = 4_000i64;

    for i in 0..MAX_OPEN_ORDERS {
        market
            .place_limit_order(
                market_key,
                Side::Bid,
                100 + i as u64,
                1,
                owner,
                0,
                book.as_mut(),
                asks_book.as_mut(),
                &mut manager,
                &mut settlement_queue,
                now_ts,
            )
            .unwrap();
    }

    let err = market
        .place_limit_order(
            market_key,
            Side::Bid,
            150,
            1,
            owner,
            0,
            book.as_mut(),
            asks_book.as_mut(),
            &mut manager,
            &mut settlement_queue,
            now_ts,
        )
        .err()
        .unwrap();
    assert_eq!(err, OrderbookError::OpenOrdersFull.into());
}

// Ensures expired orders are purged before inline matching attempts to fill them.
#[test]
fn expired_orders_are_skipped_before_matching() {
    let authority = Pubkey::new_unique();
    let mut market = dummy_market(authority);
    let market_key = Pubkey::new_unique();

    let mut bids = new_book(Side::Bid);
    let mut asks = new_book(Side::Ask);
    let mut settlement_queue = new_settlement_queue();

    let bid_owner = Pubkey::new_unique();
    let ask_owner = Pubkey::new_unique();
    let mut bid_manager = dummy_manager(bid_owner, market_key);
    let mut ask_manager = dummy_manager(ask_owner, market_key);
    let expired_ts = 10_005i64;
    let placement_ts = expired_ts - 5;
    let match_ts = expired_ts + 5;

    let expired_order_id = market
        .place_limit_order(
            market_key,
            Side::Ask,
            100,
            5,
            ask_owner,
            expired_ts,
            bids.as_mut(),
            asks.as_mut(),
            &mut ask_manager,
            &mut settlement_queue,
            placement_ts,
        )
        .unwrap();
    assert_eq!(ask_manager.open_orders_count, 1);

    market
        .place_limit_order(
            market_key,
            Side::Bid,
            100,
            5,
            bid_owner,
            0,
            bids.as_mut(),
            asks.as_mut(),
            &mut bid_manager,
            &mut settlement_queue,
            match_ts,
        )
        .unwrap();

    assert!(asks.best_order_snapshot(Side::Ask).is_none());
    let remaining = bids.best_order_snapshot(Side::Bid).unwrap();
    assert_eq!(remaining.qty, 5);
    assert_eq!(settlement_queue.count, 1);
    let event = settlement_queue.events[settlement_queue.head as usize];
    assert!(event.is_expiration());
    assert_eq!(event.order_id, expired_order_id);
    assert_eq!(event.base_qty, 5);
    assert_eq!(bid_manager.open_orders_count, 1);
    assert_eq!(ask_manager.open_orders_count, 1);
}
