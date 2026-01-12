pub const ORDER_BOOK_CAPACITY: usize = 1048576;
pub const PRICE_ARENA_CAPACITY: usize = 1048576;
pub const OPEN_ADDRESSING_TABLE_CAPACITY: usize = 2097152;
pub const NULL_INDEX_32: u32 = u32::MAX;

pub fn custom_mod(value: u64, pow_of_2: usize) -> usize {
    // No internal validation to check power-of-2 compliance.
    (value as usize) & (pow_of_2 - 1)
}