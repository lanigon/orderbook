use anchor_lang::prelude::*;
use core::convert::TryFrom;

use crate::contexts::PlaceLimit;
use crate::error::OrderbookError;
use crate::event::LimitPlaced;
use crate::state::orderbook::Side;

pub fn place_limit_order(
    ctx: Context<PlaceLimit>,
    side: Side,
    price: u64,
    quantity: u64,
    expiry_seconds: u64,
) -> Result<()> {
    ctx.accounts.validate()?;
    let market_key = ctx.accounts.market.key();
    let mut market = ctx.accounts.market.load_mut()?;
    let mut bids_book = ctx.accounts.bids_book.load_mut()?;
    let mut asks_book = ctx.accounts.asks_book.load_mut()?;
    let mut settlement_queue = ctx.accounts.settlement_queue.load_mut()?;
    let mut balance_manager = ctx.accounts.balance_manager.load_mut()?;
    let now_ts = Clock::get()?.unix_timestamp;
    let expiration_ts = if expiry_seconds == 0 {
        0
    } else {
        let ttl = i64::try_from(expiry_seconds).map_err(|_| OrderbookError::InvalidExpiration)?;
        now_ts
            .checked_add(ttl)
            .ok_or(OrderbookError::InvalidExpiration)?
    };

    let order_id = market.place_limit_order(
        market_key,
        side,
        price,
        quantity,
        ctx.accounts.trader.key(),
        expiration_ts,
        &mut bids_book,
        &mut asks_book,
        &mut balance_manager,
        &mut settlement_queue,
        now_ts,
    )?;

    emit!(LimitPlaced {
        market: market_key,
        owner: ctx.accounts.trader.key(),
        order_id,
        side,
        price,
        quantity,
    });

    Ok(())
}
