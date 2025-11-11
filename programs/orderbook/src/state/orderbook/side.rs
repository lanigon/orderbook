use anchor_lang::prelude::*;

use crate::error::OrderbookError;

#[derive(
    AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord,
)]
pub enum Side {
    Bid,
    Ask,
}

impl Side {
    pub const fn to_bit(self) -> u8 {
        match self {
            Side::Bid => 0,
            Side::Ask => 1,
        }
    }

    pub fn from_bit(bit: u8) -> Result<Self> {
        match bit {
            0 => Ok(Side::Bid),
            1 => Ok(Side::Ask),
            _ => err!(OrderbookError::SideMismatch),
        }
    }

    pub const fn price_key(self, price: u64) -> u128 {
        match self {
            Side::Bid => (u64::MAX - price) as u128,
            Side::Ask => price as u128,
        }
    }

    pub const fn restore_price(self, key: u128) -> u64 {
        match self {
            Side::Bid => u64::MAX - key as u64,
            Side::Ask => key as u64,
        }
    }

    pub const fn opposite(self) -> Side {
        match self {
            Side::Bid => Side::Ask,
            Side::Ask => Side::Bid,
        }
    }
}
