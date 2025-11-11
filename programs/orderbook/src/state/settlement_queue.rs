use anchor_lang::prelude::*;
use bytemuck::{Pod, Zeroable};

use super::orderbook::Side;
use crate::error::OrderbookError;

pub const SETTLEMENT_QUEUE_CAPACITY: usize = 16;

pub const EVENT_TYPE_FILL: u8 = 0;
pub const EVENT_TYPE_EXPIRE: u8 = 1;

#[repr(C)]
#[derive(Copy, Clone, AnchorSerialize, AnchorDeserialize)]
pub struct FillEvent {
    pub owner: [u8; 32],
    pub order_id: u128,
    pub base_qty: u64,
    pub quote_qty: u64,
    pub side: u8,
    pub event_type: u8,
    pub reserved: [u8; 6],
}

impl Default for FillEvent {
    fn default() -> Self {
        Self {
            owner: [0; 32],
            order_id: 0,
            base_qty: 0,
            quote_qty: 0,
            side: 0,
            event_type: EVENT_TYPE_FILL,
            reserved: [0; 6],
        }
    }
}

impl FillEvent {
    pub fn new(side: Side, owner: Pubkey, base_qty: u64, quote_qty: u64, order_id: u128) -> Self {
        Self {
            owner: owner.to_bytes(),
            order_id,
            base_qty,
            quote_qty,
            side: side.to_bit(),
            event_type: EVENT_TYPE_FILL,
            reserved: [0; 6],
        }
    }

    pub fn new_expiration(
        side: Side,
        owner: Pubkey,
        base_qty: u64,
        quote_qty: u64,
        order_id: u128,
    ) -> Self {
        Self {
            owner: owner.to_bytes(),
            order_id,
            base_qty,
            quote_qty,
            side: side.to_bit(),
            event_type: EVENT_TYPE_EXPIRE,
            reserved: [0; 6],
        }
    }

    pub fn owner(&self) -> Pubkey {
        Pubkey::new_from_array(self.owner)
    }

    pub fn is_expiration(&self) -> bool {
        self.event_type == EVENT_TYPE_EXPIRE
    }
}

unsafe impl Zeroable for FillEvent {}
unsafe impl Pod for FillEvent {}

#[account(zero_copy)]
#[repr(C)]
pub struct SettlementQueue {
    pub head: u16,
    pub tail: u16,
    pub count: u16,
    pub _reserved: u16,
    pub _padding: [u8; 8],
    pub events: [FillEvent; SETTLEMENT_QUEUE_CAPACITY],
}

impl Default for SettlementQueue {
    fn default() -> Self {
        let mut queue = Self {
            head: 0,
            tail: 0,
            count: 0,
            _reserved: 0,
            _padding: [0; 8],
            events: [FillEvent::default(); SETTLEMENT_QUEUE_CAPACITY],
        };
        queue.init();
        queue
    }
}

impl SettlementQueue {
    pub const fn space() -> usize {
        core::mem::size_of::<Self>()
    }

    pub fn init(&mut self) {
        self.head = 0;
        self.tail = 0;
        self.count = 0;
        self._reserved = 0;
        self._padding = [0; 8];
        self.events = [FillEvent::default(); SETTLEMENT_QUEUE_CAPACITY];
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn push(&mut self, event: FillEvent) -> Result<()> {
        require!(
            (self.count as usize) < SETTLEMENT_QUEUE_CAPACITY,
            OrderbookError::SettlementQueueFull
        );
        self.events[self.tail as usize] = event;
        self.tail = ((self.tail as usize + 1) % SETTLEMENT_QUEUE_CAPACITY) as u16;
        self.count = self
            .count
            .checked_add(1)
            .ok_or(OrderbookError::ArithmeticOverflow)?;
        Ok(())
    }

    pub fn pop(&mut self) -> Option<FillEvent> {
        if self.is_empty() {
            return None;
        }
        let event = self.events[self.head as usize];
        self.head = ((self.head as usize + 1) % SETTLEMENT_QUEUE_CAPACITY) as u16;
        self.count -= 1;
        Some(event)
    }
}
