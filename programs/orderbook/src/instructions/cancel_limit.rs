use anchor_lang::prelude::*;

use crate::contexts::CancelLimit;
use crate::event::OrderCancelled;
use crate::state::orderbook::Side;

pub fn cancel_limit_order(ctx: Context<CancelLimit>, side: Side, order_id: u128) -> Result<()> {
    ctx.accounts.validate()?;
    let mut market = ctx.accounts.market.load_mut()?;
    let mut balance_manager = ctx.accounts.balance_manager.load_mut()?;

    let cancelled_qty = {
        let mut book = match side {
            Side::Bid => ctx.accounts.bids_book.load_mut()?,
            Side::Ask => ctx.accounts.asks_book.load_mut()?,
        };
        market.cancel_limit_order(
            side,
            order_id,
            ctx.accounts.trader.key(),
            &mut book,
            &mut balance_manager,
        )?
    };

    emit!(OrderCancelled {
        market: ctx.accounts.market.key(),
        owner: ctx.accounts.trader.key(),
        order_id,
        side,
        quantity_cancelled: cancelled_qty,
    });

    Ok(())
}
