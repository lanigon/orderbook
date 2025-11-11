use anchor_lang::prelude::*;
use anchor_spl::token::{self, Transfer};

use crate::contexts::Deposit;
use crate::error::OrderbookError;
use crate::event::DepositEvent;
use crate::state::orderbook::Side;

pub fn deposit_funds(ctx: Context<Deposit>, side: Side, amount: u64) -> Result<()> {
    require!(amount > 0, OrderbookError::InvalidQuantity);
    ctx.accounts.validate()?;
    let market_key = ctx.accounts.market.key();
    let market = ctx.accounts.market.load()?;
    let vault = &mut ctx.accounts.vault;
    let vault_side = match vault.side {
        0 => Side::Bid,
        1 => Side::Ask,
        _ => return Err(OrderbookError::SideMismatch.into()),
    };
    require!(vault_side == side, OrderbookError::SideMismatch);

    let expected_vault = match side {
        Side::Bid => market.quote_vault,
        Side::Ask => market.base_vault,
    };
    require_keys_eq!(vault.key(), expected_vault, OrderbookError::InvalidVault);
    require_keys_eq!(
        ctx.accounts.vault_token_account.key(),
        vault.token_account,
        OrderbookError::InvalidVault,
    );
    require_keys_eq!(
        ctx.accounts.user_token_account.mint,
        vault.token_mint,
        OrderbookError::InvalidVault,
    );

    let cpi_accounts = Transfer {
        from: ctx.accounts.user_token_account.to_account_info(),
        to: ctx.accounts.vault_token_account.to_account_info(),
        authority: ctx.accounts.user.to_account_info(),
    };
    token::transfer(
        CpiContext::new(ctx.accounts.token_program.to_account_info(), cpi_accounts),
        amount,
    )?;

    {
        let mut balance_manager = ctx.accounts.balance_manager.load_mut()?;
        balance_manager.credit_free(side, amount);
    }
    vault.balance = vault
        .balance
        .checked_add(amount)
        .ok_or(OrderbookError::ArithmeticOverflow)?;

    emit!(DepositEvent {
        market: market_key,
        user: ctx.accounts.user.key(),
        side,
        amount,
    });

    Ok(())
}
