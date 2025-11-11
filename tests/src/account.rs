use anchor_client::solana_sdk::pubkey::Pubkey;
use orderbook::error::OrderbookError;
use orderbook::state::{
    balance_manager::{BalanceManager, MAX_OPEN_ORDERS},
    orderbook::Side,
};

use crate::common::dummy_manager;

// Ensures the balance manager caps tracked open orders and compacts on removal.
#[test]
fn open_order_capacity_enforced() {
    let user = Pubkey::new_unique();
    let market_key = Pubkey::new_unique();
    let mut manager = dummy_manager(user, market_key);

    for i in 0..MAX_OPEN_ORDERS {
        let order_id = (i as u128) + 1;
        manager.add_open_order(order_id).unwrap();
    }
    assert_eq!(manager.open_orders_count as usize, MAX_OPEN_ORDERS);

    let err = manager.add_open_order(999).err().unwrap();
    assert_eq!(err, OrderbookError::OpenOrdersFull.into());

    manager.remove_open_order(1).unwrap();
    assert_eq!(manager.open_orders_count as usize, MAX_OPEN_ORDERS - 1);
    assert_eq!(manager.open_orders.iter().filter(|&&id| id != 0).count(), MAX_OPEN_ORDERS - 1);
    assert!(!manager.open_orders.iter().any(|&id| id == 1));

    manager.add_open_order(999).unwrap();
    assert_eq!(manager.open_orders_count as usize, MAX_OPEN_ORDERS);
    assert!(manager.open_orders.iter().any(|&id| id == 999));

    let err = manager.remove_open_order(12345).err().unwrap();
    assert_eq!(err, OrderbookError::OrderNotManaged.into());
}

// Verifies credit/debit helpers adjust free balances and enforce limits.
#[test]
fn credit_and_debit_balances() {
    let user = Pubkey::new_unique();
    let market_key = Pubkey::new_unique();
    let mut manager = dummy_manager(user, market_key);

    manager.credit_free(Side::Bid, 1_000);
    assert_eq!(manager.quote_free, 1_000);
    manager.debit_free(Side::Bid, 400).unwrap();
    assert_eq!(manager.quote_free, 600);

    let err = manager.debit_free(Side::Bid, 1_000).err().unwrap();
    assert_eq!(err, OrderbookError::InsufficientBalance.into());

    manager.credit_free(Side::Ask, 250);
    assert_eq!(manager.base_free, 250);
}

// Checks fill recording unlocks the appropriate locked balances per side.
#[test]
fn record_fill_unlocks_balances() {
    let user = Pubkey::new_unique();
    let market_key = Pubkey::new_unique();
    let mut manager = BalanceManager {
        quote_locked: 500,
        base_locked: 300,
        ..dummy_manager(user, market_key)
    };

    manager.record_fill(Side::Bid, 200, 150);
    assert_eq!(manager.total_base_filled, 200);
    assert_eq!(manager.quote_locked, 350);

    manager.record_fill(Side::Ask, 120, 90);
    assert_eq!(manager.total_quote_filled, 90);
    assert_eq!(manager.base_locked, 180);
}

// Ensures apply_fill chains record_fill and unlocks the correct free balances.
#[test]
fn apply_fill_unlocks_balances() {
    let user = Pubkey::new_unique();
    let market_key = Pubkey::new_unique();
    let mut manager = BalanceManager {
        base_locked: 1_000,
        quote_locked: 1_000,
        ..dummy_manager(user, market_key)
    };

    manager.apply_fill(Side::Bid, 50, 75);
    assert_eq!(manager.base_free, 50);
    assert_eq!(manager.total_base_filled, 50);
    assert_eq!(manager.quote_locked, 925);

    manager.apply_fill(Side::Ask, 40, 120);
    assert_eq!(manager.quote_free, 120);
    assert_eq!(manager.total_quote_filled, 120);
    assert_eq!(manager.base_locked, 960);
}

// Ensures expired order handling removes ids and releases locked balances.
#[test]
fn handle_expired_order_releases_funds() {
    let user = Pubkey::new_unique();
    let market_key = Pubkey::new_unique();
    let mut bid_manager = dummy_manager(user, market_key);
    let bid_order = 7u128;
    bid_manager.add_open_order(bid_order).unwrap();
    bid_manager.quote_locked = 500;
    bid_manager.handle_expired_order(Side::Bid, 0, 120, bid_order);
    assert_eq!(bid_manager.open_orders_count, 0);
    assert_eq!(bid_manager.quote_locked, 380);
    assert_eq!(bid_manager.quote_free, 120);

    let mut ask_manager = dummy_manager(user, market_key);
    let ask_order = 11u128;
    ask_manager.add_open_order(ask_order).unwrap();
    ask_manager.base_locked = 250;
    ask_manager.handle_expired_order(Side::Ask, 70, 0, ask_order);
    assert_eq!(ask_manager.open_orders_count, 0);
    assert_eq!(ask_manager.base_locked, 180);
    assert_eq!(ask_manager.base_free, 70);
}
