//! Small bounded LRU for disposable computed/network results (port of `BoundedCache.kt`).
//! Never used for authoritative user data. Implementation migrated to `k4_core::cache`
//! (same eviction semantics; k4-core additionally exposes len/is_empty/clear/remove_keys).

pub use k4_core::cache::BoundedCache;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_least_recently_used() {
        let c: BoundedCache<String, i32> = BoundedCache::new(3);
        c.set("a".into(), 1);
        c.set("b".into(), 2);
        c.set("c".into(), 3);
        assert_eq!(c.get(&"a".to_string()), Some(1)); // a now most-recent
        c.set("d".into(), 4); // evicts b
        assert_eq!(c.get(&"b".to_string()), None);
        assert_eq!(c.get(&"a".to_string()), Some(1));
        assert_eq!(c.get(&"c".to_string()), Some(3));
        assert_eq!(c.get(&"d".to_string()), Some(4));
    }

    #[test]
    fn capacity_is_a_hard_bound_even_after_many_inserts() {
        let c: BoundedCache<u32, u32> = BoundedCache::new(128);
        for key in 0..10_000 { c.set(key, key); }
        // exactly the last 128 keys survive (9872..=9999)
        assert_eq!(c.get(&9_999), Some(9_999));
        assert_eq!(c.get(&9_872), Some(9_872));
        assert_eq!(c.get(&9_871), None);
        assert_eq!(c.len(), 128);
    }

    #[test]
    fn overwrite_does_not_grow_and_remove_works() {
        let c: BoundedCache<String, i32> = BoundedCache::new(128);
        for i in 0..500 {
            c.set(format!("k{i}"), i);
        }
        assert_eq!(c.get(&"k499".to_string()), Some(499));
        assert_eq!(c.get(&"k0".to_string()), None);
        // overwrite in place: value changes, no eviction of neighbours
        c.set("k499".to_string(), 4990);
        assert_eq!(c.get(&"k499".to_string()), Some(4990));
        assert_eq!(c.get(&"k498".to_string()), Some(498));
        assert_eq!(c.remove(&"k498".to_string()), Some(498));
        assert_eq!(c.get(&"k498".to_string()), None);
        assert_eq!(c.remove(&"k498".to_string()), None);
    }

    #[test]
    fn capacity_zero_is_clamped() {
        let c: BoundedCache<String, i32> = BoundedCache::new(0);
        c.set("x".into(), 1);
        assert_eq!(c.get(&"x".to_string()), Some(1));
    }
}
