use std::{fs, path::PathBuf};

use anchor_lang::{prelude::Pubkey, Discriminator, ToAccountMetas};
use litesvm::LiteSVM;
use orderbook::state::{
    balance_manager::{BalanceManager, MAX_OPEN_ORDERS},
    market::Market,
    orderbook::Book,
    settlement_queue::SettlementQueue,
};
use orderbook::Side;
use solana_account::Account;
use solana_instruction::{
    account_meta::AccountMeta as RuntimeAccountMeta, Instruction as RuntimeInstruction,
};
use solana_keypair::Keypair;
use solana_pubkey::Pubkey as RuntimePubkey;
use solana_signer::Signer;
use solana_transaction::Transaction;

const ORDERBOOK_SO_ENV: &str = "ORDERBOOK_BPF_PATH";

#[test]
fn litesvm_place_and_match_reports_compute_units() {
    let mut svm = LiteSVM::new();

    let program_runtime = to_runtime_pubkey(orderbook::ID);
    let program_bytes = read_program_binary();
    svm.add_program(program_runtime, &program_bytes)
        .expect("failed to load orderbook program");

    let authority = Keypair::new();
    let bid_trader = Keypair::new();
    let ask_trader = Keypair::new();

    for kp in [&authority, &bid_trader, &ask_trader] {
        svm.airdrop(&kp.pubkey(), 1_000_000_000)
            .expect("airdrop failed");
    }

    let anchor_bid_trader = to_anchor_pubkey(bid_trader.pubkey());
    let anchor_ask_trader = to_anchor_pubkey(ask_trader.pubkey());

    let market_id = [7u8; 32];
    let fixture = setup_market_accounts(&mut svm, market_id);

    let anchor_bid_manager = create_balance_manager_account(
        &mut svm,
        anchor_bid_trader,
        fixture.market_key,
    );
    let anchor_ask_manager = create_balance_manager_account(
        &mut svm,
        anchor_ask_trader,
        fixture.market_key,
    );

    let initialized_market = {
        let account = svm
            .get_account(&to_runtime_pubkey(fixture.market_key))
            .expect("market account missing after initialization");
        deserialize_zero_copy_account::<Market>(&account.data, Market::DISCRIMINATOR)
    };
    let (derived_market_key, derived_bump) = Pubkey::find_program_address(
        &[b"market", initialized_market.market_id.as_ref()],
        &orderbook::ID,
    );
    assert_eq!(
        derived_market_key, fixture.market_key,
        "derived market PDA mismatch"
    );
    assert_eq!(
        derived_bump, initialized_market.bump,
        "market bump mismatch"
    );
    assert_eq!(
        initialized_market.settlement_queue,
        fixture.settlement_queue_key
    );

    let place_bid_ix = to_runtime_instruction(
        orderbook::accounts::PlaceLimit {
            trader: anchor_bid_trader,
            market: fixture.market_key,
            bids_book: fixture.bids_book_key,
            asks_book: fixture.asks_book_key,
            balance_manager: anchor_bid_manager,
            settlement_queue: fixture.settlement_queue_key,
        },
        orderbook::instruction::PlaceLimitOrder {
            side: Side::Bid,
            price: 110,
            quantity: 5,
            expiry_seconds: 0,
        },
    );
    let bid_meta = svm
        .send_transaction(Transaction::new_signed_with_payer(
            &[place_bid_ix],
            Some(&bid_trader.pubkey()),
            &[&bid_trader],
            svm.latest_blockhash(),
        ))
        .expect("bid order should succeed");

    let place_ask_ix = to_runtime_instruction(
        orderbook::accounts::PlaceLimit {
            trader: anchor_ask_trader,
            market: fixture.market_key,
            bids_book: fixture.bids_book_key,
            asks_book: fixture.asks_book_key,
            balance_manager: anchor_ask_manager,
            settlement_queue: fixture.settlement_queue_key,
        },
        orderbook::instruction::PlaceLimitOrder {
            side: Side::Ask,
            price: 100,
            quantity: 5,
            expiry_seconds: 0,
        },
    );
    let ask_meta = svm
        .send_transaction(Transaction::new_signed_with_payer(
            &[place_ask_ix],
            Some(&ask_trader.pubkey()),
            &[&ask_trader],
            svm.latest_blockhash(),
        ))
        .expect("ask order should succeed");

    let market_account = svm
        .get_account(&to_runtime_pubkey(fixture.market_key))
        .expect("market account missing");
    let loaded_market =
        deserialize_zero_copy_account::<Market>(&market_account.data, Market::DISCRIMINATOR);
    assert_eq!(loaded_market.sequence, 2);

    let settlement_account = svm
        .get_account(&to_runtime_pubkey(fixture.settlement_queue_key))
        .expect("settlement queue account missing");
    let queue_state = deserialize_settlement_queue(&settlement_account.data);
    assert_eq!(
        queue_state.count, 1,
        "matching should trigger during placement"
    );

    assert!(bid_meta.compute_units_consumed > 0);
    assert!(ask_meta.compute_units_consumed > 0);
    let bid_cu = bid_meta.compute_units_consumed;
    let ask_cu = ask_meta.compute_units_consumed;
    assert!(bid_cu < 20_000, "unexpectedly high CU for bid: {bid_cu}");
    assert!(ask_cu < 20_000, "unexpectedly high CU for ask: {ask_cu}");

    println!(
        "bid CU {} ask CU {}",
        bid_meta.compute_units_consumed, ask_meta.compute_units_consumed,
    );
}

#[test]
fn litesvm_bulk_match_and_settle_refunds() {
    const TOTAL_ASKS: usize = 24;
    const FILLED_ORDERS: usize = 12;

    let mut svm = LiteSVM::new();
    let program_runtime = to_runtime_pubkey(orderbook::ID);
    let program_bytes = read_program_binary();
    svm.add_program(program_runtime, &program_bytes)
        .expect("failed to load orderbook program");

    let payer = Keypair::new();
    let bid_trader = Keypair::new();
    let ask_traders: Vec<Keypair> = (0..TOTAL_ASKS).map(|_| Keypair::new()).collect();
    for kp in std::iter::once(&payer).chain(std::iter::once(&bid_trader)).chain(ask_traders.iter()) {
        svm.airdrop(&kp.pubkey(), 1_000_000_000)
            .expect("airdrop failed");
    }

    let market_id = [9u8; 32];
    let fixture = setup_market_accounts(&mut svm, market_id);

    let anchor_bid_trader = to_anchor_pubkey(bid_trader.pubkey());
    let bid_manager = create_balance_manager_account(&mut svm, anchor_bid_trader, fixture.market_key);

    let mut ask_managers = Vec::with_capacity(TOTAL_ASKS);
    let mut ask_anchor_traders = Vec::with_capacity(TOTAL_ASKS);
    for trader in &ask_traders {
        let anchor_trader = to_anchor_pubkey(trader.pubkey());
        ask_anchor_traders.push(anchor_trader);
        ask_managers.push(create_balance_manager_account(
            &mut svm,
            anchor_trader,
            fixture.market_key,
        ));
    }

    let mut taker_qty: u64 = 0;
    let mut expected_quote_total: u64 = 0;
    for (idx, trader) in ask_traders.iter().enumerate() {
        let anchor_trader = ask_anchor_traders[idx];
        let quantity = (idx as u64 % 4) + 1;
        let price = 95 + (idx as u64);
        if idx < FILLED_ORDERS {
            taker_qty = taker_qty
                .checked_add(quantity)
                .expect("taker quantity overflow");
            let quote = quantity
                .checked_mul(price)
                .expect("quote overflow");
            expected_quote_total = expected_quote_total
                .checked_add(quote)
                .expect("quote total overflow");
        }

        let place_ix = to_runtime_instruction(
            orderbook::accounts::PlaceLimit {
                trader: anchor_trader,
                market: fixture.market_key,
                bids_book: fixture.bids_book_key,
                asks_book: fixture.asks_book_key,
                balance_manager: ask_managers[idx],
                settlement_queue: fixture.settlement_queue_key,
            },
            orderbook::instruction::PlaceLimitOrder {
                side: Side::Ask,
                price,
                quantity,
                expiry_seconds: 0,
            },
        );
        svm
            .send_transaction(Transaction::new_signed_with_payer(
                &[place_ix],
                Some(&trader.pubkey()),
                &[trader],
                svm.latest_blockhash(),
            ))
            .expect("ask placement should succeed");
    }

    let taker_ix = to_runtime_instruction(
        orderbook::accounts::PlaceLimit {
            trader: anchor_bid_trader,
            market: fixture.market_key,
            bids_book: fixture.bids_book_key,
            asks_book: fixture.asks_book_key,
            balance_manager: bid_manager,
            settlement_queue: fixture.settlement_queue_key,
        },
        orderbook::instruction::PlaceLimitOrder {
            side: Side::Bid,
            price: 200,
            quantity: taker_qty,
            expiry_seconds: 0,
        },
    );
    svm
        .send_transaction(Transaction::new_signed_with_payer(
            &[taker_ix],
            Some(&bid_trader.pubkey()),
            &[&bid_trader],
            svm.latest_blockhash(),
        ))
        .expect("bulk bid should succeed");

    let settlement_account = svm
        .get_account(&to_runtime_pubkey(fixture.settlement_queue_key))
        .expect("settlement queue missing");
    let queue_state = deserialize_settlement_queue(&settlement_account.data);
    let queue_event_count = queue_state.count as usize;
    assert_eq!(queue_event_count, FILLED_ORDERS);
    let queued_total = expected_quote_total;

    let mut settle_ix = to_runtime_instruction(
        orderbook::accounts::Settle {
            market: fixture.market_key,
            settlement_queue: fixture.settlement_queue_key,
        },
        orderbook::instruction::Settle {
            limit: FILLED_ORDERS as u64,
        },
    );
    settle_ix.accounts.extend(ask_managers.iter().map(|pk| RuntimeAccountMeta {
        pubkey: to_runtime_pubkey(*pk),
        is_signer: false,
        is_writable: true,
    }));
    svm
        .send_transaction(Transaction::new_signed_with_payer(
            &[settle_ix],
            Some(&payer.pubkey()),
            &[&payer],
            svm.latest_blockhash(),
        ))
        .expect("settle should succeed");

    let settlement_account = svm
        .get_account(&to_runtime_pubkey(fixture.settlement_queue_key))
        .expect("settlement queue should remain accessible");
    let queue_state = deserialize_settlement_queue(&settlement_account.data);
    assert_eq!(queue_state.count, 0);

    let mut credited_nonzero = 0usize;
    let mut credited_total = 0u64;
    for manager_key in ask_managers.iter() {
        let manager = read_balance_manager(&svm, *manager_key);
        if manager.quote_free > 0 {
            credited_nonzero += 1;
        }
        credited_total = credited_total.saturating_add(manager.quote_free);
    }
    assert_eq!(credited_nonzero, queue_event_count);
    assert_eq!(credited_total, queued_total);
}


fn to_runtime_instruction<A, D>(accounts: A, data: D) -> RuntimeInstruction
where
    A: ToAccountMetas,
    D: anchor_lang::InstructionData,
{
    let metas = accounts
        .to_account_metas(None)
        .into_iter()
        .map(to_runtime_meta)
        .collect();
    RuntimeInstruction {
        program_id: to_runtime_pubkey(orderbook::ID),
        accounts: metas,
        data: data.data(),
    }
}

fn set_program_account(svm: &mut LiteSVM, address: Pubkey, data: Vec<u8>) {
    set_program_account_with_owner(svm, address, data, orderbook::ID);
}

fn set_program_account_with_owner(
    svm: &mut LiteSVM,
    address: Pubkey,
    data: Vec<u8>,
    owner: Pubkey,
) {
    let lamports = svm.minimum_balance_for_rent_exemption(data.len());
    let account = Account {
        lamports,
        data,
        owner: to_runtime_pubkey(owner),
        executable: false,
        rent_epoch: 0,
    };
    svm.set_account(to_runtime_pubkey(address), account)
        .expect("failed to set account data");
}

fn serialize_zero_copy_account<T>(value: &T, discriminator: &[u8], space: usize) -> Vec<u8> {
    let mut data = vec![0u8; space];
    assert_eq!(discriminator.len(), 8);
    data[..8].copy_from_slice(discriminator);
    let struct_bytes = unsafe {
        std::slice::from_raw_parts((value as *const T) as *const u8, core::mem::size_of::<T>())
    };
    assert_eq!(space - 8, struct_bytes.len());
    data[8..].copy_from_slice(struct_bytes);
    data
}

fn deserialize_zero_copy_account<T>(data: &[u8], discriminator: &[u8]) -> T
where
    T: Copy,
{
    assert!(data.len() >= 8 + core::mem::size_of::<T>());
    assert_eq!(&data[..8], discriminator);
    let body = &data[8..8 + core::mem::size_of::<T>()];
    let mut out = core::mem::MaybeUninit::<T>::uninit();
    unsafe {
        std::ptr::copy_nonoverlapping(
            body.as_ptr(),
            out.as_mut_ptr() as *mut u8,
            core::mem::size_of::<T>(),
        );
        out.assume_init()
    }
}

fn serialize_book(book: &Book) -> Vec<u8> {
    let mut data = vec![0u8; 8 + Book::space()];
    data[..8].copy_from_slice(Book::DISCRIMINATOR);
    let bytes =
        unsafe { std::slice::from_raw_parts((book as *const Book) as *const u8, Book::space()) };
    data[8..].copy_from_slice(bytes);
    data
}

fn serialize_settlement_queue(queue: &SettlementQueue) -> Vec<u8> {
    let mut data = vec![0u8; 8 + SettlementQueue::space()];
    data[..8].copy_from_slice(SettlementQueue::DISCRIMINATOR);
    let bytes = unsafe {
        std::slice::from_raw_parts(
            (queue as *const SettlementQueue) as *const u8,
            SettlementQueue::space(),
        )
    };
    data[8..].copy_from_slice(bytes);
    data
}

fn deserialize_settlement_queue(data: &[u8]) -> SettlementQueue {
    assert!(data.len() >= 8 + SettlementQueue::space());
    assert_eq!(&data[..8], SettlementQueue::DISCRIMINATOR);
    let mut queue = std::mem::MaybeUninit::<SettlementQueue>::uninit();
    unsafe {
        std::ptr::copy_nonoverlapping(
            data[8..8 + SettlementQueue::space()].as_ptr(),
            queue.as_mut_ptr() as *mut u8,
            SettlementQueue::space(),
        );
        queue.assume_init()
    }
}

fn to_runtime_meta(
    meta: anchor_lang::solana_program::instruction::AccountMeta,
) -> RuntimeAccountMeta {
    RuntimeAccountMeta {
        pubkey: to_runtime_pubkey(meta.pubkey),
        is_signer: meta.is_signer,
        is_writable: meta.is_writable,
    }
}

fn to_runtime_pubkey(pk: Pubkey) -> RuntimePubkey {
    RuntimePubkey::new_from_array(pk.to_bytes())
}

fn to_anchor_pubkey(pk: RuntimePubkey) -> Pubkey {
    Pubkey::new_from_array(pk.to_bytes())
}

fn read_program_binary() -> Vec<u8> {
    if let Ok(path) = std::env::var(ORDERBOOK_SO_ENV) {
        return fs::read(PathBuf::from(path)).expect("failed to read program binary");
    }
    let default = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/deploy/orderbook.so");
    fs::read(&default).expect(
        "missing orderbook.so; run `anchor build` or set ORDERBOOK_BPF_PATH to the compiled program",
    )
}

struct MarketFixture {
    market_key: Pubkey,
    bids_book_key: Pubkey,
    asks_book_key: Pubkey,
    settlement_queue_key: Pubkey,
}

fn setup_market_accounts(svm: &mut LiteSVM, market_id: [u8; 32]) -> MarketFixture {
    let (market_key, market_bump) =
        Pubkey::find_program_address(&[b"market", &market_id], &orderbook::ID);
    let (bids_book_key, _) =
        Pubkey::find_program_address(&[b"book", market_key.as_ref(), b"bids"], &orderbook::ID);
    let (asks_book_key, _) =
        Pubkey::find_program_address(&[b"book", market_key.as_ref(), b"asks"], &orderbook::ID);
    let (base_vault_key, _) =
        Pubkey::find_program_address(&[b"vault", market_key.as_ref(), b"base"], &orderbook::ID);
    let (quote_vault_key, _) =
        Pubkey::find_program_address(&[b"vault", market_key.as_ref(), b"quote"], &orderbook::ID);
    let (settlement_queue_key, _) =
        Pubkey::find_program_address(&[b"settlement-queue", market_key.as_ref()], &orderbook::ID);

    let mut bids_book = Book::default();
    bids_book.init(Side::Bid);
    set_program_account(svm, bids_book_key, serialize_book(&bids_book));

    let mut asks_book = Book::default();
    asks_book.init(Side::Ask);
    set_program_account(svm, asks_book_key, serialize_book(&asks_book));

    let settlement_queue = SettlementQueue::default();
    set_program_account(
        svm,
        settlement_queue_key,
        serialize_settlement_queue(&settlement_queue),
    );

    let mut market_state = Market {
        bump: 0,
        _padding: [0; 7],
        market_id: [0; 32],
        bids_book: Pubkey::default(),
        asks_book: Pubkey::default(),
        base_vault: Pubkey::default(),
        quote_vault: Pubkey::default(),
        settlement_queue: Pubkey::default(),
        sequence: 0,
        base_decimals: 0,
        quote_decimals: 0,
        maker_fee_bps: 0,
        taker_fee_bps: 0,
        reserved: [0; 10],
    };
    market_state.init(
        market_bump,
        market_id,
        bids_book_key,
        asks_book_key,
        base_vault_key,
        quote_vault_key,
        5,
        8,
        settlement_queue_key,
    );
    market_state.base_decimals = 6;
    market_state.quote_decimals = 6;
    let market_data =
        serialize_zero_copy_account(&market_state, Market::DISCRIMINATOR, Market::space());
    set_program_account(svm, market_key, market_data);

    MarketFixture {
        market_key,
        bids_book_key,
        asks_book_key,
        settlement_queue_key,
    }
}

fn create_balance_manager_account(
    svm: &mut LiteSVM,
    user: Pubkey,
    market: Pubkey,
) -> Pubkey {
    let manager_key = Pubkey::new_unique();
    store_balance_manager_account(svm, manager_key, user, market);
    manager_key
}

fn store_balance_manager_account(
    svm: &mut LiteSVM,
    account_key: Pubkey,
    user: Pubkey,
    market: Pubkey,
) {
    let mut manager_state = BalanceManager {
        user: Pubkey::default(),
        market: Pubkey::default(),
        base_free: 0,
        base_locked: 0,
        quote_free: 0,
        quote_locked: 0,
        total_base_filled: 0,
        total_quote_filled: 0,
        open_orders: [0; MAX_OPEN_ORDERS],
        open_order_next: [0; MAX_OPEN_ORDERS],
        open_orders_count: 0,
        open_order_free_head: 0,
        padding: [0; 14],
    };
    manager_state.init(user, market);
    let data = serialize_zero_copy_account(
        &manager_state,
        BalanceManager::DISCRIMINATOR,
        BalanceManager::LEN,
    );
    set_program_account_with_owner(svm, account_key, data, orderbook::ID);
}

fn read_balance_manager(svm: &LiteSVM, account: Pubkey) -> BalanceManager {
    let account_data = svm
        .get_account(&to_runtime_pubkey(account))
        .expect("missing balance-manager account");
    deserialize_zero_copy_account::<BalanceManager>(&account_data.data, BalanceManager::DISCRIMINATOR)
}
