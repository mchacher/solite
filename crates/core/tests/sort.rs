//! The program's one stable sort (spec 106): the same order as `std`'s stable sort.

use solite_core::sort::{order, sort, sort_by, sort_by_key};

/// A small deterministic generator, so the cases are the same on every run.
fn numbers(seed: u64, n: usize, range: u64) -> Vec<u64> {
    let mut x = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (0..n)
        .map(|_| {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (x >> 33) % range
        })
        .collect()
}

#[test]
fn an_empty_list_and_a_single_element_are_left_as_they_are() {
    let mut empty: Vec<u32> = vec![];
    sort(&mut empty);
    assert!(empty.is_empty());
    let mut one = vec![7];
    sort(&mut one);
    assert_eq!(one, vec![7]);
    assert!(order(0, &mut |_, _| unreachable!()).is_empty());
}

#[test]
fn sorted_reversed_and_equal_lists_come_out_sorted() {
    let mut sorted: Vec<u32> = (0..50).collect();
    sort(&mut sorted);
    assert_eq!(sorted, (0..50).collect::<Vec<_>>());
    let mut reversed: Vec<u32> = (0..50).rev().collect();
    sort(&mut reversed);
    assert_eq!(reversed, (0..50).collect::<Vec<_>>());
    let mut equal = vec![3u32; 17];
    sort(&mut equal);
    assert_eq!(equal, vec![3u32; 17]);
}

#[test]
fn equal_keys_keep_their_first_order() {
    // (key, position before the sort): a stable sort keeps the positions rising within a key.
    let keys = numbers(1, 200, 5);
    let mut items: Vec<(u64, usize)> = keys.iter().copied().zip(0..).collect();
    sort_by_key(&mut items, |item| item.0);
    for pair in items.windows(2) {
        assert!(pair[0].0 < pair[1].0 || (pair[0].0 == pair[1].0 && pair[0].1 < pair[1].1));
    }
}

#[test]
fn the_order_is_std_stable_sorts_for_many_lists() {
    for seed in 0..200 {
        let n = (seed as usize * 7) % 97;
        let keys = numbers(seed, n, 10);
        let mut ours: Vec<(u64, usize)> = keys.iter().copied().zip(0..).collect();
        let mut theirs = ours.clone();
        sort_by(&mut ours, |a, b| b.0.cmp(&a.0));
        theirs.sort_by_key(|a| std::cmp::Reverse(a.0));
        assert_eq!(ours, theirs, "seed {seed}, {n} items");
    }
}

#[test]
fn a_list_of_a_thousand_strings_is_sorted_like_std() {
    let mut ours: Vec<String> = numbers(42, 1000, 1_000_000)
        .into_iter()
        .map(|n| format!("item-{n}"))
        .collect();
    let mut theirs = ours.clone();
    sort(&mut ours);
    theirs.sort();
    assert_eq!(ours, theirs);
}
