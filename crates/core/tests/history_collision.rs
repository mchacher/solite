//! A hash collision of two series (spec 116, R1.6): forced through the test hook, so this test
//! has a binary of its own (the hook is global).

use solite_core::devices::Id;
use solite_core::equipments::Alias;
use solite_core::history::{History, set_hash_mask_for_tests};

const NOW: u64 = 1_795_252_323_120;

#[test]
fn two_series_whose_hashes_collide_are_not_both_recorded() {
    // Every hash is 0: the 64 bits collide; the short check still tells the series apart.
    set_hash_mask_for_tests(0);
    let mut history = History::new();
    history.set_ready(NOW, None);
    let (first, second) = (Id::from_random([1; 16]), Id::from_random([2; 16]));
    let alias = Alias::new("temperature");
    history.record(&first, &alias, 20.0, NOW, &|_, _| true);
    history.record(&second, &alias, 30.0, NOW, &|_, _| true);
    history.record(&second, &alias, 31.0, NOW + 1000, &|_, _| true);
    assert_eq!(history.len(), 1, "the second series is not recorded");
    assert!(history.place_of(&first, "temperature").is_some());
    assert!(history.place_of(&second, "temperature").is_none());
    set_hash_mask_for_tests(u64::MAX);
}
