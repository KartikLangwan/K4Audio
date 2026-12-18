//! Small bounded LRU for disposable computed/network results (port of the
//! Kotlin `BoundedCache` in `windows/.../BoundedCache.kt`, as already ported
//! in Tauri `cache.rs`). Never used for authoritative user data. Capacity is
//! small (128/512 in callers), so a VecDeque order list is fine.
//!
//! Kotlin parity notes: `get` refreshes recency (access-order LinkedHashMap),
//! `remove` returns the old value, and Kotlin's `removeKeys(predicate)` is
//! ported as `remove_keys`. Kotlin `require(capacity > 0)` becomes a clamp
//! to 1, as in the Tauri port (a cache that refuses to exist helps nobody).

use crate::lock;
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::sync::Mutex;

pub struct BoundedCache<K, V>
where
    K: Eq + Hash + Clone,
{
    capacity: usize,
    inner: Mutex<Inner<K, V>>,
}

struct Inner<K, V> {
    values: HashMap<K, V>,
    order: VecDeque<K>, // front = least recently used
}

impl<K, V> BoundedCache<K, V>
where
    K: Eq + Hash + Clone,
{
    pub fn new(capacity: usize) -> Self {
        BoundedCache {
            capacity: capacity.max(1),
            inner: Mutex::new(Inner {
                values: HashMap::new(),
                order: VecDeque::new(),
            }),
        }
    }

    pub fn get(&self, key: &K) -> Option<V>
    where
        V: Clone,
    {
        let mut g = lock(&self.inner);
        let v = g.values.get(key)?.clone();
        touch(&mut g.order, key);
        Some(v)
    }

    pub fn set(&self, key: K, value: V) {
        let mut g = lock(&self.inner);
        if !g.values.contains_key(&key) {
            g.order.push_back(key.clone());
            while g.values.len() >= self.capacity {
                match g.order.pop_front() {
                    Some(old) => {
                        g.values.remove(&old);
                    }
                    None => break,
                }
            }
        } else {
            touch(&mut g.order, &key);
        }
        g.values.insert(key, value);
    }

    pub fn remove(&self, key: &K) -> Option<V> {
        let mut g = lock(&self.inner);
        let v = g.values.remove(key);
        if v.is_some() {
            g.order.retain(|k| k != key);
        }
        v
    }

    /// Drop every key matching `predicate`; returns how many were dropped.
    /// (Kotlin `removeKeys`.)
    pub fn remove_keys(&self, predicate: impl Fn(&K) -> bool) -> usize {
        let mut g = lock(&self.inner);
        let before = g.values.len();
        g.values.retain(|k, _| !predicate(k));
        let dropped = before - g.values.len();
        if dropped > 0 {
            g.order.retain(|k| !predicate(k));
        }
        dropped
    }

    pub fn len(&self) -> usize {
        lock(&self.inner).values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&self) {
        let mut g = lock(&self.inner);
        g.values.clear();
        g.order.clear();
    }
}

fn touch<K: Eq + Clone>(order: &mut VecDeque<K>, key: &K) {
    if let Some(pos) = order.iter().position(|k| k == key) {
        if let Some(k) = order.remove(pos) {
            order.push_back(k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_least_recently_used() {
        // Tauri cache test.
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
        // Tauri cache test.
        let c: BoundedCache<u32, u32> = BoundedCache::new(128);
        for key in 0..10_000 {
            c.set(key, key);
        }
        assert_eq!(c.get(&9_999), Some(9_999));
        assert_eq!(c.get(&9_872), Some(9_872));
        assert_eq!(c.get(&9_871), None);
        assert_eq!(c.len(), 128);
    }

    #[test]
    fn overwrite_does_not_grow_and_remove_works() {
        // Tauri cache test.
        let c: BoundedCache<String, i32> = BoundedCache::new(128);
        for i in 0..500 {
            c.set(format!("k{i}"), i);
        }
        assert_eq!(c.get(&"k499".to_string()), Some(499));
        assert_eq!(c.get(&"k0".to_string()), None);
        c.set("k499".to_string(), 4990);
        assert_eq!(c.get(&"k499".to_string()), Some(4990));
        assert_eq!(c.get(&"k498".to_string()), Some(498));
        assert_eq!(c.remove(&"k498".to_string()), Some(498));
        assert_eq!(c.get(&"k498".to_string()), None);
        assert_eq!(c.remove(&"k498".to_string()), None);
    }

    #[test]
    fn capacity_zero_is_clamped() {
        // Tauri cache test, plus the Kotlin `require(capacity > 0)` contrast.
        let c: BoundedCache<String, i32> = BoundedCache::new(0);
        c.set("x".into(), 1);
        assert_eq!(c.get(&"x".to_string()), Some(1));
    }

    #[test]
    fn refusal_cache_shape_evicts_lru_not_wholesale() {
        // Tauri resolver test: BoundedCache(512) refusal caches.
        let cache: BoundedCache<String, ()> = BoundedCache::new(512);
        for i in 0..600 {
            cache.set(format!("id{i}"), ());
        }
        assert!(cache.get(&"id0".to_string()).is_none(), "oldest evicted");
        assert!(cache.get(&"id100".to_string()).is_some(), "mid entries survive");
        assert!(cache.get(&"id599".to_string()).is_some(), "newest survives");
    }

    #[test]
    fn remove_keys_and_clear() {
        let c: BoundedCache<String, i32> = BoundedCache::new(16);
        c.set("keep".into(), 1);
        c.set("drop1".into(), 2);
        c.set("drop2".into(), 3);
        assert_eq!(c.remove_keys(|k| k.starts_with("drop")), 2);
        assert_eq!(c.len(), 1);
        assert_eq!(c.get(&"keep".to_string()), Some(1));
        assert_eq!(c.remove_keys(|k| k.starts_with("drop")), 0);
        c.clear();
        assert!(c.is_empty());
        assert_eq!(c.get(&"keep".to_string()), None);
    }

    #[test]
    fn get_on_empty_and_missing_is_none() {
        let c: BoundedCache<String, i32> = BoundedCache::new(4);
        assert!(c.is_empty());
        assert_eq!(c.get(&"nope".to_string()), None);
        assert_eq!(c.remove(&"nope".to_string()), None);
    }
}
