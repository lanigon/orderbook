use anchor_lang::prelude::*;
use anchor_spl::token::{self, Transfer};

use crate::contexts::Withdraw;
use crate::error::OrderbookError;
use crate::event::WithdrawEvent;
use crate::state::orderbook::Side;

pub fn withdraw_funds(ctx: Context<Withdraw>, side: Side, amount: u64) -> Result<()> {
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

    {
        let mut balance_manager = ctx.accounts.balance_manager.load_mut()?;
        balance_manager.debit_free(side, amount)?;
    }
    vault.balance = vault
        .balance
        .checked_sub(amount)
        .ok_or(OrderbookError::ArithmeticOverflow)?;

    let seed_label: &'static [u8] = match side {
        Side::Bid => b"quote",
        Side::Ask => b"base",
    };
    let bump_slice = &[vault.bump];
    let signer_seeds: &[&[u8]] = &[b"vault", market_key.as_ref(), seed_label, bump_slice];

    let cpi_accounts = Transfer {
        from: ctx.accounts.vault_token_account.to_account_info(),
        to: ctx.accounts.user_token_account.to_account_info(),
        authority: vault.to_account_info(),
    };
    token::transfer(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.to_account_info(),
            cpi_accounts,
            &[signer_seeds],
        ),
        amount,
    )?;

    emit!(WithdrawEvent {
        market: market_key,
        user: ctx.accounts.user.key(),
        side,
        amount,
    });

    Ok(())
}
