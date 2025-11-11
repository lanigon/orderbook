use anchor_lang::{prelude::*, zero_copy};

use super::node::NULL;

#[zero_copy]
pub struct Order {
    pub order_id: u128,
    pub owner: Pubkey,
    pub qty: u64,
    pub next: u32,
    pub prev: u32,
    pub gen: u32,
    pub reserved: u32,
    pub expiration: i64,
}

impl Order {
    pub fn clear(&mut self) {
        self.order_id = 0;
        self.owner = Pubkey::default();
        self.qty = 0;
        self.next = NULL;
        self.prev = NULL;
        self.gen = self.gen.wrapping_add(1);
        self.reserved = 0;
        self.expiration = 0;
    }

    #[inline]
    pub fn is_free(&self) -> bool {
        self.order_id == 0 && self.qty == 0
    }

    pub fn set(&mut self, owner: Pubkey, qty: u64, order_id: u128, expiration: i64) {
        self.owner = owner;
        self.qty = qty;
        self.order_id = order_id;
        self.next = NULL;
        self.prev = NULL;
        self.reserved = 0;
        self.expiration = expiration;
    }
}
