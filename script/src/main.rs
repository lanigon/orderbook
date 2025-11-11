mod commands;
mod types;
mod utils;

use anchor_client::Cluster;
use anyhow::Result;
use std::str::FromStr;

fn main() -> Result<()> {

    let cluster = Cluster::from_str("localnet")?;
    let keypair_path = std::path::PathBuf::from("~/.config/solana/id.json");
    let payer = utils::load_keypair(&keypair_path)?;
    let _program = utils::connect(cluster, payer.clone())?;

    // commands::place_limit(
    //     &program,
    //     &payer,
    //     market_pubkey,
    //     balance_manager_pubkey,
    //     Side::Bid,
    //     100,
    //     1,
    //     0,
    // )?;

    // commands::deposit(
    //     &program,
    //     &payer,
    //     market_pubkey,
    //     balance_manager_pubkey,
    //     Side::Bid,
    //     user_token_account_pubkey,
    //     1_000,
    // )?;

    // commands::withdraw(
    //     &program,
    //     &payer,
    //     market_pubkey,
    //     balance_manager_pubkey,
    //     Side::Ask,
    //     user_token_account_pubkey,
    //     500,
    // )?;

    Ok(())
}
