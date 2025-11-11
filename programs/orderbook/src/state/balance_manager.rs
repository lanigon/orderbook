use anchor_lang::{prelude::*, zero_copy};

use crate::error::OrderbookError;
use crate::state::orderbook::Side;

pub const MAX_OPEN_ORDERS: usize = 64;
const INVALID_OPEN_ORDER_SLOT: u8 = u8::MAX;

#[account(zero_copy)]
#[repr(C)]
pub struct BalanceManager {
    pub user: Pubkey,
    pub market: Pubkey,
    pub base_free: u64,
    pub base_locked: u64,
    pub quote_free: u64,
    pub quote_locked: u64,
    pub total_base_filled: u64,
    pub total_quote_filled: u64,
    pub open_orders: [u128; MAX_OPEN_ORDERS],
    pub open_order_next: [u8; MAX_OPEN_ORDERS],
    pub open_orders_count: u8,
    pub open_order_free_head: u8,
    pub padding: [u8; 14],
}

impl BalanceManager {
    pub const LEN: usize = 8 + core::mem::size_of::<BalanceManager>();

    pub fn init(&mut self, user: Pubkey, market: Pubkey) {
        self.user = user;
        self.market = market;
        self.base_free = 0;
        self.base_locked = 0;
        self.quote_free = 0;
        self.quote_locked = 0;
        self.total_base_filled = 0;
        self.total_quote_filled = 0;
        self.open_orders = [0; MAX_OPEN_ORDERS];
        self.open_order_next = [INVALID_OPEN_ORDER_SLOT; MAX_OPEN_ORDERS];
        self.init_open_order_freelist();
        self.open_orders_count = 0;
        self.padding = [0; 14];
    }

    pub fn assert_owner_market(&self, user: Pubkey, market: Pubkey) -> Result<()> {
        require!(
            self.user == user && self.market == market,
            OrderbookError::BalanceManagerMismatch
        );
        Ok(())
    }

    pub fn add_open_order(&mut self, order_id: u128) -> Result<()> {
        require!(
            self.open_orders_count < MAX_OPEN_ORDERS as u8,
            OrderbookError::OpenOrdersFull
        );
        let slot = self
            .take_open_order_slot()
            .ok_or(OrderbookError::OpenOrdersFull)?;
        self.open_orders[slot as usize] = order_id;
        self.open_orders_count = self.open_orders_count.saturating_add(1);
        Ok(())
    }

    pub fn remove_open_order(&mut self, order_id: u128) -> Result<()> {
        for (idx, stored) in self.open_orders.iter_mut().enumerate() {
            if *stored == order_id {
                *stored = 0;
                self.release_open_order_slot(idx as u8);
                self.open_orders_count = self.open_orders_count.saturating_sub(1);
                return Ok(());
            }
        }
        err!(OrderbookError::OrderNotManaged)
    }

    pub fn record_fill(&mut self, side: Side, base_delta: u64, quote_delta: u64) {
        match side {
            Side::Bid => {
                self.total_base_filled = self.total_base_filled.saturating_add(base_delta);
                self.quote_locked = self.quote_locked.saturating_sub(quote_delta);
            }
            Side::Ask => {
                self.total_quote_filled = self.total_quote_filled.saturating_add(quote_delta);
                self.base_locked = self.base_locked.saturating_sub(base_delta);
            }
        }
    }

    pub fn apply_fill(&mut self, side: Side, base_qty: u64, quote_qty: u64) {
        self.record_fill(side, base_qty, quote_qty);
        match side {
            Side::Bid => {
                self.base_free = self.base_free.saturating_add(base_qty);
            }
            Side::Ask => {
                self.quote_free = self.quote_free.saturating_add(quote_qty);
            }
        }
    }

    pub fn credit_free(&mut self, side: Side, amount: u64) {
        match side {
            Side::Bid => self.quote_free = self.quote_free.saturating_add(amount),
            Side::Ask => self.base_free = self.base_free.saturating_add(amount),
        }
    }

    pub fn debit_free(&mut self, side: Side, amount: u64) -> Result<()> {
        match side {
            Side::Bid => {
                require!(
                    self.quote_free >= amount,
                    OrderbookError::InsufficientBalance
                );
                self.quote_free = self.quote_free.saturating_sub(amount);
            }
            Side::Ask => {
                require!(
                    self.base_free >= amount,
                    OrderbookError::InsufficientBalance
                );
                self.base_free = self.base_free.saturating_sub(amount);
            }
        }
        Ok(())
    }

    pub fn handle_expired_order(
        &mut self,
        side: Side,
        base_qty: u64,
        quote_qty: u64,
        order_id: u128,
    ) {
        let _ = self.remove_open_order(order_id);
        match side {
            Side::Bid => {
                self.quote_locked = self.quote_locked.saturating_sub(quote_qty);
                self.quote_free = self.quote_free.saturating_add(quote_qty);
            }
            Side::Ask => {
                self.base_locked = self.base_locked.saturating_sub(base_qty);
                self.base_free = self.base_free.saturating_add(base_qty);
            }
        }
    }

    fn init_open_order_freelist(&mut self) {
        if MAX_OPEN_ORDERS == 0 {
            self.open_order_free_head = INVALID_OPEN_ORDER_SLOT;
            return;
        }
        for (idx, next) in self.open_order_next.iter_mut().enumerate() {
            *next = if idx + 1 < MAX_OPEN_ORDERS {
                (idx + 1) as u8
            } else {
                INVALID_OPEN_ORDER_SLOT
            };
        }
        self.open_order_free_head = 0;
    }

    fn take_open_order_slot(&mut self) -> Option<u8> {
        let head = self.open_order_free_head;
        if head == INVALID_OPEN_ORDER_SLOT {
            return None;
        }
        self.open_order_free_head = self.open_order_next[head as usize];
        self.open_order_next[head as usize] = INVALID_OPEN_ORDER_SLOT;
        Some(head)
    }

    fn release_open_order_slot(&mut self, slot: u8) {
        let idx = slot as usize;
        self.open_order_next[idx] = self.open_order_free_head;
        self.open_order_free_head = slot;
    }
}
