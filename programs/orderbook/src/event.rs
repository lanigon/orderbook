use anchor_lang::prelude::*;

use crate::state::orderbook::Side;

#[event]
pub struct LimitPlaced {
    pub market: Pubkey,
    pub owner: Pubkey,
    pub order_id: u128,
    pub side: Side,
    pub price: u64,
    pub quantity: u64,
}

#[event]
pub struct OrderCancelled {
    pub market: Pubkey,
    pub owner: Pubkey,
    pub order_id: u128,
    pub side: Side,
    pub quantity_cancelled: u64,
}

#[event]
pub struct DepositEvent {
    pub market: Pubkey,
    pub user: Pubkey,
    pub side: Side,
    pub amount: u64,
}

#[event]
pub struct WithdrawEvent {
    pub market: Pubkey,
    pub user: Pubkey,
    pub side: Side,
    pub amount: u64,
}

#[event]
pub struct OrderFilled {
    pub market: Pubkey,
    pub price: u64,
    pub quantity: u64,
    pub bid_owner: Pubkey,
    pub bid_order_id: u128,
    pub ask_owner: Pubkey,
    pub ask_order_id: u128,
}
