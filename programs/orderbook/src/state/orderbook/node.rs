use anchor_lang::zero_copy;

pub const DEGREE: usize = 48;
pub const NULL: u32 = u32::MAX;

pub const KIND_VACANT: u8 = 0;
pub const KIND_INNER: u8 = 1;
pub const KIND_LEAF: u8 = 2;

#[zero_copy]
pub struct Node {
    pub keys: [u128; DEGREE],
    pub children: [u32; DEGREE + 1],
    pub orders: [u32; DEGREE],
    pub parent: u32,
    pub prev: u32,
    pub next: u32,
    pub next_free: u32,
    pub n: u16, //
    pub reserved: u16,
    pub kind: u8,
    pub padding: [u8; 7],
}

impl Node {
    pub fn reset_as_vacant(&mut self, next_free: u32) {
        self.parent = NULL;
        self.prev = NULL;
        self.next = NULL;
        self.next_free = next_free;
        self.n = 0;
        self.reserved = 0;
        self.kind = KIND_VACANT;
        self.padding = [0; 7];
    }

    pub fn reset_as_leaf(&mut self) {
        self.keys.fill(0);
        self.children.fill(NULL);
        self.orders.fill(NULL);
        self.parent = NULL;
        self.prev = NULL;
        self.next = NULL;
        self.next_free = NULL;
        self.n = 0;
        self.reserved = 0;
        self.kind = KIND_LEAF;
        self.padding = [0; 7];
    }

    pub fn reset_as_inner(&mut self) {
        self.keys.fill(0);
        self.children.fill(NULL);
        self.orders.fill(NULL);
        self.parent = NULL;
        self.prev = NULL;
        self.next = NULL;
        self.next_free = NULL;
        self.n = 0;
        self.reserved = 0;
        self.kind = KIND_INNER;
        self.padding = [0; 7];
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.n as usize
    }

    #[inline]
    pub fn is_leaf(&self) -> bool {
        self.kind == KIND_LEAF
    }

    #[inline]
    pub fn is_inner(&self) -> bool {
        self.kind == KIND_INNER
    }

    #[inline]
    pub fn is_full(&self) -> bool {
        self.len() == DEGREE
    }

    pub fn insert_leaf_entry(&mut self, pos: usize, key: u128, order_ix: u32) {
        debug_assert!(self.is_leaf());
        let n = self.len();
        debug_assert!(n < DEGREE);
        for idx in (pos..n).rev() {
            self.keys[idx + 1] = self.keys[idx];
            self.orders[idx + 1] = self.orders[idx];
        }
        self.keys[pos] = key;
        self.orders[pos] = order_ix;
        self.n = (n + 1) as u16;
    }

    pub fn remove_leaf_entry(&mut self, pos: usize) -> u32 {
        debug_assert!(self.is_leaf());
        let n = self.len();
        debug_assert!(pos < n);
        let removed = self.orders[pos];
        for idx in pos..n - 1 {
            self.keys[idx] = self.keys[idx + 1];
            self.orders[idx] = self.orders[idx + 1];
        }
        if n > 0 {
            self.keys[n - 1] = 0;
            self.orders[n - 1] = NULL;
        }
        self.n = (n - 1) as u16;
        removed
    }

    pub fn insert_inner_entry(&mut self, pos: usize, key: u128, right_child: u32) {
        debug_assert!(self.is_inner());
        let n = self.len();
        debug_assert!(n < DEGREE);
        for idx in (pos..n).rev() {
            self.keys[idx + 1] = self.keys[idx];
            self.children[idx + 2] = self.children[idx + 1];
        }
        self.keys[pos] = key;
        self.children[pos + 1] = right_child;
        self.n = (n + 1) as u16;
    }
}
