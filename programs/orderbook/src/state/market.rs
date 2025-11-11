use anchor_lang::prelude::*;

use crate::error::OrderbookError;
use crate::event::OrderFilled;
use crate::utils::decoder;
use crate::ID;

use super::balance_manager::BalanceManager;
use super::orderbook::{book::OrderSnapshot, Book, Side};
use super::settlement_queue::{FillEvent, SettlementQueue};
use core::convert::TryFrom;

#[account(zero_copy)]
#[repr(C)]
pub struct Market {
    pub bump: u8,
    pub _padding: [u8; 7],
    pub market_id: [u8; 32],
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

impl Market {
    pub fn init(
        &mut self,
        bump: u8,
        market_id: [u8; 32],
        bids_book: Pubkey,
        asks_book: Pubkey,
        base_vault: Pubkey,
        quote_vault: Pubkey,
        maker_fee_bps: u16,
        taker_fee_bps: u16,
        settlement_queue: Pubkey,
    ) {
        self.bump = bump;
        self._padding = [0; 7];
        self.market_id = market_id;
        self.bids_book = bids_book;
        self.asks_book = asks_book;
        self.base_vault = base_vault;
        self.quote_vault = quote_vault;
        self.settlement_queue = settlement_queue;
        self.sequence = 0;
        self.base_decimals = 0;
        self.quote_decimals = 0;
        self.maker_fee_bps = maker_fee_bps;
        self.taker_fee_bps = taker_fee_bps;
        self.reserved = [0; 10];
    }

    pub const LEN: usize = 8 + core::mem::size_of::<Market>();

    pub const fn space() -> usize {
        Self::LEN
    }

    pub fn assert_derivation(&self, market_info: &AccountInfo) -> Result<()> {
        let (derived, bump) =
            Pubkey::find_program_address(&[b"market", self.market_id.as_ref()], &ID);
        require_keys_eq!(derived, *market_info.key, OrderbookError::MarketPdaMismatch);
        require!(self.bump == bump, OrderbookError::MarketPdaMismatch);
        Ok(())
    }

    pub fn assert_books(&self, bids_book: &AccountInfo, asks_book: &AccountInfo) -> Result<()> {
        require_keys_eq!(
            self.bids_book,
            *bids_book.key,
            OrderbookError::MarketAccountMismatch
        );
        require_keys_eq!(
            self.asks_book,
            *asks_book.key,
            OrderbookError::MarketAccountMismatch
        );
        Ok(())
    }

    pub fn assert_settlement_queue(&self, queue: &AccountInfo) -> Result<()> {
        require_keys_eq!(
            self.settlement_queue,
            *queue.key,
            OrderbookError::MarketAccountMismatch
        );
        Ok(())
    }

    pub fn place_limit_order(
        &mut self,
        market_key: Pubkey,
        side: Side,
        price: u64,
        quantity: u64,
        owner: Pubkey,
        expiration_ts: i64,
        bids_book: &mut Book,
        asks_book: &mut Book,
        balance_manager: &mut BalanceManager,
        settlement_queue: &mut SettlementQueue,
        now_ts: i64,
    ) -> Result<u128> {
        let sequence = self.next_sequence();
        let order_id = decoder::encode_order_id(side, price, sequence);
        let taker_filled = self.match_taker_order(
            market_key,
            side,
            price,
            owner,
            order_id,
            quantity,
            bids_book,
            asks_book,
            settlement_queue,
            now_ts,
        )?;

        let mut remaining = quantity.saturating_sub(taker_filled);
        let mut inserted = false;
        if remaining > 0 {
            match side {
                Side::Bid => bids_book.place_limit(owner, price, remaining, order_id, expiration_ts)?,
                Side::Ask => asks_book.place_limit(owner, price, remaining, order_id, expiration_ts)?,
            };
            inserted = true;
        }

        let post_fill = self.consume_matches(
            market_key,
            bids_book,
            asks_book,
            settlement_queue,
            now_ts,
            if inserted {
                Some((side, order_id, owner))
            } else {
                None
            },
        )?;

        if inserted {
            remaining = remaining.saturating_sub(post_fill);
            if remaining > 0 {
                balance_manager.add_open_order(order_id)?;
            }
        }
        Ok(order_id)
    }

    fn match_taker_order(
        &mut self,
        market_key: Pubkey,
        side: Side,
        price: u64,
        owner: Pubkey,
        order_id: u128,
        quantity: u64,
        bids_book: &mut Book,
        asks_book: &mut Book,
        settlement_queue: &mut SettlementQueue,
        now_ts: i64,
    ) -> Result<u64> {
        let mut remaining = quantity;
        while remaining > 0 {
            let (maker_side, maker_snapshot) = match side {
                Side::Bid => {
                    let ask = match Self::next_fresh_order(asks_book, Side::Ask, now_ts, settlement_queue)? {
                        Some(snapshot) => snapshot,
                        None => break,
                    };
                    if price < ask.price {
                        break;
                    }
                    (Side::Ask, ask)
                }
                Side::Ask => {
                    let bid = match Self::next_fresh_order(bids_book, Side::Bid, now_ts, settlement_queue)? {
                        Some(snapshot) => snapshot,
                        None => break,
                    };
                    if price > bid.price {
                        break;
                    }
                    (Side::Bid, bid)
                }
            };

            let trade_qty = remaining.min(maker_snapshot.qty);
            if trade_qty == 0 {
                break;
            }

            match maker_side {
                Side::Bid => bids_book.apply_fill(
                    maker_snapshot.leaf_ix,
                    maker_snapshot.pos,
                    maker_snapshot.order_ix,
                    trade_qty,
                )?,
                Side::Ask => asks_book.apply_fill(
                    maker_snapshot.leaf_ix,
                    maker_snapshot.pos,
                    maker_snapshot.order_ix,
                    trade_qty,
                )?,
            }

            let quote_qty = (trade_qty as u128)
                .checked_mul(maker_snapshot.price as u128)
                .ok_or(OrderbookError::ArithmeticOverflow)?;
            let quote_qty =
                u64::try_from(quote_qty).map_err(|_| OrderbookError::ArithmeticOverflow)?;

            settlement_queue.push(FillEvent::new(
                maker_side,
                maker_snapshot.owner,
                trade_qty,
                quote_qty,
                maker_snapshot.order_id,
            ))?;

            match side {
                Side::Bid => emit!(OrderFilled {
                    market: market_key,
                    price: maker_snapshot.price,
                    quantity: trade_qty,
                    bid_owner: owner,
                    bid_order_id: order_id,
                    ask_owner: maker_snapshot.owner,
                    ask_order_id: maker_snapshot.order_id,
                }),
                Side::Ask => emit!(OrderFilled {
                    market: market_key,
                    price: maker_snapshot.price,
                    quantity: trade_qty,
                    bid_owner: maker_snapshot.owner,
                    bid_order_id: maker_snapshot.order_id,
                    ask_owner: owner,
                    ask_order_id: order_id,
                }),
            }

            remaining = remaining.saturating_sub(trade_qty);
        }

        Ok(quantity.saturating_sub(remaining))
    }

    pub fn cancel_limit_order(
        &mut self,
        side: Side,
        order_id: u128,
        owner: Pubkey,
        book: &mut Book,
        balance_manager: &mut BalanceManager,
    ) -> Result<u64> {
        let inferred_side = decoder::decode_side(order_id).ok_or(OrderbookError::SideMismatch)?;
        require!(inferred_side == side, OrderbookError::SideMismatch);
        let cancelled_qty = book.cancel_order(owner, order_id)?;
        balance_manager.remove_open_order(order_id)?;
        Ok(cancelled_qty)
    }

    pub fn next_sequence(&mut self) -> u64 {
        let seq = self.sequence;
        self.sequence = self.sequence.wrapping_add(1);
        seq
    }

    fn consume_matches(
        &mut self,
        market_key: Pubkey,
        bids_book: &mut Book,
        asks_book: &mut Book,
        settlement_queue: &mut SettlementQueue,
        now_ts: i64,
        target: Option<(Side, u128, Pubkey)>,
    ) -> Result<u64> {
        let mut target_filled: u64 = 0;

        loop {
            let best_bid = match Self::next_fresh_order(bids_book, Side::Bid, now_ts, settlement_queue)? {
                Some(snapshot) => snapshot,
                None => break,
            };
            let best_ask = match Self::next_fresh_order(asks_book, Side::Ask, now_ts, settlement_queue)? {
                Some(snapshot) => snapshot,
                None => break,
            };

            if best_bid.price < best_ask.price {
                break;
            }

            let trade_qty = best_bid.qty.min(best_ask.qty);
            if trade_qty == 0 {
                break;
            }

            bids_book.apply_fill(best_bid.leaf_ix, best_bid.pos, best_bid.order_ix, trade_qty)?;
            asks_book.apply_fill(best_ask.leaf_ix, best_ask.pos, best_ask.order_ix, trade_qty)?;

            let quote_qty = (trade_qty as u128)
                .checked_mul(best_ask.price as u128)
                .ok_or(OrderbookError::ArithmeticOverflow)?;
            let quote_qty =
                u64::try_from(quote_qty).map_err(|_| OrderbookError::ArithmeticOverflow)?;

            let bid_seq = decoder::decode_sequence(best_bid.order_id);
            let ask_seq = decoder::decode_sequence(best_ask.order_id);
            let default_maker = if bid_seq <= ask_seq {
                Side::Bid
            } else {
                Side::Ask
            };

            let maker_side = if let Some((target_side, target_order, target_owner)) = target {
                if target_side == Side::Bid
                    && best_bid.order_id == target_order
                    && best_bid.owner == target_owner
                {
                    Side::Ask
                } else if target_side == Side::Ask
                    && best_ask.order_id == target_order
                    && best_ask.owner == target_owner
                {
                    Side::Bid
                } else {
                    default_maker
                }
            } else {
                default_maker
            };

            let maker_snapshot = if maker_side == Side::Bid {
                best_bid
            } else {
                best_ask
            };

            settlement_queue.push(FillEvent::new(
                maker_side,
                maker_snapshot.owner,
                trade_qty,
                quote_qty,
                maker_snapshot.order_id,
            ))?;

            emit!(OrderFilled {
                market: market_key,
                price: best_ask.price,
                quantity: trade_qty,
                bid_owner: best_bid.owner,
                bid_order_id: best_bid.order_id,
                ask_owner: best_ask.owner,
                ask_order_id: best_ask.order_id,
            });

            if let Some((target_side, target_order, target_owner)) = target {
                if (target_side == Side::Bid
                    && best_bid.order_id == target_order
                    && best_bid.owner == target_owner)
                    || (target_side == Side::Ask
                        && best_ask.order_id == target_order
                        && best_ask.owner == target_owner)
                {
                    target_filled = target_filled
                        .checked_add(trade_qty)
                        .ok_or(OrderbookError::ArithmeticOverflow)?;
                }
            }

        }

        Ok(target_filled)
    }

    fn next_fresh_order(
        book: &mut Book,
        side: Side,
        now_ts: i64,
        settlement_queue: &mut SettlementQueue,
    ) -> Result<Option<OrderSnapshot>> {
        loop {
            let snapshot = match book.best_order_snapshot(side) {
                Some(snapshot) => snapshot,
                None => return Ok(None),
            };
            if !snapshot.is_expired(now_ts) {
                return Ok(Some(snapshot));
            }
            book.expire_order(snapshot.leaf_ix, snapshot.pos, snapshot.order_ix)?;
            let (base_qty, quote_qty) = match side {
                Side::Bid => {
                    let quote = (snapshot.qty as u128)
                        .checked_mul(snapshot.price as u128)
                        .ok_or(OrderbookError::ArithmeticOverflow)?;
                    let quote =
                        u64::try_from(quote).map_err(|_| OrderbookError::ArithmeticOverflow)?;
                    (0, quote)
                }
                Side::Ask => (snapshot.qty, 0),
            };
            settlement_queue.push(FillEvent::new_expiration(
                side,
                snapshot.owner,
                base_qty,
                quote_qty,
                snapshot.order_id,
            ))?;
        }
    }
}
