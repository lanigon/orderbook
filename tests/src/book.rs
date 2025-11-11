use anchor_client::solana_sdk::pubkey::Pubkey;
use orderbook::state::orderbook::Side;

use crate::common::new_book;

// Confirms leaf splits keep order keys sorted across the book.
#[test]
fn inserts_are_sorted_with_leaf_split() {
    let mut book = new_book(Side::Bid);
    let owner = Pubkey::new_unique();

    let prices = [105u64, 103, 104, 102, 101, 106];
    for (i, price) in prices.iter().enumerate() {
        let order_id = (i as u128) + 1;
        book.place_limit(owner, *price, 1, order_id, 0).unwrap();
    }

    let mut current = book.first_leaf;
    while current != u32::MAX {
        let leaf = book.node(current).unwrap();
        let mut last_key = 0u128;
        for idx in 0..leaf.n as usize {
            let key = leaf.keys[idx];
            assert!(key > last_key);
            last_key = key;
        }
        current = leaf.next;
    }
}

// Validates partial and full fills update quantities and cleanup correctly.
#[test]
fn apply_fill_handles_partial_and_full_fills() {
    let mut bid_book = new_book(Side::Bid);
    let owner = Pubkey::new_unique();

    // Single order
    let order_id = 1u128;
    bid_book.place_limit(owner, 110, 10, order_id, 0).unwrap();
    let snapshot = bid_book.best_order_snapshot(Side::Bid).unwrap();

    // Partial fill leaves residual qty
    bid_book
        .apply_fill(snapshot.leaf_ix, snapshot.pos, snapshot.order_ix, 6)
        .unwrap();
    let residual = bid_book.best_order_snapshot(Side::Bid).unwrap();
    assert_eq!(residual.qty, 4);

    // Full fill removes the order entirely
    bid_book
        .apply_fill(residual.leaf_ix, residual.pos, residual.order_ix, 4)
        .unwrap();
    assert!(bid_book.best_order_snapshot(Side::Bid).is_none());
}
