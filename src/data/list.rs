//! Shared list-highlight arithmetic.

/// Step `selected` by `dy` within a `len`-row list, past either end to the
/// other (0 when the list is empty).
pub fn wrap(selected: usize, dy: i32, len: usize) -> usize {
    match len {
        0 => 0,
        _ => (selected as i32 + dy).rem_euclid(len as i32) as usize,
    }
}
