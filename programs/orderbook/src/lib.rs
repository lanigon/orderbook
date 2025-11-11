use anchor_lang::prelude::*;

pub mod contexts;
pub mod error;
pub mod event;
pub mod instructions;
pub mod state;
pub mod utils;

pub use contexts::{CancelLimit, Deposit, InitMarket, PlaceLimit, Settle, Withdraw};
use contexts::{
    __client_accounts_cancel_limit, __client_accounts_deposit, __client_accounts_init_market,
    __client_accounts_place_limit, __client_accounts_settle, __client_accounts_withdraw,
};
pub use state::orderbook::Side;

use instructions::{cancel_limit, deposit, init_market, place_limit, settle, withdraw};

declare_id!("6undK4QXVLXr7Y9zTMCQfiVfdfskHCTDjvhejMAnyYV1");

#[program]
pub mod orderbook {
    use super::*;

    pub fn init_market(
        ctx: Context<InitMarket>,
        market_id: [u8; 32],
        maker_fee_bps: u16,
        taker_fee_bps: u16,
    ) -> Result<()> {
        init_market::initialize_market(ctx, market_id, maker_fee_bps, taker_fee_bps)
    }

    pub fn place_limit_order(
        ctx: Context<PlaceLimit>,
        side: Side,
        price: u64,
        quantity: u64,
        expiry_seconds: u64,
    ) -> Result<()> {
        place_limit::place_limit_order(ctx, side, price, quantity, expiry_seconds)
    }

    pub fn cancel_limit_order(ctx: Context<CancelLimit>, side: Side, order_id: u128) -> Result<()> {
        cancel_limit::cancel_limit_order(ctx, side, order_id)
    }

    pub fn deposit(ctx: Context<Deposit>, side: Side, amount: u64) -> Result<()> {
        deposit::deposit_funds(ctx, side, amount)
    }

    pub fn withdraw(ctx: Context<Withdraw>, side: Side, amount: u64) -> Result<()> {
        withdraw::withdraw_funds(ctx, side, amount)
    }

    pub fn settle(ctx: Context<Settle>, limit: u64) -> Result<()> {
        let manager_accounts = ctx
            .remaining_accounts
            .iter()
            .cloned()
            .collect::<Vec<AccountInfo>>();
        settle::settle_fills(ctx, manager_accounts, limit)
    }
}
