use std::collections::BTreeMap;
use crate::engine::constants::{custom_mod, ORDER_BOOK_CAPACITY, NULL_INDEX_32, OPEN_ADDRESSING_TABLE_CAPACITY, PRICE_ARENA_CAPACITY};

pub struct Engine {
    order_arena: OrderArena,
    price_arena: PriceArena,
}

/* For orders that have been updated as a result of newer orders */
#[repr(C, align(32))]
#[derive(Debug)]
pub struct FilledOrder {
    pub order_id: u64,
    pub is_bid: bool,
    pub price: u64,
    pub old_qty: u32,
    pub new_qty: u32,
}

impl Engine {

    pub fn new() -> Engine {
        Engine {
            order_arena: OrderArena::new(),
            price_arena: PriceArena::new(),
        }
    }

    pub fn create_order(&mut self, user_id: u64, order_id: u64, price: u64, qty: u32, is_bid: bool, scratch_filled: &mut Vec<FilledOrder>, scratch_levels: &mut Vec<(u64, u32)>) {
        scratch_filled.clear();
        scratch_levels.clear();
        let new_qty = self.preliminary_match_order(user_id, price, qty, is_bid, scratch_filled, scratch_levels);
        if new_qty == 0 {
            return;
        }
        /* Update order properties */
        let order_arena = &mut self.order_arena;
        let order_arena_idx = order_arena.add_order(order_id);
        let order_record = &mut order_arena.order_book[order_arena_idx as usize];
        order_record.price = price;
        order_record.qty = qty;
        order_record.is_bid = is_bid;
        order_record.user_id = user_id;
        self.add_order_to_price_level(order_arena_idx, price, is_bid);
    }

    fn preliminary_match_order(&mut self, user_id: u64, orig_price: u64, qty: u32, is_bid: bool, scratch_filled: &mut Vec<FilledOrder>, scratch_levels: &mut Vec<(u64, u32)>) -> u32 {
        /* Use arena_id as this is an internal function and will not need to be exposed to the central engine, saving a redundant search */
        /* Find opponent side and beginning price level (for bid (buy orders): start at price level and search downwards, for ask (sell orders): start at price level and search upwards) */
        let mut curr_qty = qty;

        /* Compare each order and fulfill until quantity of primary order has been reached. For each successful order filled in this fashion, accumulate a fulfilled quantity and remove those records from the price_level tree and from the order_level book. (can honestly reuse much of the cancel_order logic). Add a record of each updated order to FilledOrder list, INCLUDING the original record (if at least 1 opposite-sided update was made). */

        if is_bid {
            scratch_levels.extend(
                self.price_arena.asks.range(..=orig_price).map(|(&p, &i)| (p, i))
            );
        } else {
            scratch_levels.extend(
                self.price_arena.bids.range(orig_price..).rev().map(|(&p, &i)| (p, i))
            );
        }

        for i in 0..scratch_levels.len() {
            let (_, level_idx) = scratch_levels[i];
            if curr_qty == 0 { break; }
            curr_qty = self.order_matching_helper(user_id, is_bid, scratch_filled, curr_qty, level_idx);
        }

        curr_qty
    }

    fn order_matching_helper(&mut self, user_id: u64, is_bid: bool, filled_orders: &mut Vec<FilledOrder>, mut curr_qty: u32, level_idx: u32) -> u32 {

        let mut orders_to_cancel: Vec<u64> = Vec::new();

        {
            let order_arena = &mut self.order_arena;
            let price_arena = &mut self.price_arena;
            let price_level_entry = &mut price_arena.price_level_book[level_idx as usize];

            let mut curr_index = price_level_entry.head_order_idx;

            while curr_qty > 0 && curr_index != NULL_INDEX_32 {
                let curr_order_entry = &mut order_arena.order_book[curr_index as usize];

                /* Wash sale check */
                if curr_order_entry.user_id != user_id {
                    let amount_of_orders_filled = curr_order_entry.qty.min(curr_qty);
                    let orig_qty = curr_order_entry.qty;

                    curr_order_entry.qty -= amount_of_orders_filled;
                    curr_qty -= amount_of_orders_filled;

                    filled_orders.push(FilledOrder {
                        order_id: curr_order_entry.order_id,
                        is_bid: !is_bid,
                        price: curr_order_entry.price,
                        old_qty: orig_qty,
                        new_qty: curr_order_entry.qty,
                    });

                    if curr_order_entry.qty == 0 {
                        orders_to_cancel.push(curr_order_entry.order_id);
                        curr_order_entry.qty += amount_of_orders_filled;
                    }

                    if curr_index == price_level_entry.tail_order_idx {
                        break;
                    }
                    curr_index = curr_order_entry.next;
                } else {
                    if curr_index == price_level_entry.tail_order_idx { break; }
                    curr_index = curr_order_entry.next;
                }
            }
        }

        for order_id in orders_to_cancel {
            self.cancel_order(order_id);
        }

        curr_qty
    }

    pub fn cancel_order(&mut self, id: u64) {
        let order_arena_idx = self.order_arena.get_arena_idx_from_order_id(id);
        self.remove_order_from_price_level(order_arena_idx);
        self.order_arena.remove_order(order_arena_idx);
    }

    fn add_order_to_price_level(&mut self, order_arena_idx: u32, price_level: u64, is_bid: bool) -> u32 {
        // Returns the ID of the price_level record in the Price Arena.
        let price_arena = &mut self.price_arena;
        let price_arena_id = price_arena.get_or_create_price_level(price_level, is_bid);

        /* Add order to price_level tail */
        let price_level_record = &mut price_arena.price_level_book[price_arena_id as usize];
        if price_level_record.head_order_idx == NULL_INDEX_32 {
            price_level_record.head_order_idx = order_arena_idx;
            price_level_record.tail_order_idx = order_arena_idx;
            let order = &mut self.order_arena.order_book[order_arena_idx as usize];
            order.next = NULL_INDEX_32;
            order.prev = NULL_INDEX_32;
            order.price_level_arena_idx = price_arena_id;
        } else {
            let old_tail_order = &mut self.order_arena.order_book[price_level_record.tail_order_idx as usize];
            old_tail_order.next = order_arena_idx;
            let order = &mut self.order_arena.order_book[order_arena_idx as usize];
            order.next = NULL_INDEX_32;
            order.prev = price_level_record.tail_order_idx;
            order.price_level_arena_idx = price_arena_id;
            price_level_record.tail_order_idx = order_arena_idx;
        }

        price_arena_id
    }

    fn remove_order_from_price_level(&mut self, order_arena_idx: u32) {
        let order_arena = &self.order_arena;
        let price_arena = &mut self.price_arena;
        let order_details = &order_arena.order_book[order_arena_idx as usize];
        if order_details.qty == 0 {
            panic!("Order ID was used to access an invalid order during a cancel attempt.");
        }
        let (price, is_bid) = (order_details.price, order_details.is_bid);
        let (prev, next) = (order_details.prev, order_details.next);
        let price_arena_id = price_arena.price_level_exists(price, is_bid);
        if price_arena_id == NULL_INDEX_32 {
            panic!("Price ID was not found in the price memory.");
        }

        let price_level_record = &mut price_arena.price_level_book[price_arena_id as usize];
        /* This function is only responsible for setting prev and next in the price_level struct. */
        if price_level_record.head_order_idx == order_arena_idx {
            price_level_record.head_order_idx = next;
        }
        if price_level_record.tail_order_idx == order_arena_idx {
            price_level_record.tail_order_idx = prev;
        }

        /* Garbage collection */
        if price_level_record.head_order_idx == NULL_INDEX_32 {
            let relevant_price_map = if is_bid { &mut price_arena.bids } else { &mut price_arena.asks };
            relevant_price_map.remove(&price);
            price_arena.dealloc(price_arena_id);
        }
    }
}

pub struct OrderArena {
    pub order_book: Vec<Order>,
    pub open_addressing_table: Vec<OpenAddressingRecord>,
    next_free_idx: u32,
}

pub struct PriceArena {
    pub price_level_book: Vec<PriceLevel>,
    pub bids: BTreeMap<u64, u32>,
    pub asks: BTreeMap<u64, u32>,
    next_free_idx: u32,
}

#[repr(C, align(32))]
pub struct PriceLevel {
    pub price: u64,
    /* LL of head and tail of active orders at this price */
    pub head_order_idx: u32,
    pub tail_order_idx: u32,
    pub next: u32, /* track next free element when this struct is not in use. if in use and when the memory is full, this will be equivalent to MAX. */
}

impl PriceArena {
    pub fn new() -> PriceArena {
        let mut price_level_vec: Vec<PriceLevel> = Vec::with_capacity(PRICE_ARENA_CAPACITY);

        for i in 0..PRICE_ARENA_CAPACITY {
            price_level_vec.push(PriceLevel {
                price: 0,
                head_order_idx: NULL_INDEX_32,
                tail_order_idx: NULL_INDEX_32,
                next: if i == PRICE_ARENA_CAPACITY - 1 { NULL_INDEX_32 } else { (i + 1) as u32 }
            });
        }

        Self {
            price_level_book: price_level_vec,
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            next_free_idx: 0,
        }
    }

    fn alloc(&mut self) -> u32 {
        let idx = self.next_free_idx;
        if idx == NULL_INDEX_32 {
            panic!("Either the price level book has reached its maximum memory capacity, or a double allocation has occurred.");
        }
        let next_free_index = self.price_level_book[idx as usize].next;
        self.next_free_idx = next_free_index;
        idx
    }

    fn dealloc(&mut self, arena_id: u32) {
        let price_level_record = &mut self.price_level_book[arena_id as usize];

        price_level_record.head_order_idx = NULL_INDEX_32;
        price_level_record.tail_order_idx = NULL_INDEX_32;
        price_level_record.next = self.next_free_idx;
        self.next_free_idx = arena_id;
    }

    fn get_or_create_price_level(&mut self, price_level: u64, is_bid: bool) -> u32 {
        let mut price_arena_id: u32 = self.price_level_exists(price_level, is_bid);
        /* Check if existing, and create if nonexistent */
        if price_arena_id == NULL_INDEX_32 {
            price_arena_id = self.alloc();
            let relevant_price_map = if is_bid { &mut self.bids } else { &mut self.asks };
            relevant_price_map.insert(price_level, price_arena_id);
            let created_price_level = &mut self.price_level_book[price_arena_id as usize];
            created_price_level.price = price_level;
            created_price_level.next = NULL_INDEX_32; /* describing non-free element */
        }

        if price_arena_id == NULL_INDEX_32 {
            panic!("Something went wrong while trying to add a price level to the map.");
        }

        price_arena_id
    }

    fn price_level_exists(&mut self, price_level: u64, is_bid: bool) -> u32 {
        let relevant_price_map = if is_bid { &mut self.bids } else { &mut self.asks };
        /* Check if existing, and create if nonexistent */
        let mut price_arena_id: u32 = NULL_INDEX_32;
        if relevant_price_map.contains_key(&price_level) {
            price_arena_id = relevant_price_map[&price_level];
        }
        price_arena_id
    }

}

impl OrderArena {
    pub fn new() -> OrderArena {
        let mut order_book_vec: Vec<Order> = Vec::with_capacity(ORDER_BOOK_CAPACITY);

        for i in 0..ORDER_BOOK_CAPACITY {
            order_book_vec.push(Order {
                user_id: 0,
                price: 0,
                qty: 0,
                next: if i < ORDER_BOOK_CAPACITY - 1 { (i + 1) as u32 } else { NULL_INDEX_32 },
                prev: NULL_INDEX_32,
                order_id: 0,
                price_level_arena_idx: NULL_INDEX_32,
                is_bid: false,
            });
        }

        Self {
            order_book: order_book_vec,
            open_addressing_table: vec![OpenAddressingRecord { order_id: 0, arena_id: NULL_INDEX_32 }; OPEN_ADDRESSING_TABLE_CAPACITY],
            next_free_idx: 0,
        }
    }
    pub fn add_order(&mut self, order_id: u64) -> u32 {
        let idx = self.next_free_idx;
        if idx == NULL_INDEX_32 {
            panic!("The order book has reached its maximum memory capacity.");
        }
        let next_free_index = self.order_book[idx as usize].next;
        self.next_free_idx = next_free_index;

        if self.order_book[idx as usize].qty != 0 {
            panic!("An order table double allocation has occurred.")
        }

        self.order_book[idx as usize].order_id = order_id;
        self.order_book[idx as usize].next = NULL_INDEX_32;
        self.order_book[idx as usize].prev = NULL_INDEX_32;

        /* Alloc in Open Addressing Map, looping around if no space found */
        let mut success = false;
        let mut hashed_index = custom_mod(order_id, OPEN_ADDRESSING_TABLE_CAPACITY);
        for _ in 0..OPEN_ADDRESSING_TABLE_CAPACITY {
            if self.open_addressing_table[hashed_index].arena_id == NULL_INDEX_32 {
                let record = &mut self.open_addressing_table[hashed_index];
                record.arena_id = idx;
                record.order_id = order_id;
                success = true;
                break;
            }
            hashed_index += 1;
            hashed_index = custom_mod(hashed_index as u64, OPEN_ADDRESSING_TABLE_CAPACITY);
        }
        if !success {
            panic!("The open addressing table has reached its maximum memory capacity.")
        }
        idx
    }

    pub fn get_arena_idx_from_order_id(&mut self, order_id: u64) -> u32 {
        let mut hashed_index = custom_mod(order_id, OPEN_ADDRESSING_TABLE_CAPACITY);
        let mut arena_id = NULL_INDEX_32;
        for _ in 0..OPEN_ADDRESSING_TABLE_CAPACITY {
            let record = &mut self.open_addressing_table[hashed_index];

            if record.order_id == order_id && record.arena_id != NULL_INDEX_32 {
                arena_id = record.arena_id;
                record.arena_id = NULL_INDEX_32;
                break;
            }
            hashed_index += 1;
            hashed_index = custom_mod(hashed_index as u64, OPEN_ADDRESSING_TABLE_CAPACITY);
        }

        if arena_id == NULL_INDEX_32 {
            panic!("The specified record with order ID {} was not successfully found.", order_id);
        }
        arena_id
    }

    pub fn remove_order(&mut self, order_arena_idx: u32) {
        /* Free from order book */
        let (prev, next) = {
            let record = &mut self.order_book[order_arena_idx as usize];
            (record.prev, record.next)
        };

        if prev != NULL_INDEX_32 {
            self.order_book[prev as usize].next = next;
        }

        if next != NULL_INDEX_32 {
            self.order_book[next as usize].prev = prev;
        }

        let order_book_record = &mut self.order_book[order_arena_idx as usize];

        order_book_record.qty = 0;
        order_book_record.next = self.next_free_idx;
        order_book_record.prev = NULL_INDEX_32;
        order_book_record.price_level_arena_idx = NULL_INDEX_32;
        self.next_free_idx = order_arena_idx;
    }
}

#[repr(C)]
#[derive(Debug)]
pub struct Order {
    user_id: u64,
    price: u64,
    qty: u32,
    next: u32, /* for price-level tree tracking */
    prev: u32, /* for price-level tree tracking */
    order_id: u64,
    price_level_arena_idx: u32,
    is_bid: bool,
}

#[repr(C, align(16))]
#[derive(Clone)]
pub struct OpenAddressingRecord {
    order_id: u64,
    arena_id: u32,
}