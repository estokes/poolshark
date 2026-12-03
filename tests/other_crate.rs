//! A pooled container declared outside poolshark, as a dependent crate would

use poolshark::{local::LPooled, location_id, Discriminant, IsoPoolable, Poolable};
use std::{
    collections::{hash_map::RandomState, HashMap},
    marker::PhantomData,
};

struct Pairs<K, V, R>(Vec<(K, V)>, PhantomData<R>);

impl<K, V, R> Poolable for Pairs<K, V, R> {
    fn empty() -> Self {
        Pairs(Vec::new(), PhantomData)
    }

    fn reset(&mut self) {
        self.0.clear()
    }

    fn capacity(&self) -> usize {
        self.0.capacity()
    }
}

unsafe impl<K, V, R> IsoPoolable for Pairs<K, V, R> {
    const DISCRIMINANT: Option<Discriminant> =
        Discriminant::new_p3::<K, V, R>(location_id!());
}

type Map = HashMap<u64, u64, RandomState>;
type Mine = Pairs<u64, u64, RandomState>;

#[test]
fn the_first_pooled_type_of_another_crate_has_a_pool_of_its_own() {
    assert!(<Mine as IsoPoolable>::DISCRIMINANT.is_some());
    assert_ne!(<Mine as IsoPoolable>::DISCRIMINANT, <Map as IsoPoolable>::DISCRIMINANT);
    let mut map: LPooled<Map> = LPooled::take();
    map.insert(1, 2);
    drop(map);
    let mut mine: LPooled<Mine> = LPooled::take();
    assert_eq!((mine.0.len(), mine.0.capacity()), (0, 0));
    mine.0.push((3, 4));
    drop(mine);
    let mine: LPooled<Mine> = LPooled::take();
    assert_eq!(mine.0.len(), 0);
    assert!(mine.0.capacity() >= 1);
    let map: LPooled<Map> = LPooled::take();
    assert!(map.is_empty() && map.capacity() >= 1);
}
