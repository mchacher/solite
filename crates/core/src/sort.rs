//! One stable sort for the whole program (spec 106, D135).
//!
//! `std`'s sort is generic over the element type and the comparator, so the firmware carried one
//! copy of it, about 5.5 KB of code run from flash, for each place that sorts (21 copies, 94 KB,
//! measured on 2026-12-06). This sort orders indices through a comparator passed as `dyn`: its body
//! exists once, and each caller adds only the small generic wrapper that applies the order. The
//! lists it sorts are bounded and short (devices, equipments, Wi-Fi networks, users, file names),
//! so a merge sort on indices costs two `Vec<usize>` of the list's length and no stack buffer.

use std::cmp::Ordering;

/// The indices `0..n` in the stable order `cmp` gives: a bottom-up merge sort, n log n comparisons,
/// equal elements kept in their first order.
#[inline(never)]
pub fn order(n: usize, cmp: &mut dyn FnMut(usize, usize) -> Ordering) -> Vec<usize> {
    let mut from: Vec<usize> = (0..n).collect();
    let mut to = vec![0usize; n];
    let mut width = 1;
    while width < n {
        let mut start = 0;
        while start < n {
            let middle = start.saturating_add(width).min(n);
            let end = start.saturating_add(width.saturating_mul(2)).min(n);
            let (mut left, mut right, mut out) = (start, middle, start);
            while left < middle && right < end {
                // The right one goes first only when strictly smaller: that keeps the sort stable.
                if cmp(from[right], from[left]) == Ordering::Less {
                    to[out] = from[right];
                    right += 1;
                } else {
                    to[out] = from[left];
                    left += 1;
                }
                out += 1;
            }
            to[out..out + (middle - left)].copy_from_slice(&from[left..middle]);
            out += middle - left;
            to[out..out + (end - right)].copy_from_slice(&from[right..end]);
            start = end;
        }
        std::mem::swap(&mut from, &mut to);
        width = width.saturating_mul(2);
    }
    from
}

/// Sorts `items` stably by `cmp`, as `slice::sort_by`.
pub fn sort_by<T>(items: &mut [T], mut cmp: impl FnMut(&T, &T) -> Ordering) {
    if items.len() < 2 {
        return;
    }
    let order = order(items.len(), &mut |a, b| cmp(&items[a], &items[b]));
    apply(items, &order);
}

/// Sorts `items` stably by the key `key` gives, as `slice::sort_by_key`.
pub fn sort_by_key<T, K: Ord>(items: &mut [T], mut key: impl FnMut(&T) -> K) {
    sort_by(items, |a, b| key(a).cmp(&key(b)));
}

/// Sorts `items` in their natural order, as `slice::sort`.
pub fn sort<T: Ord>(items: &mut [T]) {
    sort_by(items, Ord::cmp);
}

/// Moves the elements so that position `j` holds the element that was at `order[j]`, by swaps.
fn apply<T>(items: &mut [T], order: &[usize]) {
    // Where each element currently at `i` must go.
    let mut target = vec![0usize; order.len()];
    for (place, &was) in order.iter().enumerate() {
        target[was] = place;
    }
    for i in 0..items.len() {
        while target[i] != i {
            let j = target[i];
            items.swap(i, j);
            target.swap(i, j);
        }
    }
}
