use anchor_client::solana_sdk::{hash::hashv, pubkey::Pubkey};
use anchor_lang::prelude::{AnchorDeserialize, AnchorSerialize};
use anyhow::Result;

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug)]
pub enum Side {
    Bid,
    Ask,
}

#[derive(AnchorSerialize, AnchorDeserialize, Debug, Clone)]
pub struct Market {
    pub version: u8,
    pub bump: u8,
    pub _padding: [u8; 6],
    pub market_id: [u8; 32],
    pub authority: Pubkey,
    pub bids_book: Pubkey,
    pub asks_book: Pubkey,
    pub base_vault: Pubkey,
    pub quote_vault: Pubkey,
    pub settlement_queue: Pubkey,
    pub sequence: u64,
    pub base_decimals: u8,
    pub quote_decimals: u8,
    pub maker_fee_bps: u16,
    pub taker_fee_bps: u16,
    pub reserved: [u8; 10],
}

#[derive(AnchorSerialize, AnchorDeserialize, Debug, Clone)]
pub struct Vault {
    pub version: u8,
    pub bump: u8,
    pub side: u8,
    pub padding: [u8; 5],
    pub market: Pubkey,
    pub token_mint: Pubkey,
    pub token_account: Pubkey,
    pub balance: u64,
}

#[derive(AnchorSerialize)]
pub struct PlaceLimitIx {
    pub side: Side,
    pub price: u64,
    pub quantity: u64,
    pub expiry_seconds: u64,
}

#[derive(AnchorSerialize)]
pub struct TransferIx {
    pub side: Side,
    pub amount: u64,
}

#[derive(AnchorSerialize)]
pub struct SettleIx {
    pub limit: u64,
}

pub struct InstructionBuilder<'a> {
    name: &'a str,
}

impl<'a> InstructionBuilder<'a> {
    pub fn new(name: &'a str) -> Self {
        Self { name }
    }

    pub fn serialize<T: AnchorSerialize>(self, payload: &T) -> Result<Vec<u8>> {
        let mut data = Vec::with_capacity(64);
        data.extend_from_slice(&sighash(self.name));
        data.extend_from_slice(&payload.try_to_vec()?);
        Ok(data)
    }
}

pub fn sighash(name: &str) -> [u8; 8] {
    let hash = hashv(&[b"global", name.as_bytes()]);
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&hash.to_bytes()[..8]);
    bytes
}

pub fn deserialize_with_discriminator<T: AnchorDeserialize>(data: &[u8]) -> Result<T> {
    if data.len() < 8 {
        return Err(anchor_lang::error::Error::from(
            anchor_lang::error::ErrorCode::AccountDidNotSerialize,
        )
        .into());
    }
    let mut slice = &data[8..];
    Ok(T::deserialize(&mut slice)?)
}
