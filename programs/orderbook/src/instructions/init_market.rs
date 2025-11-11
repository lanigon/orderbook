use anchor_lang::prelude::*;

use crate::contexts::InitMarket;
use crate::state::{orderbook::Side, vault::VAULT_VERSION};

pub fn initialize_market(
    ctx: Context<InitMarket>,
    market_id: [u8; 32],
    maker_fee_bps: u16,
    taker_fee_bps: u16,
) -> Result<()> {
    {
        let mut bids = ctx.accounts.bids_book.load_init()?;
        bids.init(Side::Bid);
    }
    {
        let mut asks = ctx.accounts.asks_book.load_init()?;
        asks.init(Side::Ask);
    }

    let market_bump = ctx.bumps.market;
    let market_key = ctx.accounts.market.key();
    let base_vault_key = ctx.accounts.base_vault.key();
    let quote_vault_key = ctx.accounts.quote_vault.key();
    {
        let mut queue = ctx.accounts.settlement_queue.load_init()?;
        queue.init();
    }

    {
        let mut market = ctx.accounts.market.load_init()?;
        market.init(
            market_bump,
            market_id,
            ctx.accounts.bids_book.key(),
            ctx.accounts.asks_book.key(),
            base_vault_key,
            quote_vault_key,
            maker_fee_bps,
            taker_fee_bps,
            ctx.accounts.settlement_queue.key(),
        );
        market.base_decimals = ctx.accounts.base_mint.decimals;
        market.quote_decimals = ctx.accounts.quote_mint.decimals;
    }

    let base_vault_bump = ctx.bumps.base_vault;
    ctx.accounts.base_vault.init(
        VAULT_VERSION,
        base_vault_bump,
        Side::Ask.to_bit(),
        market_key,
        ctx.accounts.base_mint.key(),
        ctx.accounts.base_vault_token_account.key(),
    );
    ctx.accounts.base_vault.balance = ctx.accounts.base_vault_token_account.amount;

    let quote_vault_bump = ctx.bumps.quote_vault;
    ctx.accounts.quote_vault.init(
        VAULT_VERSION,
        quote_vault_bump,
        Side::Bid.to_bit(),
        market_key,
        ctx.accounts.quote_mint.key(),
        ctx.accounts.quote_vault_token_account.key(),
    );
    ctx.accounts.quote_vault.balance = ctx.accounts.quote_vault_token_account.amount;

    Ok(())
}
