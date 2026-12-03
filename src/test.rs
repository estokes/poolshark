use super::global::{
    arc::{Arc, TArc},
    Pool, RawPool,
};
use crate::{local::LPooled, Discriminant, IsoPoolable, LocationId, Poolable};
use ahash::{AHashMap, AHashSet};
use fxhash::{FxHashMap, FxHashSet};
use indexmap::{IndexMap, IndexSet};
use std::collections::{HashMap, HashSet, VecDeque};

/* run the test suite under valgrind before release and paste the result here

2026-02-09 11:34 EST

test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 77.22s

==5919==
==5919== HEAP SUMMARY:
==5919==     in use at exit: 592 bytes in 2 blocks
==5919==   total heap usage: 86,660 allocs, 86,658 frees, 251,435,261 bytes allocated
==5919==
==5919== LEAK SUMMARY:
==5919==    definitely lost: 0 bytes in 0 blocks
==5919==    indirectly lost: 0 bytes in 0 blocks
==5919==      possibly lost: 48 bytes in 1 blocks
==5919==    still reachable: 544 bytes in 1 blocks
==5919==         suppressed: 0 bytes in 0 blocks
==5919== Rerun with --leak-check=full to see details of leaked memory
==5919==
==5919== For lists of detected and suppressed errors, rerun with: -s
==5919== ERROR SUMMARY: 0 errors from 0 contexts (suppressed: 0 from 0)

*/

const PASSES: usize = if cfg!(miri) { 3 } else { 100 };

////////// normal pool tests //////////

#[test]
fn normal_pool_string() {
    for _ in 0..PASSES {
        let pool: Pool<String> = Pool::new(1024, 1024);
        let mut v0 = pool.take();
        let mut v1 = pool.take();
        v0.reserve(100);
        v1.reserve(100);
        let (v0c, v1c) = (v0.capacity(), v1.capacity());
        for _ in 0..PASSES {
            drop(v0);
            drop(v1);
            v0 = pool.take();
            v1 = pool.take();
            assert_eq!(v0.capacity(), v0c);
            assert_eq!(v1.capacity(), v1c);
            assert_eq!(v0.len(), 0);
            assert_eq!(v1.len(), 0);
            for _ in 0..100 {
                v0.push('c');
                v1.push('c');
            }
            assert_eq!(pool.try_take(), None);
        }
        // vectors larger than 1024 will not be saved in the pool
        for _ in 0..PASSES {
            assert_eq!(pool.try_take(), None);
            let mut v2 = pool.take();
            assert_eq!(v2.capacity(), 0);
            v2.reserve(1025);
            for _ in 0..1025 {
                v2.push('c');
            }
        }
        // add to pool
        drop(v0);
        // add to pool
        drop(v1);
        // should drop everything in the pool run under valgrind leak
        // check to ensure both v0 and v1 are actually freed
        drop(pool);
    }
}

macro_rules! mk_normal_pool_veclike {
    ($vec:ident, $push:ident) => {{
        for _ in 0..PASSES {
            let pool: Pool<$vec<usize>> = Pool::new(1024, 1024);
            let mut v0 = pool.take();
            let mut v1 = pool.take();
            v0.reserve(100);
            v1.reserve(100);
            let (v0c, v1c) = (v0.capacity(), v1.capacity());
            for _ in 0..PASSES {
                drop(v0);
                drop(v1);
                v0 = pool.take();
                v1 = pool.take();
                assert_eq!(v0.capacity(), v0c);
                assert_eq!(v1.capacity(), v1c);
                assert_eq!(v0.len(), 0);
                assert_eq!(v1.len(), 0);
                for i in 0..100 {
                    v0.$push(i);
                    v1.$push(i);
                }
                assert_eq!(pool.try_take(), None);
            }
            // vectors larger than 1024 will not be saved in the pool
            for _ in 0..PASSES {
                assert_eq!(pool.try_take(), None);
                let mut v2 = pool.take();
                assert_eq!(v2.capacity(), 0);
                v2.reserve(1025);
                for i in 0..1025 {
                    v2.$push(i);
                }
            }
            // add to pool
            drop(v0);
            // add to pool
            drop(v1);
            // should drop everything in the pool run under valgrind leak
            // check to ensure both v0 and v1 are actually freed
            drop(pool);
        }
    }};
}

#[test]
fn normal_pool_vec() {
    mk_normal_pool_veclike!(Vec, push)
}

#[test]
fn normal_pool_vecdeque() {
    mk_normal_pool_veclike!(VecDeque, push_back)
}

macro_rules! mk_normal_pool_hashmap {
    ($hash:ident) => {{
        for _ in 0..PASSES {
            let pool: Pool<$hash<usize, usize>> = Pool::new(1024, 1024);
            let mut v0 = pool.take();
            let mut v1 = pool.take();
            v0.reserve(100);
            v1.reserve(100);
            let (v0c, v1c) = (v0.capacity(), v1.capacity());
            for i in 0..PASSES {
                drop(v0);
                drop(v1);
                v0 = pool.take();
                v1 = pool.take();
                assert_eq!(v0.capacity(), v0c);
                assert_eq!(v1.capacity(), v1c);
                assert_eq!(v0.len(), 0);
                assert_eq!(v1.len(), 0);
                for j in 0..100 {
                    v0.insert(j, i);
                    v1.insert(j, i);
                }
                assert_eq!(pool.try_take(), None);
            }
            drop(v0);
            drop(v1);
            drop(pool);
        }
    }};
}

#[test]
fn normal_pool_hashmap() {
    mk_normal_pool_hashmap!(HashMap)
}

#[test]
fn normal_pool_fxhashmap() {
    mk_normal_pool_hashmap!(FxHashMap)
}

#[test]
fn normal_pool_ahashmap() {
    mk_normal_pool_hashmap!(AHashMap)
}

#[test]
fn normal_pool_indexmap() {
    mk_normal_pool_hashmap!(IndexMap)
}

macro_rules! mk_normal_pool_hashset {
    ($hash:ident) => {{
        for _ in 0..PASSES {
            let pool: Pool<$hash<usize>> = Pool::new(1024, 1024);
            let mut v0 = pool.take();
            let mut v1 = pool.take();
            v0.reserve(100);
            v1.reserve(100);
            let (v0c, v1c) = (v0.capacity(), v1.capacity());
            for i in 0..PASSES {
                drop(v0);
                drop(v1);
                v0 = pool.take();
                v1 = pool.take();
                assert_eq!(v0.capacity(), v0c);
                assert_eq!(v1.capacity(), v1c);
                assert_eq!(v0.len(), 0);
                assert_eq!(v1.len(), 0);
                for j in 0..100 {
                    v0.insert(j + i);
                    v1.insert(j + i);
                }
                assert_eq!(pool.try_take(), None);
            }
            drop(v0);
            drop(v1);
            drop(pool);
        }
    }};
}

#[test]
fn normal_pool_hashset() {
    mk_normal_pool_hashset!(HashSet)
}

#[test]
fn normal_pool_fxhashset() {
    mk_normal_pool_hashset!(FxHashSet)
}

#[test]
fn normal_pool_ahashset() {
    mk_normal_pool_hashset!(AHashSet)
}

#[test]
fn normal_pool_indexset() {
    mk_normal_pool_hashset!(IndexSet)
}

////////// local pool tests //////////

#[test]
fn local_pool_string() {
    for _ in 0..PASSES {
        let mut v0 = LPooled::<String>::take();
        let mut v1 = LPooled::<String>::take();
        v0.reserve(100);
        v1.reserve(100);
        let (v0c, v1c) = (v0.capacity(), v1.capacity());
        for _ in 0..PASSES {
            drop(v0);
            drop(v1);
            v0 = LPooled::take();
            v1 = LPooled::take();
            assert_eq!(v0.capacity(), v0c);
            assert_eq!(v1.capacity(), v1c);
            assert_eq!(v0.len(), 0);
            assert_eq!(v1.len(), 0);
            for _ in 0..100 {
                v0.push('c');
                v1.push('c');
            }
        }
        // vectors larger than 1024 will not be saved in the pool
        for _ in 0..PASSES {
            let mut v2 = LPooled::<String>::take();
            assert_eq!(v2.capacity(), 0);
            v2.reserve(1025);
            for _ in 0..1025 {
                v2.push('c');
            }
        }
        // add to pool
        drop(v0);
        // add to pool
        drop(v1);
    }
}

macro_rules! mk_local_pool_veclike {
    ($vec:ident, $alt:ident, $push:ident) => {{
        for _ in 0..PASSES {
            let mut v0 = LPooled::<$vec<i32>>::take();
            let mut v1 = LPooled::<$vec<usize>>::take();
            let mut v2 = LPooled::<$alt<usize>>::take();
            let d0 = <$vec<i32> as IsoPoolable>::DISCRIMINANT;
            let d1 = <$vec<usize> as IsoPoolable>::DISCRIMINANT;
            let d2 = <$alt<usize> as IsoPoolable>::DISCRIMINANT;
            assert!(d0 != d1);
            assert!(d0 != d2);
            assert!(d1 != d2);
            v0.reserve(100);
            v1.reserve(100);
            v2.reserve(100);
            let (v0c, v1c, v2c) = (v0.capacity(), v1.capacity(), v2.capacity());
            for _ in 0..PASSES {
                drop(v0);
                drop(v1);
                drop(v2);
                v0 = LPooled::<$vec<i32>>::take();
                v1 = LPooled::<$vec<usize>>::take();
                v2 = LPooled::<$alt<usize>>::take();
                assert_eq!(v0.capacity(), v0c);
                assert_eq!(v1.capacity(), v1c);
                assert_eq!(v2.capacity(), v2c);
                assert_eq!(v0.len(), 0);
                assert_eq!(v1.len(), 0);
                assert_eq!(v2.len(), 0);
                for i in 0..100 {
                    v0.$push(i);
                    v1.$push(i as usize);
                }
                v2.extend(0..100);
            }
        }
    }};
}

#[test]
fn local_pool_vec() {
    mk_local_pool_veclike!(Vec, VecDeque, push)
}

#[test]
fn local_pool_vecdeque() {
    mk_local_pool_veclike!(VecDeque, Vec, push_back)
}

// XCR claude for claude: [test-gap/medium] `check_ptr` is given the handle, a
// local of the test, so it compares that local's stack address and says
// nothing about what the pool handed back. Natively the local keeps one slot
// and the assertion cannot fail. Under Miri the address differs between
// passes of the loop, so every `local_pool_*` test fails here and Miri never
// reaches the unsafe code these tests cover. In `mk_local_pool_hashmap` and
// `mk_local_pool_hashset` it is the only assertion about pooling: those
// tests pass if the pool hands back a new map every time. Evidence:
// `cargo +nightly miri test --lib -- local_pool` fails 11 of 11 at this
// assertion after (loc-id-01), and the three I ran on 0.2.11 as published
// (`local_pool_vec`, `local_pool_vecdeque`, `local_pool_hashmap`) fail the
// same way; with the assertion off all 11 pass under Stacked Borrows and
// Tree Borrows. Fix: remove `check_ptr`, and in the two local hash macros
// assert the capacity is kept across drop and take, as
// `mk_local_pool_veclike` does. The loops then take Miri about an hour per
// aliasing model; fewer passes under `cfg(miri)` would make that run
// routine. `normal_pool_*` use it too and were not run under Miri.
// (check-ptr-01)
// 2026-12-03 claude: Eric (2026-12-03): "please fix the test gap". check_ptr is
// gone. mk_local_pool_hashmap and mk_local_pool_hashset now reserve, drop,
// take, and assert the capacity is kept and the container is empty, as the vec
// macro does; the third container of mk_local_pool_veclike, which only
// check_ptr had touched, gets the same. local_pool_string took its oversized
// strings from a global pool it never fed, so nothing tested the local pool's
// size limit; it takes them from the local pool now. PASSES is 3 under Miri and
// 100 otherwise. What catches a regression: with local::insert_raw_inner
// changed to pool nothing, the 8 local hash tests passed before and all 11
// local_pool_* tests fail now; with its max_capacity test removed all 11 passed
// before and local_pool_string fails now. Under Miri the whole suite (26 unit
// tests, tests/other_crate.rs, 12 doc tests) passes in under a minute for each
// of Stacked Borrows and Tree Borrows; that is the first run of normal_pool_*,
// tarc_pool and arc_pool there. Valgrind on the unit tests: 0 errors, the leak
// summary unchanged, 247 s where it was 219 s.
macro_rules! mk_local_pool_hashmap {
    ($hash:ident, $alt:ident) => {{
        let d0 = <$hash<i32, i32> as IsoPoolable>::DISCRIMINANT;
        let d1 = <$hash<usize, usize> as IsoPoolable>::DISCRIMINANT;
        let d2 = <$alt<usize, usize> as IsoPoolable>::DISCRIMINANT;
        assert!(d0 != d1);
        assert!(d0 != d2);
        assert!(d1 != d2);
        for _ in 0..PASSES {
            let mut hm0 = LPooled::<$hash<i32, i32>>::take();
            let mut hm1 = LPooled::<$hash<usize, usize>>::take();
            let mut hm2 = LPooled::<$alt<usize, usize>>::take();
            hm0.reserve(100);
            hm1.reserve(100);
            hm2.reserve(100);
            let (hm0c, hm1c, hm2c) = (hm0.capacity(), hm1.capacity(), hm2.capacity());
            for _ in 0..PASSES {
                drop(hm0);
                drop(hm1);
                drop(hm2);
                hm0 = LPooled::take();
                hm1 = LPooled::take();
                hm2 = LPooled::take();
                assert_eq!(hm0.capacity(), hm0c);
                assert_eq!(hm1.capacity(), hm1c);
                assert_eq!(hm2.capacity(), hm2c);
                assert_eq!(hm0.len(), 0);
                assert_eq!(hm1.len(), 0);
                assert_eq!(hm2.len(), 0);
                hm0.insert(42, 0);
                hm0.insert(0, 42);
                hm1.insert(0, 42);
                hm1.insert(42, 0);
                hm2.insert(0, 0);
                hm2.insert(1, 1);
            }
        }
    }};
}

#[test]
fn local_pool_hashmap() {
    mk_local_pool_hashmap!(HashMap, FxHashMap)
}

#[test]
fn local_pool_fxhashmap() {
    mk_local_pool_hashmap!(FxHashMap, HashMap)
}

#[test]
fn local_pool_ahashmap() {
    mk_local_pool_hashmap!(AHashMap, HashMap)
}

#[test]
fn local_pool_indexmap() {
    mk_local_pool_hashmap!(IndexMap, HashMap)
}

macro_rules! mk_local_pool_hashset {
    ($hash:ident, $alt:ident) => {{
        let d0 = <$hash<i32> as IsoPoolable>::DISCRIMINANT;
        let d1 = <$hash<usize> as IsoPoolable>::DISCRIMINANT;
        let d2 = <$alt<usize> as IsoPoolable>::DISCRIMINANT;
        assert!(d0 != d1);
        assert!(d0 != d2);
        assert!(d1 != d2);
        for _ in 0..PASSES {
            let mut hm0 = LPooled::<$hash<i32>>::take();
            let mut hm1 = LPooled::<$hash<usize>>::take();
            let mut hm2 = LPooled::<$alt<usize>>::take();
            hm0.reserve(100);
            hm1.reserve(100);
            hm2.reserve(100);
            let (hm0c, hm1c, hm2c) = (hm0.capacity(), hm1.capacity(), hm2.capacity());
            for _ in 0..PASSES {
                drop(hm0);
                drop(hm1);
                drop(hm2);
                hm0 = LPooled::take();
                hm1 = LPooled::take();
                hm2 = LPooled::take();
                assert_eq!(hm0.capacity(), hm0c);
                assert_eq!(hm1.capacity(), hm1c);
                assert_eq!(hm2.capacity(), hm2c);
                assert_eq!(hm0.len(), 0);
                assert_eq!(hm1.len(), 0);
                assert_eq!(hm2.len(), 0);
                hm0.insert(42);
                hm0.insert(0);
                hm1.insert(0);
                hm1.insert(42);
                hm2.insert(0);
                hm2.insert(1);
            }
        }
    }};
}

#[test]
fn local_pool_hashset() {
    mk_local_pool_hashset!(HashSet, IndexSet)
}

#[test]
fn local_pool_fxhashset() {
    mk_local_pool_hashset!(FxHashSet, HashSet)
}

#[test]
fn local_pool_ahashset() {
    mk_local_pool_hashset!(AHashSet, HashSet)
}

#[test]
fn local_pool_indexset() {
    mk_local_pool_hashset!(IndexSet, FxHashSet)
}

#[test]
fn a_container_with_padding_comes_back_from_the_local_pool() {
    struct Padded {
        items: Vec<u64>,
        flag: u8,
    }
    impl Poolable for Padded {
        fn empty() -> Self {
            Padded { items: Vec::new(), flag: 0 }
        }

        fn reset(&mut self) {
            self.items.clear();
            self.flag = 0
        }

        fn capacity(&self) -> usize {
            self.items.capacity()
        }
    }
    unsafe impl IsoPoolable for Padded {
        const DISCRIMINANT: Option<Discriminant> = Discriminant::new(location_id!());
    }
    assert!(size_of::<Padded>() > size_of::<Vec<u64>>() + size_of::<u8>());
    let mut p = LPooled::<Padded>::take();
    p.items.reserve(100);
    let cap = p.items.capacity();
    for i in 0..PASSES {
        p.items.push(i as u64);
        p.flag = 1;
        drop(p);
        p = LPooled::take();
        assert_eq!((p.items.len(), p.items.capacity(), p.flag), (0, cap, 0));
    }
}

macro_rules! mk_local_pool_narrow {
    ($field:ty) => {{
        struct Narrow {
            len: $field,
            resets: $field,
        }
        impl Poolable for Narrow {
            fn empty() -> Self {
                Narrow { len: 0, resets: 0 }
            }

            fn reset(&mut self) {
                self.len = 0;
                self.resets += 1
            }

            fn capacity(&self) -> usize {
                1
            }
        }
        unsafe impl IsoPoolable for Narrow {
            const DISCRIMINANT: Option<Discriminant> = Discriminant::new(location_id!());
        }
        assert!(align_of::<Narrow>() < align_of::<usize>());
        let mut s = LPooled::<Narrow>::take();
        for i in 0..PASSES as $field {
            assert_eq!((s.len, s.resets), (0, i));
            s.len = 7;
            drop(s);
            s = LPooled::take();
        }
        size_of::<Narrow>()
    }};
}

#[test]
fn a_container_smaller_than_a_word_comes_back_from_the_local_pool() {
    assert!(mk_local_pool_narrow!(u16) < size_of::<usize>())
}

// only Miri can fail this one: where it is supported, a word read from an
// address that is not aligned to a word returns the right bytes
#[test]
fn a_container_of_a_word_aligned_to_less_comes_back_from_the_local_pool() {
    assert_eq!(mk_local_pool_narrow!(u32), size_of::<usize>())
}

#[test]
fn tarc_pool() {
    for _ in 0..PASSES {
        let pool: RawPool<TArc<String>> = RawPool::new(1024, 1);
        let mut v0 = TArc::new(&pool, "0".to_string());
        let mut v1 = TArc::new(&pool, "0".to_string());
        let v0a = v0.as_ptr().addr();
        let v1a = v1.as_ptr().addr();
        for i in 0..PASSES {
            drop(v0);
            drop(v1);
            v0 = TArc::new(&pool, i.to_string());
            v1 = TArc::new(&pool, i.to_string());
            assert_eq!(v0.as_ptr().addr(), v0a);
            assert_eq!(v1.as_ptr().addr(), v1a);
            assert_eq!(pool.try_take(), None);
            let v2 = v0.clone();
            let v3 = v1.clone();
            // drops v0 and v1, but they won't go back into the pool
            // because strong_count > 1.
            v0 = v2;
            v1 = v3;
            assert_eq!(pool.try_take(), None);
        }
        drop(v0);
        drop(v1);
        drop(pool)
    }
}

#[test]
fn arc_pool() {
    for _ in 0..PASSES {
        let pool: RawPool<Arc<String>> = RawPool::new(1024, 1);
        let mut v0 = Arc::new(&pool, "0".to_string());
        let mut v1 = Arc::new(&pool, "0".to_string());
        let v0a = v0.as_ptr().addr();
        let v1a = v1.as_ptr().addr();
        for i in 0..PASSES {
            drop(v0);
            drop(v1);
            v0 = Arc::new(&pool, i.to_string());
            v1 = Arc::new(&pool, i.to_string());
            assert_eq!(v0.as_ptr().addr(), v0a);
            assert_eq!(v1.as_ptr().addr(), v1a);
            assert_eq!(pool.try_take(), None);
            let v2 = v0.clone();
            let v3 = v1.clone();
            // drops v0 and v1, but they won't go back into the pool
            // because strong_count > 1.
            v0 = v2;
            v1 = v3;
            assert_eq!(pool.try_take(), None);
        }
        drop(v0);
        drop(v1);
        drop(pool)
    }
}

#[test]
fn a_location_is_one_id_whatever_the_parameters() {
    trait Site {
        const ID: LocationId;
    }
    struct A<T>(T);
    struct B<T>(T);
    impl<T> Site for A<T> {
        const ID: LocationId = location_id!();
    }
    impl<T> Site for B<T> {
        const ID: LocationId = location_id!();
    }
    assert_eq!(A::<u8>::ID, A::<[u64; 4]>::ID);
    assert_eq!(B::<u8>::ID, B::<String>::ID);
    assert_ne!(A::<u8>::ID, B::<u8>::ID);
    assert_ne!(
        <Vec<u64> as IsoPoolable>::DISCRIMINANT,
        <VecDeque<u64> as IsoPoolable>::DISCRIMINANT
    );
    assert_ne!(
        <Vec<u64> as IsoPoolable>::DISCRIMINANT,
        <Vec<u32> as IsoPoolable>::DISCRIMINANT
    );
    assert_eq!(
        <Vec<u64> as IsoPoolable>::DISCRIMINANT,
        <Vec<i64> as IsoPoolable>::DISCRIMINANT
    );
}

#[test]
fn a_zero_sized_parameter_takes_its_slot() {
    let id = location_id!();
    assert_ne!(Discriminant::new_p1::<()>(id), Discriminant::new(id));
    assert_ne!(Discriminant::new_p2::<(), u64>(id), Discriminant::new_p2::<u64, ()>(id));
    assert_ne!(
        Discriminant::new_p2_size::<(), u64, 8>(id),
        Discriminant::new_p2_size::<u64, (), 8>(id)
    );
    let full = Discriminant::new_p3::<(), (), ()>(id).unwrap();
    assert!(full.add_param::<u8>().is_none());
    assert!(full.add_size::<8>().is_none());
}
