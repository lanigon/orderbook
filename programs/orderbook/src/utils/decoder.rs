use crate::state::orderbook::Side;

const PRICE_MASK: u128 = (1u128 << 63) - 1;
const TIME_MASK: u128 = (1u128 << 64) - 1;

/// Encode the 128-bit order identifier using the layout:
/// bit 127   : side (0 = Bid, 1 = Ask)
/// bits 126-64: price (63 bits)
/// bits 63-0 : sequence/time (64 bits)
pub fn encode_order_id(side: Side, price: u64, sequence: u64) -> u128 {
    debug_assert!((price as u128) <= PRICE_MASK, "price exceeds 63 bits");
    let side_bits = (side.to_bit() as u128) << 127;
    let price_bits = ((price as u128) & PRICE_MASK) << 64;
    let seq_bits = (sequence as u128) & TIME_MASK;
    side_bits | price_bits | seq_bits
}

/// Extract just the side from the encoded key.
pub fn decode_side(order_id: u128) -> Option<Side> {
    let bit = ((order_id >> 127) & 1) as u8;
    match bit {
        0 => Some(Side::Bid),
        1 => Some(Side::Ask),
        _ => None,
    }
}

/// Extract the 63-bit price from the encoded key.
pub fn decode_price(order_id: u128) -> u64 {
    ((order_id >> 64) & PRICE_MASK) as u64
}

/// Extract the 64-bit sequence/time component from the encoded key.
pub fn decode_sequence(order_id: u128) -> u64 {
    (order_id & TIME_MASK) as u64
}

/// Convenience helper that returns `(side, price, sequence)`.
#[allow(dead_code)]
pub fn decode_order_id(order_id: u128) -> Option<(Side, u64, u64)> {
    let side = decode_side(order_id)?;
    let price = decode_price(order_id);
    let sequence = decode_sequence(order_id);
    Some((side, price, sequence))
}
