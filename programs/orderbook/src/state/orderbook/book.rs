use crate::error::OrderbookError;
use crate::utils::decoder;
use anchor_lang::prelude::*;

use super::node::{Node, DEGREE, KIND_INNER, KIND_LEAF, KIND_VACANT, NULL};
use super::order::Order;
use super::side::Side;

use std::vec::Vec;

pub const N_NODES: usize = 64;
pub const N_ORDERS: usize = 4096;

#[derive(Clone, Copy)]
pub struct OrderSnapshot {
    pub leaf_ix: u32,
    pub pos: u16,
    pub order_ix: u32,
    pub order_id: u128,
    pub owner: Pubkey,
    pub price: u64,
    pub qty: u64,
    pub expiration: i64,
}

impl OrderSnapshot {
    pub fn is_expired(&self, now_ts: i64) -> bool {
        self.expiration != 0 && now_ts >= self.expiration
    }
}

#[account(zero_copy)]
pub struct Book {
    pub side: u8,
    pub _padding: [u8; 7],
    pub root: u32,
    pub first_leaf: u32,
    pub last_leaf: u32,
    pub free_node: u32,
    pub order_free_head: u32,
    pub header_padding: [u8; 4],
    pub nodes: [Node; N_NODES],
    pub orders: [Order; N_ORDERS],
}

impl Book {
    pub const fn space() -> usize {
        core::mem::size_of::<Book>()
    }

    pub fn init(&mut self, side: Side) {
        self.side = side.to_bit();
        self.root = NULL;
        self.first_leaf = NULL;
        self.last_leaf = NULL;
        self.free_node = if N_NODES > 0 { 0 } else { NULL };
        self.order_free_head = if N_ORDERS > 0 { 0 } else { NULL };
        self.header_padding = [0; 4];

        for (idx, node) in self.nodes.iter_mut().enumerate() {
            let next = if idx + 1 < N_NODES {
                (idx + 1) as u32
            } else {
                NULL
            };
            node.reset_as_vacant(next);
        }

        for (idx, order) in self.orders.iter_mut().enumerate() {
            order.clear();
            order.next = if idx + 1 < N_ORDERS {
                (idx + 1) as u32
            } else {
                NULL
            };
        }
    }

    pub fn side(&self) -> Result<Side> {
        match self.side {
            0 => Ok(Side::Bid),
            1 => Ok(Side::Ask),
            _ => Err(OrderbookError::SideMismatch.into()),
        }
    }

    pub fn node(&self, ix: u32) -> Result<&Node> {
        self.nodes
            .get(ix as usize)
            .ok_or(OrderbookError::PriceLevelNotFound.into())
    }

    fn node_mut(&mut self, ix: u32) -> Result<&mut Node> {
        self.nodes
            .get_mut(ix as usize)
            .ok_or(OrderbookError::PriceLevelNotFound.into())
    }

    fn nodes_pair_mut(&mut self, a: u32, b: u32) -> Result<(&mut Node, &mut Node)> {
        if a == b {
            return err!(OrderbookError::InvalidLeafAccess);
        }
        let (lo_ix, hi_ix, swapped) = if a < b {
            (a as usize, b as usize, false)
        } else {
            (b as usize, a as usize, true)
        };
        let (left, right) = self.nodes.split_at_mut(hi_ix);
        let lo_ref = left
            .get_mut(lo_ix)
            .ok_or(OrderbookError::PriceLevelNotFound)?;
        let hi_ref = right.get_mut(0).ok_or(OrderbookError::PriceLevelNotFound)?;
        Ok(if swapped {
            (hi_ref, lo_ref)
        } else {
            (lo_ref, hi_ref)
        })
    }

    fn alloc_node(&mut self, kind: u8) -> Result<u32> {
        let head = self.free_node;
        require!(head != NULL, OrderbookError::NoFreeNode);
        let next = self.node(head)?.next_free;
        self.free_node = next;
        let new_head = self.free_node;
        {
            let node = self.node_mut(head)?;
            match kind {
                KIND_LEAF => node.reset_as_leaf(),
                KIND_INNER => node.reset_as_inner(),
                KIND_VACANT => node.reset_as_vacant(new_head),
                _ => return err!(OrderbookError::InvalidLeafAccess),
            }
        }
        Ok(head)
    }

    #[allow(dead_code)]
    fn free_node(&mut self, ix: u32) -> Result<()> {
        let next_head = self.free_node;
        {
            let node = self.node_mut(ix)?;
            node.reset_as_vacant(next_head);
        }
        self.free_node = ix;
        Ok(())
    }

    fn alloc_order(&mut self) -> Result<u32> {
        let head = self.order_free_head;
        require!(head != NULL, OrderbookError::NoFreeOrder);
        let next_head = self.order(head)?.next;
        self.order_free_head = next_head;
        let order = self.order_mut(head)?;
        order.clear();
        order.next = NULL;
        Ok(head)
    }

    fn free_order(&mut self, order_ix: u32) -> Result<()> {
        let next_head = self.order_free_head;
        let order = self.order_mut(order_ix)?;
        order.clear();
        order.next = next_head;
        self.order_free_head = order_ix;
        Ok(())
    }

    fn order(&self, ix: u32) -> Result<&Order> {
        self.orders
            .get(ix as usize)
            .ok_or(OrderbookError::OrderNotFound.into())
    }

    fn order_mut(&mut self, ix: u32) -> Result<&mut Order> {
        self.orders
            .get_mut(ix as usize)
            .ok_or(OrderbookError::OrderNotFound.into())
    }

    pub fn place_limit(
        &mut self,
        owner: Pubkey,
        price: u64,
        qty: u64,
        order_id: u128,
        expiration: i64,
    ) -> Result<u32> {
        require!(qty > 0, OrderbookError::InvalidQuantity);
        require!(price > 0, OrderbookError::InvalidPrice);

        let side = self.side()?;
        let price_key = side.price_key(price);
        let sequence = decoder::decode_sequence(order_id);
        let order_key = compose_order_key(price_key, sequence);

        let order_ix = self.alloc_order()?;
        {
            let order = self.order_mut(order_ix)?;
            order.set(owner, qty, order_id, expiration);
        }

        if self.root == NULL {
            let leaf_ix = self.alloc_node(KIND_LEAF)?;
            self.root = leaf_ix;
            self.first_leaf = leaf_ix;
            self.last_leaf = leaf_ix;
            let leaf = self.node_mut(leaf_ix)?;
            leaf.n = 1;
            leaf.keys[0] = order_key;
            leaf.orders[0] = order_ix;
            return Ok(order_ix);
        }

        let mut path = DescendPath::default();
        let (mut leaf_ix, mut pos, found) = self.locate_leaf(order_key, &mut path)?;
        if found {
            // order_key must be unique; shift to insert after existing entry
            pos += 1;
        }

        if self.node(leaf_ix)?.is_full() {
            let (new_leaf_ix, promoted_key) = self.split_leaf(leaf_ix)?;
            let right_first = self.node(new_leaf_ix)?.keys[0];
            if order_key >= right_first {
                leaf_ix = new_leaf_ix;
                let leaf = self.node(leaf_ix)?;
                pos = find_pos(&leaf.keys, leaf.n as usize, order_key);
            }
            self.insert_into_parent(&mut path, leaf_ix, new_leaf_ix, promoted_key)?;
        }

        self.insert_into_leaf(leaf_ix, pos, order_key, order_ix)?;
        Ok(order_ix)
    }

    fn insert_into_leaf(
        &mut self,
        leaf_ix: u32,
        pos: usize,
        order_key: u128,
        order_ix: u32,
    ) -> Result<()> {
        let leaf = self.node_mut(leaf_ix)?;
        require!(!leaf.is_full(), OrderbookError::NoFreeNode);
        leaf.insert_leaf_entry(pos, order_key, order_ix);
        Ok(())
    }

    fn split_leaf(&mut self, leaf_ix: u32) -> Result<(u32, u128)> {
        let new_leaf_ix = self.alloc_node(KIND_LEAF)?;
        let next_ix;
        let left_empty;
        let promoted_key;
        {
            let (left, right) = self.nodes_pair_mut(leaf_ix, new_leaf_ix)?;
            let split_point = (left.n as usize + 1) / 2;
            let right_len = left.n as usize - split_point;
            for i in 0..right_len {
                right.keys[i] = left.keys[split_point + i];
                right.orders[i] = left.orders[split_point + i];
                left.keys[split_point + i] = 0;
                left.orders[split_point + i] = NULL;
            }
            right.n = right_len as u16;
            left.n = split_point as u16;

            right.prev = leaf_ix;
            right.next = left.next;
            left.next = new_leaf_ix;
            next_ix = right.next;
            left_empty = left.n == 0;
            promoted_key = right.keys[0];
        }

        if next_ix != NULL {
            let next = self.node_mut(next_ix)?;
            next.prev = new_leaf_ix;
        } else {
            self.last_leaf = new_leaf_ix;
        }
        if self.first_leaf == leaf_ix && left_empty {
            self.first_leaf = new_leaf_ix;
        }
        Ok((new_leaf_ix, promoted_key))
    }

    fn insert_into_parent(
        &mut self,
        path: &mut DescendPath,
        left_ix: u32,
        right_ix: u32,
        key: u128,
    ) -> Result<()> {
        if let Some(mut entry) = path.pop() {
            let parent_ix = entry.node_ix;
            let has_space = {
                let parent_node = self.node(parent_ix)?;
                (parent_node.n as usize) < DEGREE
            };
            if has_space {
                self.insert_into_inner(parent_ix, entry.slot, key, right_ix)?;
                return Ok(());
            }

            let (new_parent_ix, promoted_key, left_count) = self.split_inner(parent_ix)?;
            if entry.slot > left_count {
                entry.slot -= left_count + 1;
                self.insert_into_inner(new_parent_ix, entry.slot, key, right_ix)?;
            } else {
                self.insert_into_inner(parent_ix, entry.slot, key, right_ix)?;
            }
            self.insert_into_parent(path, parent_ix, new_parent_ix, promoted_key)
        } else {
            let root_ix = self.alloc_node(KIND_INNER)?;
            {
                let root = self.node_mut(root_ix)?;
                root.n = 1;
                root.keys[0] = key;
                root.children[0] = left_ix;
                root.children[1] = right_ix;
            }
            self.root = root_ix;
            Ok(())
        }
    }

    fn insert_into_inner(
        &mut self,
        node_ix: u32,
        pos: usize,
        key: u128,
        right_child: u32,
    ) -> Result<()> {
        let node = self.node_mut(node_ix)?;
        require!(!node.is_full(), OrderbookError::NoFreeNode);
        node.insert_inner_entry(pos, key, right_child);
        Ok(())
    }

    fn split_inner(&mut self, node_ix: u32) -> Result<(u32, u128, usize)> {
        let new_ix = self.alloc_node(KIND_INNER)?;
        let (left, right) = self.nodes_pair_mut(node_ix, new_ix)?;
        let mid = left.n as usize / 2;
        let promoted_key = left.keys[mid];
        let right_len = left.n as usize - mid - 1;

        for i in 0..right_len {
            right.keys[i] = left.keys[mid + 1 + i];
            left.keys[mid + 1 + i] = 0;
        }
        for i in 0..=right_len {
            right.children[i] = left.children[mid + 1 + i];
            left.children[mid + 1 + i] = NULL;
        }
        right.n = right_len as u16;
        left.keys[mid] = 0;
        left.n = mid as u16;

        Ok((new_ix, promoted_key, left.n as usize))
    }

    fn locate_leaf(
        &mut self,
        order_key: u128,
        path: &mut DescendPath,
    ) -> Result<(u32, usize, bool)> {
        let mut node_ix = self.root;
        loop {
            let node_kind = self.node(node_ix)?.kind;
            match node_kind {
                KIND_LEAF => {
                    let leaf = self.node(node_ix)?;
                    let pos = find_pos(&leaf.keys, leaf.n as usize, order_key);
                    let found = pos < leaf.n as usize && leaf.keys[pos] == order_key;
                    return Ok((node_ix, pos, found));
                }
                KIND_INNER => {
                    let node_ref = self.node(node_ix)?;
                    let pos = find_pos(&node_ref.keys, node_ref.n as usize, order_key);
                    path.push(PathItem { node_ix, slot: pos });
                    let next_ix = node_ref.children[pos];
                    require!(next_ix != NULL, OrderbookError::InvalidLeafAccess);
                    node_ix = next_ix;
                }
                KIND_VACANT => return err!(OrderbookError::InvalidLeafAccess),
                _ => return err!(OrderbookError::InvalidLeafAccess),
            }
        }
    }

    pub fn best_order_snapshot(&self, side: Side) -> Option<OrderSnapshot> {
        let book_side = self.side().ok()?;
        if book_side != side {
            return None;
        }
        match side {
            Side::Ask => self.best_order_from_first_snapshot(book_side),
            Side::Bid => self.best_order_from_last_snapshot(book_side),
        }
    }

    pub fn apply_fill(
        &mut self,
        leaf_ix: u32,
        pos: u16,
        order_ix: u32,
        fill_qty: u64,
    ) -> Result<()> {
        require!(fill_qty > 0, OrderbookError::InvalidQuantity);
        let pos_usize = pos as usize;
        {
            let leaf = self.node(leaf_ix)?;
            let n = leaf.n as usize;
            require!(pos_usize < n, OrderbookError::OrderNotFound);
            require!(
                leaf.orders[pos_usize] == order_ix,
                OrderbookError::OrderNotFound
            );
        }

        let remove_order = {
            let order = self.order_mut(order_ix)?;
            require!(fill_qty <= order.qty, OrderbookError::FillTooLarge);
            order.qty -= fill_qty;
            if order.qty == 0 {
                true
            } else {
                false
            }
        };

        if remove_order {
            let leaf = self.node_mut(leaf_ix)?;
            leaf.remove_leaf_entry(pos_usize);
            self.free_order(order_ix)?;
        }
        Ok(())
    }

    pub fn expire_order(&mut self, leaf_ix: u32, pos: u16, order_ix: u32) -> Result<()> {
        let pos_usize = pos as usize;
        {
            let leaf = self.node(leaf_ix)?;
            let n = leaf.n as usize;
            require!(pos_usize < n, OrderbookError::OrderNotFound);
            require!(
                leaf.orders[pos_usize] == order_ix,
                OrderbookError::OrderNotFound
            );
        }

        {
            let leaf = self.node_mut(leaf_ix)?;
            leaf.remove_leaf_entry(pos_usize);
        }

        self.free_order(order_ix)?;

        Ok(())
    }

    fn best_order_from_first_snapshot(&self, side: Side) -> Option<OrderSnapshot> {
        let mut leaf_ix = self.first_leaf;
        while leaf_ix != NULL {
            let leaf = self.nodes.get(leaf_ix as usize)?;
            for pos in 0..leaf.n as usize {
                let order_ix = leaf.orders[pos];
                if order_ix == NULL {
                    continue;
                }
                let order = self.orders.get(order_ix as usize)?;
                if order.order_id == 0 || order.qty == 0 {
                    continue;
                }
                let price_key = (leaf.keys[pos] >> 64) as u128;
                let price = side.restore_price(price_key);
                return Some(OrderSnapshot {
                    leaf_ix,
                    pos: pos as u16,
                    order_ix,
                    order_id: order.order_id,
                    owner: order.owner,
                    price,
                    qty: order.qty,
                    expiration: order.expiration,
                });
            }
            leaf_ix = leaf.next;
        }
        None
    }

    fn best_order_from_last_snapshot(&self, side: Side) -> Option<OrderSnapshot> {
        let mut leaf_ix = self.last_leaf;
        while leaf_ix != NULL {
            let leaf = self.nodes.get(leaf_ix as usize)?;
            let n = leaf.n as usize;
            for offset in 0..n {
                let pos = n - 1 - offset;
                let order_ix = leaf.orders[pos];
                if order_ix == NULL {
                    continue;
                }
                let order = self.orders.get(order_ix as usize)?;
                if order.order_id == 0 || order.qty == 0 {
                    continue;
                }
                let price_key = (leaf.keys[pos] >> 64) as u128;
                let price = side.restore_price(price_key);
                return Some(OrderSnapshot {
                    leaf_ix,
                    pos: pos as u16,
                    order_ix,
                    order_id: order.order_id,
                    owner: order.owner,
                    price,
                    qty: order.qty,
                    expiration: order.expiration,
                });
            }
            leaf_ix = leaf.prev;
        }
        None
    }

    pub fn cancel_order(&mut self, owner: Pubkey, order_id: u128) -> Result<u64> {
        let side = self.side()?;
        let inferred_side = decoder::decode_side(order_id).ok_or(OrderbookError::SideMismatch)?;
        require!(inferred_side == side, OrderbookError::SideMismatch);

        let price_bits = decoder::decode_price(order_id);
        let sequence = decoder::decode_sequence(order_id);
        let order_key = compose_order_key(side.price_key(price_bits), sequence);

        let mut path = DescendPath::default();
        let (leaf_ix, pos, found) = self.locate_leaf(order_key, &mut path)?;
        require!(found, OrderbookError::OrderNotFound);

        self.remove_order_from_leaf(owner, leaf_ix, pos, order_id)
    }

    fn remove_order_from_leaf(
        &mut self,
        owner: Pubkey,
        leaf_ix: u32,
        pos: usize,
        order_id: u128,
    ) -> Result<u64> {
        let (order_ix, qty) = {
            let leaf = self.node(leaf_ix)?;
            let order_ix = leaf.orders[pos];
            let order = self.order(order_ix)?;
            require!(order.order_id == order_id, OrderbookError::OrderNotFound);
            require!(order.owner == owner, OrderbookError::OrderOwnerMismatch);
            (order_ix, order.qty)
        };

        {
            let leaf = self.node_mut(leaf_ix)?;
            leaf.remove_leaf_entry(pos);
        }

        self.free_order(order_ix)?;

        Ok(qty)
    }

    pub fn best_price(&self) -> Option<(u64, u64)> {
        let side = match self.side {
            0 => Side::Bid,
            1 => Side::Ask,
            _ => return None,
        };
        match side {
            Side::Ask => self.best_from_first(),
            Side::Bid => self.best_from_last(),
        }
    }

    fn best_from_first(&self) -> Option<(u64, u64)> {
        let mut leaf_ix = self.first_leaf;
        while leaf_ix != NULL {
            let leaf = self.nodes.get(leaf_ix as usize)?;
            if leaf.n > 0 {
                let order_ix = leaf.orders[0];
                if order_ix != NULL {
                    let order = self.orders.get(order_ix as usize)?;
                    if order.order_id != 0 {
                        let price = decoder::decode_price(order.order_id);
                        return Some((price, order.qty));
                    }
                }
            }
            leaf_ix = leaf.next;
        }
        None
    }

    fn best_from_last(&self) -> Option<(u64, u64)> {
        let mut leaf_ix = self.last_leaf;
        while leaf_ix != NULL {
            let leaf = self.nodes.get(leaf_ix as usize)?;
            if leaf.n > 0 {
                let idx = leaf.n as usize - 1;
                let order_ix = leaf.orders[idx];
                if order_ix != NULL {
                    let order = self.orders.get(order_ix as usize)?;
                    if order.order_id != 0 {
                        let price = decoder::decode_price(order.order_id);
                        return Some((price, order.qty));
                    }
                }
            }
            leaf_ix = leaf.prev;
        }
        None
    }
}

#[derive(Default)]
struct DescendPath {
    items: Vec<PathItem>,
}

impl DescendPath {
    fn push(&mut self, item: PathItem) {
        self.items.push(item);
    }

    fn pop(&mut self) -> Option<PathItem> {
        self.items.pop()
    }
}

#[derive(Clone, Copy)]
struct PathItem {
    node_ix: u32,
    slot: usize,
}

fn find_pos(keys: &[u128; DEGREE], len: usize, target: u128) -> usize {
    let mut low = 0;
    let mut high = len;
    while low < high {
        let mid = (low + high) / 2;
        if keys[mid] < target {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    low
}

fn compose_order_key(price_key: u128, sequence: u64) -> u128 {
    (price_key << 64) | sequence as u128
}

impl Default for Book {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}

#[cfg(test)]
mod tests {
    use super::super::node::{KIND_INNER, NULL};
    use super::*;
    use anchor_lang::prelude::Pubkey;

    fn pk(value: u8) -> Pubkey {
        Pubkey::new_from_array([value; 32])
    }

    #[test]
    fn orders_insert_in_sorted_order() {
        let mut book = Book::default();
        book.init(Side::Bid);
        let prices = [105u64, 103, 104, 102];
        for (i, price) in prices.iter().enumerate() {
            let ord_id = decoder::encode_order_id(Side::Bid, *price, (i + 1) as u64);
            book.place_limit(pk(i as u8), *price, 1, ord_id, 0).unwrap();
        }
        let leaf_ix = book.first_leaf;
        let leaf = book.node(leaf_ix).unwrap();
        assert_eq!(leaf.n as usize, prices.len());
        let mut last_key = 0u128;
        for idx in 0..leaf.n as usize {
            let key = leaf.keys[idx];
            assert!(key > last_key);
            last_key = key;
        }
    }

    #[test]
    fn cancel_removes_order() {
        let mut book = Book::default();
        book.init(Side::Ask);
        let owner = pk(42);
        let ord_id = decoder::encode_order_id(Side::Ask, 100, 1);
        book.place_limit(owner, 100, 5, ord_id, 0).unwrap();
        let cancelled = book.cancel_order(owner, ord_id).unwrap();
        assert_eq!(cancelled, 5);
        let leaf_ix = book.first_leaf;
        let leaf = book.node(leaf_ix).unwrap();
        assert_eq!(leaf.n, 0);
    }

    #[test]
    fn leaf_split_promotes_to_inner() {
        let mut book = Book::default();
        book.init(Side::Ask);
        for i in 0..=DEGREE {
            let price = 100 + i as u64;
            let ord_id = decoder::encode_order_id(Side::Ask, price, (i + 1) as u64);
            book.place_limit(pk(i as u8), price, 1, ord_id, 0).unwrap();
        }
        assert_ne!(book.root, NULL);
        let root_node = book.node(book.root).unwrap();
        assert_eq!(root_node.kind, KIND_INNER);
        assert!(root_node.n > 0);
    }
}
