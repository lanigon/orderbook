use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};

use crate::state::{
    balance_manager::BalanceManager, market::Market, orderbook::Book,
    settlement_queue::SettlementQueue, vault::Vault,
};

#[derive(Accounts)]
#[instruction(market_id: [u8; 32])]
pub struct InitMarket<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    #[account(
        init,
        payer = payer,
        space = Market::space(),
        seeds = [b"market", market_id.as_ref()],
        bump
    )]
    pub market: AccountLoader<'info, Market>,
    #[account(
        init,
        payer = payer,
        space = 8 + Book::space(),
        seeds = [b"book", market.key().as_ref(), b"bids"],
        bump
    )]
    pub bids_book: AccountLoader<'info, Book>,
    #[account(
        init,
        payer = payer,
        space = 8 + Book::space(),
        seeds = [b"book", market.key().as_ref(), b"asks"],
        bump
    )]
    pub asks_book: AccountLoader<'info, Book>,
    #[account(
        init,
        payer = payer,
        space = Vault::LEN,
        seeds = [b"vault", market.key().as_ref(), b"base"],
        bump
    )]
    pub base_vault: Account<'info, Vault>,
    #[account(
        init,
        payer = payer,
        space = Vault::LEN,
        seeds = [b"vault", market.key().as_ref(), b"quote"],
        bump
    )]
    pub quote_vault: Account<'info, Vault>,
    #[account(
        init,
        payer = payer,
        space = 8 + SettlementQueue::space(),
        seeds = [b"settlement-queue", market.key().as_ref()],
        bump
    )]
    pub settlement_queue: AccountLoader<'info, SettlementQueue>,
    pub base_mint: Account<'info, Mint>,
    pub quote_mint: Account<'info, Mint>,
    #[account(
        mut,
        constraint = base_vault_token_account.owner == base_vault.key(),
        constraint = base_vault_token_account.mint == base_mint.key(),
    )]
    pub base_vault_token_account: Account<'info, TokenAccount>,
    #[account(
        mut,
        constraint = quote_vault_token_account.owner == quote_vault.key(),
        constraint = quote_vault_token_account.mint == quote_mint.key(),
    )]
    pub quote_vault_token_account: Account<'info, TokenAccount>,
    pub system_program: Program<'info, System>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct PlaceLimit<'info> {
    #[account(mut)]
    pub trader: Signer<'info>,
    #[account(mut)]
    pub market: AccountLoader<'info, Market>,
    #[account(mut)]
    pub bids_book: AccountLoader<'info, Book>,
    #[account(mut)]
    pub asks_book: AccountLoader<'info, Book>,
    #[account(mut)]
    pub balance_manager: AccountLoader<'info, BalanceManager>,
    #[account(mut)]
    pub settlement_queue: AccountLoader<'info, SettlementQueue>,
}

#[derive(Accounts)]
pub struct CancelLimit<'info> {
    #[account(mut)]
    pub trader: Signer<'info>,
    #[account(mut)]
    pub market: AccountLoader<'info, Market>,
    #[account(mut)]
    pub bids_book: AccountLoader<'info, Book>,
    #[account(mut)]
    pub asks_book: AccountLoader<'info, Book>,
    #[account(mut)]
    pub balance_manager: AccountLoader<'info, BalanceManager>,
}

#[derive(Accounts)]
pub struct Settle<'info> {
    #[account(mut)]
    pub market: AccountLoader<'info, Market>,
    #[account(mut)]
    pub settlement_queue: AccountLoader<'info, SettlementQueue>,
}

#[derive(Accounts)]
pub struct Deposit<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(mut)]
    pub market: AccountLoader<'info, Market>,
    #[account(mut)]
    pub balance_manager: AccountLoader<'info, BalanceManager>,
    #[account(mut, constraint = vault.market == market.key())]
    pub vault: Account<'info, Vault>,
    #[account(mut, address = vault.token_account)]
    pub vault_token_account: Account<'info, TokenAccount>,
    #[account(
        mut,
        constraint = user_token_account.owner == user.key(),
        constraint = user_token_account.mint == vault.token_mint,
    )]
    pub user_token_account: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct Withdraw<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(mut)]
    pub market: AccountLoader<'info, Market>,
    #[account(mut)]
    pub balance_manager: AccountLoader<'info, BalanceManager>,
    #[account(mut, constraint = vault.market == market.key())]
    pub vault: Account<'info, Vault>,
    #[account(mut, address = vault.token_account)]
    pub vault_token_account: Account<'info, TokenAccount>,
    #[account(
        mut,
        constraint = user_token_account.owner == user.key(),
        constraint = user_token_account.mint == vault.token_mint,
    )]
    pub user_token_account: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
}

impl<'info> PlaceLimit<'info> {
    pub fn validate(&self) -> Result<()> {
        let market_info = self.market.to_account_info();
        {
            let market = self.market.load()?;
            market.assert_derivation(&market_info)?;
            market.assert_books(
                &self.bids_book.to_account_info(),
                &self.asks_book.to_account_info(),
            )?;
            market.assert_settlement_queue(&self.settlement_queue.to_account_info())?;
        }
        {
            let manager = self.balance_manager.load()?;
            manager.assert_owner_market(self.trader.key(), self.market.key())?;
        }
        Ok(())
    }
}

impl<'info> CancelLimit<'info> {
    pub fn validate(&self) -> Result<()> {
        let market_info = self.market.to_account_info();
        {
            let market = self.market.load()?;
            market.assert_derivation(&market_info)?;
            market.assert_books(
                &self.bids_book.to_account_info(),
                &self.asks_book.to_account_info(),
            )?;
        }
        {
            let manager = self.balance_manager.load()?;
            manager.assert_owner_market(self.trader.key(), self.market.key())?;
        }
        Ok(())
    }
}

impl<'info> Deposit<'info> {
    pub fn validate(&self) -> Result<()> {
        let market_info = self.market.to_account_info();
        {
            let market = self.market.load()?;
            market.assert_derivation(&market_info)?;
        }
        {
            let manager = self.balance_manager.load()?;
            manager.assert_owner_market(self.user.key(), self.market.key())?;
        }
        Ok(())
    }
}

impl<'info> Withdraw<'info> {
    pub fn validate(&self) -> Result<()> {
        let market_info = self.market.to_account_info();
        {
            let market = self.market.load()?;
            market.assert_derivation(&market_info)?;
        }
        {
            let manager = self.balance_manager.load()?;
            manager.assert_owner_market(self.user.key(), self.market.key())?;
        }
        Ok(())
    }
}

impl<'info> Settle<'info> {
    pub fn validate(&self) -> Result<()> {
        let market_info = self.market.to_account_info();
        let market = self.market.load()?;
        market.assert_derivation(&market_info)?;
        market.assert_settlement_queue(&self.settlement_queue.to_account_info())?;
        Ok(())
    }
}
