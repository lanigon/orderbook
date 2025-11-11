use anchor_lang::prelude::*;

use crate::contexts::Settle;
use crate::error::OrderbookError;
use crate::state::{balance_manager::BalanceManager, orderbook::Side};
use core::mem;

pub fn settle_fills(
    ctx: Context<Settle>,
    manager_accounts: Vec<AccountInfo>,
    limit: u64,
) -> Result<()> {
    ctx.accounts.validate()?;
    if limit == 0 {
        return Ok(());
    }

    let market_key = ctx.accounts.market.key();
    let leaked_accounts: &'static [AccountInfo<'static>] = unsafe {
        let slice = manager_accounts.into_boxed_slice();

        mem::transmute::<&[AccountInfo<'_>], &'static [AccountInfo<'static>]>(Box::leak(slice))
    };
    let mut manager_loaders: Vec<AccountLoader<BalanceManager>> =
        Vec::with_capacity(leaked_accounts.len());
    for account in leaked_accounts.iter() {
        manager_loaders.push(AccountLoader::try_from(account)?);
    }
    let mut processed = 0u64;
    loop {
        if processed >= limit {
            break;
        }

        let event = {
            let mut queue = ctx.accounts.settlement_queue.load_mut()?;
            match queue.pop() {
                Some(event) => event,
                None => break,
            }
        };

        processed = processed.saturating_add(1);
        let owner = event.owner();
        let side = Side::from_bit(event.side)?;
        let mut applied = false;
        for loader in manager_loaders.iter() {
            let matches = {
                let manager = loader.load()?;
                manager.user == owner && manager.market == market_key
            };
            if !matches {
                continue;
            }

            {
                let mut manager = loader.load_mut()?;
                if event.is_expiration() {
                    manager.handle_expired_order(side, event.base_qty, event.quote_qty, event.order_id);
                } else {
                    manager.apply_fill(side, event.base_qty, event.quote_qty);
                }
            }
            applied = true;
            break;
        }

        require!(applied, OrderbookError::BalanceManagerMismatch);
    }

    Ok(())
}
