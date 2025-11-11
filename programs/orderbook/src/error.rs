use anchor_lang::prelude::*;

#[error_code]
pub enum OrderbookError {
    #[msg("Quantity must be greater than zero")]
    InvalidQuantity,
    #[msg("Price must be greater than zero")]
    InvalidPrice,
    #[msg("Order book is out of free nodes")]
    NoFreeNode,
    #[msg("Order book is out of free orders")]
    NoFreeOrder,
    #[msg("Order not found")]
    OrderNotFound,
    #[msg("Price level not found")]
    PriceLevelNotFound,
    #[msg("Attempted to operate on a non-leaf node as if it were a leaf")]
    InvalidLeafAccess,
    #[msg("Order book side mismatch")]
    SideMismatch,
    #[msg("Arithmetic overflow detected")]
    ArithmeticOverflow,
    #[msg("Order owner mismatch")]
    OrderOwnerMismatch,
    #[msg("Functionality not yet implemented")]
    NotImplemented,
    #[msg("Required PDA bump missing from context")]
    MissingBump,
    #[msg("Too many open orders for this balance manager")]
    OpenOrdersFull,
    #[msg("Order not tracked by balance manager")]
    OrderNotManaged,
    #[msg("Balance manager does not have enough free balance")]
    InsufficientBalance,
    #[msg("Fill quantity exceeds remaining order size")]
    FillTooLarge,
    #[msg("Vault account does not match the requested market side")]
    InvalidVault,
    #[msg("Settlement queue is full")]
    SettlementQueueFull,
    #[msg("Invalid expiration interval")]
    InvalidExpiration,
    #[msg("Market PDA derivation mismatch")]
    MarketPdaMismatch,
    #[msg("Market-linked account mismatch")]
    MarketAccountMismatch,
    #[msg("Balance manager owner/market mismatch")]
    BalanceManagerMismatch,
}
