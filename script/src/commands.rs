use std::rc::Rc;

use anchor_client::solana_sdk::{
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    signature::Keypair,
    signer::Signer,
};
use anyhow::Result;
use spl_token::ID as TOKEN_PROGRAM_ID;

use crate::types::{InstructionBuilder, PlaceLimitIx, SettleIx, Side, TransferIx};
use crate::utils::{fetch_market, fetch_vault, program_id, send_instruction, AnchorProgram};

const PLACE_LIMIT_IX: &str = "place_limit_order";
const DEPOSIT_IX: &str = "deposit";
const WITHDRAW_IX: &str = "withdraw";
const SETTLE_IX: &str = "settle";

pub fn place_limit(
    program: &AnchorProgram,
    payer: &Rc<Keypair>,
    market: Pubkey,
    balance_manager: Pubkey,
    side: Side,
    price: u64,
    quantity: u64,
    expiry_seconds: u64,
) -> Result<()> {
    let market_state = fetch_market(program, market)?;

    let data = InstructionBuilder::new(PLACE_LIMIT_IX).serialize(&PlaceLimitIx {
        side,
        price,
        quantity,
        expiry_seconds,
    })?;

    let accounts = vec![
        AccountMeta::new(payer.pubkey(), true),
        AccountMeta::new(market, false),
        AccountMeta::new(market_state.bids_book, false),
        AccountMeta::new(market_state.asks_book, false),
        AccountMeta::new(balance_manager, false),
        AccountMeta::new(market_state.settlement_queue, false),
    ];

    let instruction = Instruction {
        program_id: program_id(),
        accounts,
        data,
    };
    send_instruction(program, payer, instruction)
}

pub fn deposit(
    program: &AnchorProgram,
    payer: &Rc<Keypair>,
    market: Pubkey,
    balance_manager: Pubkey,
    side: Side,
    user_token_account: Pubkey,
    amount: u64,
) -> Result<()> {
    let market_state = fetch_market(program, market)?;
    let vault_key = match side {
        Side::Bid => market_state.quote_vault,
        Side::Ask => market_state.base_vault,
    };
    let vault = fetch_vault(program, vault_key)?;

    let data = InstructionBuilder::new(DEPOSIT_IX).serialize(&TransferIx { side, amount })?;

    let accounts = vec![
        AccountMeta::new(payer.pubkey(), true),
        AccountMeta::new(market, false),
        AccountMeta::new(balance_manager, false),
        AccountMeta::new(vault_key, false),
        AccountMeta::new(vault.token_account, false),
        AccountMeta::new(user_token_account, false),
        AccountMeta::new_readonly(TOKEN_PROGRAM_ID, false),
    ];

    let instruction = Instruction {
        program_id: program_id(),
        accounts,
        data,
    };
    send_instruction(program, payer, instruction)
}

pub fn withdraw(
    program: &AnchorProgram,
    payer: &Rc<Keypair>,
    market: Pubkey,
    balance_manager: Pubkey,
    side: Side,
    user_token_account: Pubkey,
    amount: u64,
) -> Result<()> {
    let market_state = fetch_market(program, market)?;
    let vault_key = match side {
        Side::Bid => market_state.quote_vault,
        Side::Ask => market_state.base_vault,
    };
    let vault = fetch_vault(program, vault_key)?;

    let data = InstructionBuilder::new(WITHDRAW_IX).serialize(&TransferIx { side, amount })?;

    let accounts = vec![
        AccountMeta::new(payer.pubkey(), true),
        AccountMeta::new(market, false),
        AccountMeta::new(balance_manager, false),
        AccountMeta::new(vault_key, false),
        AccountMeta::new(vault.token_account, false),
        AccountMeta::new(user_token_account, false),
        AccountMeta::new_readonly(TOKEN_PROGRAM_ID, false),
    ];

    let instruction = Instruction {
        program_id: program_id(),
        accounts,
        data,
    };
    send_instruction(program, payer, instruction)
}

pub fn settle(
    program: &AnchorProgram,
    payer: &Rc<Keypair>,
    market: Pubkey,
    settlement_queue: Pubkey,
    balance_managers: &[Pubkey],
    limit: u64,
) -> Result<()> {
    let data = InstructionBuilder::new(SETTLE_IX).serialize(&SettleIx { limit })?;

    let mut accounts = vec![
        AccountMeta::new(market, false),
        AccountMeta::new(settlement_queue, false),
    ];
    accounts.extend(
        balance_managers
            .iter()
            .map(|key| AccountMeta::new(*key, false)),
    );

    let instruction = Instruction {
        program_id: program_id(),
        accounts,
        data,
    };
    send_instruction(program, payer, instruction)
}
