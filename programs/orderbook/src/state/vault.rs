use anchor_lang::prelude::*;

pub const VAULT_VERSION: u8 = 1;

#[account]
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

impl Vault {
    pub const LEN: usize = 8  // discriminator
        + 1 // version
        + 1 // bump
        + 1 // side
        + 5 // padding
        + 32 // market
        + 32 // token_mint
        + 32 // token_account
        + 8; // balance

    pub fn init(
        &mut self,
        version: u8,
        bump: u8,
        side: u8,
        market: Pubkey,
        token_mint: Pubkey,
        token_account: Pubkey,
    ) {
        self.version = version;
        self.bump = bump;
        self.side = side;
        self.padding = [0; 5];
        self.market = market;
        self.token_mint = token_mint;
        self.token_account = token_account;
        self.balance = 0;
    }
}
