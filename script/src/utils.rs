use std::{path::PathBuf, rc::Rc, str::FromStr};

use anchor_client::solana_sdk::{
    commitment_config::CommitmentConfig,
    instruction::Instruction,
    pubkey::Pubkey,
    signature::{read_keypair_file, Keypair},
    signer::Signer,
    transaction::Transaction,
};
use anchor_client::{Client, Cluster, Program};
use anyhow::{anyhow, Result};
use dirs::home_dir;

use crate::types::{deserialize_with_discriminator, Market, Vault};

const PROGRAM_ID: &str = "6undK4QXVLXr7Y9zTMCQfiVfdfskHCTDjvhejMAnyYV1";

pub type AnchorProgram = Program<Rc<Keypair>>;

pub fn program_id() -> Pubkey {
    Pubkey::from_str(PROGRAM_ID).expect("invalid program id")
}

pub fn connect(cluster: Cluster, payer: Rc<Keypair>) -> Result<AnchorProgram> {
    let client = Client::new_with_options(cluster, payer, CommitmentConfig::processed());
    let program = client.program(program_id())?;
    Ok(program)
}

pub fn load_keypair(path: &PathBuf) -> Result<Rc<Keypair>> {
    let resolved = expand_tilde(path);
    let keypair = read_keypair_file(&resolved)
        .map_err(|e| anyhow!("failed to read keypair at {}: {e}", resolved.display()))?;
    Ok(Rc::new(keypair))
}

fn expand_tilde(path: &PathBuf) -> PathBuf {
    let raw = path.to_string_lossy();
    if raw == "~" {
        if let Some(home) = home_dir() {
            return home;
        }
    } else if let Some(stripped) = raw.strip_prefix("~/") {
        if let Some(home) = home_dir() {
            return home.join(stripped);
        }
    }
    path.clone()
}

pub fn parse_pubkey(value: &str) -> Result<Pubkey> {
    Pubkey::from_str(value).map_err(|e| anyhow!("invalid pubkey '{}': {e}", value))
}

pub fn send_instruction(
    program: &AnchorProgram,
    payer: &Rc<Keypair>,
    instruction: Instruction,
) -> Result<()> {
    let rpc = program.rpc();
    let recent_blockhash = rpc.get_latest_blockhash()?;
    let tx = Transaction::new_signed_with_payer(
        &[instruction],
        Some(&payer.pubkey()),
        &[payer.as_ref()],
        recent_blockhash,
    );
    let sig = rpc.send_and_confirm_transaction(&tx)?;
    println!("signature: {}", sig);
    Ok(())
}

pub fn fetch_market(program: &AnchorProgram, key: Pubkey) -> Result<Market> {
    let data = program.rpc().get_account_data(&key)?;
    deserialize_with_discriminator::<Market>(&data)
        .map_err(|e| anyhow!("failed to decode market {key}: {e}"))
}

pub fn fetch_vault(program: &AnchorProgram, key: Pubkey) -> Result<Vault> {
    let data = program.rpc().get_account_data(&key)?;
    deserialize_with_discriminator::<Vault>(&data)
        .map_err(|e| anyhow!("failed to decode vault {key}: {e}"))
}
