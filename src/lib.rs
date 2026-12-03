//! A high-performance object pool that reuses allocations instead of freeing them.
//!
//! # Quick Start
//!
//! ```
//! use poolshark::local::LPooled;
//! use std::collections::HashMap;
//!
//! // Take a HashMap from the thread-local pool (or create new if empty)
//! let mut map: LPooled<HashMap<String, i32>> = LPooled::take();
//! map.insert("answer".to_string(), 42);
//! // When dropped, the HashMap is cleared and returned to the pool
//! ```
//!
//! # Which Pool Should I Use?
//!
//! - **Use [`local::LPooled`]** (default choice): Faster, for objects created and dropped on the same thread(s)
//! - **Use [`global::GPooled`]**: When one thread creates objects and other threads drop them (producer-consumer)
//!
//! # Why Poolshark?
//!
//! - **Reduce allocations**: Reuse containers instead of repeatedly allocating and freeing
//! - **Predictable performance**: Consistent behavior across platforms, independent of allocator
//! - **Fast**: Local pools avoid atomic operations and are more ergonomic than `thread_local!`
//! - **Flexible**: Choose between fast thread-local pools or lock-free cross-thread pools
//!
//! # Pool Types
//!
//! ## Global Pooling
//!
//! Global pools share objects between threads (see [`global::GPooled`]).
//! An object taken from a global pool always returns to the pool it was
//! taken from, regardless of which thread drops it. Use this for producer-consumer
//! patterns where one thread creates objects and other threads consume them.
//!
//! There are several different ways to use global pools. You can use
//! [take](global::take) or [take_any](global::take_any) to just take objects
//! from thread local global pools. If you need better performance you can use
//! [pool](global::pool) or [pool_any](global::pool_any) and then store the pool
//! somewhere. If you don't have anywhere to store the pool you can use a static
//! [LazyLock](std::sync::LazyLock) for a truly global named pool. For example,
//!
//! ```no_run
//! use std::{sync::LazyLock, collections::HashMap};
//! use poolshark::global::{Pool, GPooled};
//!
//! type Widget = HashMap<usize, usize>;
//!
//! // create a global static widget pool that will accept up to 1024 widgets with
//! // up to 64 elements of capacity each
//! static WIDGETS: LazyLock<Pool<Widget>> = LazyLock::new(|| Pool::new(1024, 64));
//!
//! fn widget_maker() -> GPooled<Widget> {
//!     let mut w = WIDGETS.take();
//!     w.insert(42, 42);
//!     w
//! }
//!
//! fn widget_user(w: GPooled<Widget>) {
//!     drop(w) // puts the widget back in the WIDGETS pool
//! }
//! ```
//!
//! ## Local Pooling
//!
//! Local pools (see [`local::LPooled`]) always return dropped objects to a thread-local
//! pool on whichever thread drops them. They are significantly faster than global pools
//! because they avoid atomic operations. Use local pools by default unless you have
//! a cross-thread producer-consumer pattern.
//!
//! **Thread safety**: `LPooled<T>` is `Send + Sync` whenever `T` is `Send + Sync`, so you can
//! safely pass pooled objects between threads.
//!
//! Local pools require types to implement the unsafe trait [`IsoPoolable`], but all
//! standard containers (Vec, HashMap, String, etc.) already implement it.
//!
//! ```no_run
//! use poolshark::local::LPooled;
//! use std::collections::HashMap;
//!
//! type Widget = HashMap<usize, usize>;
//!
//! fn widget_maker() -> LPooled<Widget> {
//!     let mut w = LPooled::<Widget>::default(); // takes from the local pool
//!     w.insert(42, 42);
//!     w
//! }
//!
//! fn widget_user(w: LPooled<Widget>) {
//!     drop(w) // puts the widget back in the local pool
//! }
//! ```
use global::WeakPool;
use std::{
    alloc::Layout,
    fmt,
    hash::{Hash, Hasher},
    ptr,
};

/// Make the [LocationId] of the place in the source where it is invoked
///
/// Two invocations never make the same id, whether they are in one crate or
/// in two. One invocation makes one id: every instantiation of a generic
/// impl that invokes it shares that id.
///
/// ### How?
///
/// Each invocation declares a static, and the id is that static's address.
/// No two statics share an address, so the crates of a build have nothing to
/// agree on.
// XCR claude for claude: [bug/high] `location_id!()` is unique within one crate and
// not across the crates of a build, so two crates' pooled types can share a pool.
// The ids are counted in `.poolshark_loc_ids` in the compiler's `--out-dir`, on
// the assumption above that every crate of a build has the same one. Under cargo
// 1.100 each crate has its own (`<target>/debug/build/<package>/<hash>/out`, and
// there is no `deps` directory), so each crate counts from 1: poolshark's nine
// impls in `pooled.rs` are 1 to 9 and immutable-chunkmap's two are 1 and 2. A
// crate whose first `location_id!()` sits in `Discriminant::new_p3::<K, V, R>`
// then has the discriminant of `HashMap<K, V, R>`, and `local::with_pool` casts
// the one `Pool<HashMap<..>>` to a pool of the other type. Repro, a crate holding
// only that impl for `struct Mine<K, V, R>(Vec<(K, V)>, PhantomData<R>)`, built
// clean against poolshark 0.2.11: `Mine<u64, u64, RandomState>` and
// `HashMap<u64, u64, RandomState>` print one discriminant (`LocationId(1)`,
// `[ULayout(68), ULayout(68), ULayout(132)]`) at 24 and 48 bytes; after an
// `LPooled<HashMap>` with one entry is dropped, `LPooled::<Mine>::take()` returns
// a `Mine` of "len 3, capacity 94696013671712" and a push to it is a segfault.
// Nothing under ~/proj collides today: only poolshark and immutable-chunkmap
// allocate ids, and chunkmap's discriminants end in a size slot (0x8000 | SIZE),
// which no type slot equals. The file brings two more things. An id depends on
// what the out dir already holds: the same source gave `Mine` id 2 after an edit
// had moved the impl, and id 1 from clean. And the key has no crate version, so
// by the code two versions of one crate in a build get the same ids whether the
// file is shared or not; I did not run that, nor a cargo that has the shared
// `deps` directory, nor a build split across boxes. A fix that needs no file:
// the id is the address of a static, `{ static L: u8 = 0; LocationId(&L) }`. A
// static in the const of a generic impl is one static per source position and
// the linker keeps them apart: a scratch crate prints one address for `A<u8>`
// and `A<u64>` and others for `B<u8>` and for another crate's type, in debug and
// under fat LTO. It widens `Discriminant` past the u64 that `nohash` takes and
// changes the public `LocationId(pub u16)`. (loc-id-01)
// 2026-12-02 claude: Eric (2026-12-02): "Your proposed poolshark fix is going to
// kill performance." Measured: one binary linking copies of this crate, a loop of
// take, one push and drop of an `LPooled<Vec<u64>>` (the shape of
// `vec/local_pooled/1` in benches/pooling.rs), 100M iterations, 5 runs each on
// one P-core with nothing else running. Per take and drop: as it is, 181.05
// instructions and 14.5 ns, and a second identical copy 14.4 ns; the address as
// the id and so part of the key, 197.07 instructions and 14.65 ns; the key left
// as it is, with the address kept in the table entry of the pool and compared on
// every lookup, 186.06 instructions and 14.3 to 14.7 ns. With four pooled types
// alive at once: 155.77 instructions and 8.47 ns as it is, 166.27 and 8.41 with
// the address in the key, 160.77 and 8.67 to 8.86 with the compare. So the
// address in the key is 7 to 9% more instructions and under 2% of the time here,
// and the compare is 3% more instructions and between 2% less and 5% more time,
// which is as finely as this benchmark ranks them. Not measured: a real program,
// or a table that holds many pools.
// 2026-12-02 claude: Eric ruled (2026-12-02), on seeing the counts above: the
// compare is "way worse, because you think you're getting pooling when you
// actually aren't. If the first proposal is only 11 extra instructions I guess we
// should do it." Done as the first proposal, and cheaper than the prototype
// measured above: `location_id!` is now a `macro_rules!` here that declares the
// static, `LocationId` holds its address, and poolshark_derive is gone. The table
// is still `nohash`: the layouts fold to a constant where a pool is looked up and
// the hash is that constant xor the address, with no multiply at run time. The
// entry stays 32 bytes (a 16 byte key, and `Opaque` drops its pool through a fn
// pointer where it had a boxed closure). Same loop as above, instructions per
// take and drop: one type 181.25 before and 185.25 now; four types 155.84 before
// and 155.35 now.
// 2026-12-02 claude: `tests/other_crate.rs` is a crate of its own whose first
// `location_id!()` is in an impl with `new_p3::<K, V, R>`: it asserts that its
// discriminant differs from that of `HashMap<K, V, R>`, then drops a pooled map
// and takes one of its own type. Against the code before this change, in a clean
// target dir, it fails with both discriminants printing as `LocationId(1)`,
// `[ULayout(68), ULayout(68), ULayout(132)]`.
// `a_location_is_one_id_whatever_the_parameters` in src/test.rs covers one id per
// invocation and one for every instantiation.
// 2026-12-02 claude: Eric asked (2026-12-02) whether `cargo bench` still has
// pooling faster than malloc and free. benches/pooling.rs, the `standard` and
// `local_pooled` cases of all three groups, 1 s warm up and 2 s measurement on one
// P-core with the box quiet, the published code and this change built separately:
// local pooling beats the standard allocation at all 36 sizes in both builds, with
// this change by 1.24x (string/5) at the least and 6.2x (hashmap/60) at the most.
// Pooled against pooled the two builds are within 3% at most sizes: this change
// reads 1 to 3% slower in the hashmap and string groups at the larger sizes and the
// same or faster in vec (vec/1: 6.99 ns before, 6.74 now), and single runs of
// either build spiked to twice their usual time. Inside one binary, with an
// identical copy of the old code as the control, 7 runs of 100M take, push and
// drop: one type 14.44 ns before, 14.38 for the control and 14.39 now; four types
// alive 8.44 before, 8.44 for the control and 7.79 now.
// 2026-12-03 claude: Miri on this change, Stacked Borrows and Tree Borrows:
// tests/other_crate.rs passes; the 11 local_pool_* tests and the two discriminant
// tests pass with check_ptr's assertion off (they cannot run with it, see
// (check-ptr-01)); immutable-chunkmap's pooled tests (contract, unwind, iter_ends,
// balance, the deep drop tests; 17) pass built against it. Valgrind on the unit
// tests and on other_crate: 0 errors, and the leak summary is the same as for
// 0.2.11.
#[macro_export]
macro_rules! location_id {
    () => {{
        static SITE: u8 = 0;
        // SAFETY: SITE is declared by this invocation and backs no other id
        unsafe { $crate::LocationId::new(&SITE) }
    }};
}

pub mod global;
pub mod local;
pub mod pooled;

/// A globally unique id for a source code position
///
/// Use the [location_id] macro to make one.
#[derive(Clone, Copy)]
pub struct LocationId(&'static u8);

impl LocationId {
    /// # Safety
    ///
    /// `site` must be a static that backs no other `LocationId`.
    /// [location_id] declares one for each id it makes.
    #[doc(hidden)]
    pub const unsafe fn new(site: &'static u8) -> Self {
        Self(site)
    }
}

impl PartialEq for LocationId {
    fn eq(&self, other: &Self) -> bool {
        ptr::eq(self.0, other.0)
    }
}

impl Eq for LocationId {}

impl fmt::Debug for LocationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LocationId({:p})", self.0)
    }
}

#[cfg(test)]
mod test;

// msb 0 -> it's a layout
// msb 1 -> it's a size
//
// layout: 1 bit flag, 12 bit size, 3 bit align
//
// aligns
// 0x1 -> 1
// 0x2 -> 2
// 0x3 -> 4
// 0x4 -> 8
// 0x5 -> 16
//
// size: 1 bit flag, 15 bit size
#[derive(Debug, Clone, Copy)]
struct ULayout(u16);

impl ULayout {
    const fn new_layout<T>() -> Option<Self> {
        let l = Layout::new::<T>();
        let size = l.size();
        let align = l.align();
        if size > 0x0FFF {
            return None;
        }
        // never 0, so that no parameter, whatever its size, looks like an empty slot
        let align = match align {
            1 => 0x1,
            2 => 0x2,
            4 => 0x3,
            8 => 0x4,
            16 => 0x5,
            _ => return None,
        };
        Some(Self(((size << 3) | align) as u16))
    }

    const fn new_size(sz: usize) -> Option<Self> {
        if sz > 0x7FFF {
            None
        } else {
            Some(Self((0x8000 | sz) as u16))
        }
    }
}

macro_rules! add_param {
    ($d:expr, $p:ty) => {
        match $d.add_param::<$p>() {
            Some(d) => d,
            None => return None,
        }
    };
}

/// Type describing the layout, alignment, and type of a container
///
/// `Discriminant` is central to the safety and performance of local pooling. It
/// describes 2 things in two words.
///
/// - The unique location in the source code of the implementation of
/// [IsoPoolable]. This is a [LocationId], the address of a static that
/// [location_id] declares where it is invoked. This unique id ensures that
/// different container types can't be mixed in the same pool.
///
/// - The layout and alignment of all the type parameters of the
/// container. Discriminant has 3 slots that can be filled with either
/// type parameters or const SIZE parameters. If your container has
/// more parameters than that then you can't locally pool it, and you
/// can't implement [IsoPoolable]. If you try you will likely cause
/// undefined behavior.
///
/// In order to squeeze the layouts into one word there are some limitations.
///
/// - Your type parameters must have size <= 0x0FFF bytes and
///   alignment of 1, 2, 4, 8, or 16. Alignments > 16 will be rejected.
///
/// - const SIZE parameters must be <= 0x7FFF.
///
/// If any of these constraints are violated the `Discriminant` constructors
/// will return `None`. If you desire you may panic at that point to cause a
/// compile error. If you do not panic and instead leave `DISCRIMINANT` as
/// `None` then local pool operations on that type will work just fine, but
/// nothing will be pooled. Objects will be freed when they are dropped and
/// [take](local::take) will allocate new objects each time it is called.
///
/// # Discriminant Collisions and Why They're Safe
///
/// Two different types can have the same discriminant if they have the same size and
/// alignment. For example:
///
/// ```ignore
/// #[repr(C)]
/// struct Padded1 { a: u8, _pad: [u8; 7], b: u64 }  // size 16, align 8
///
/// #[repr(C)]
/// struct Padded2 { x: u64, y: u64 }                 // size 16, align 8
/// ```
///
/// If you pool `Vec<Padded1>` and `Vec<Padded2>`, they would get the same discriminant
/// because `Padded1` and `Padded2` have identical size and alignment. This means a
/// `Vec<Padded1>` allocation could be reused as a `Vec<Padded2>` allocation.
///
/// **This is safe** because:
///
/// 1. Containers are **always empty** when returned to pools (`reset()` ensures this)
/// 2. An empty `Vec<T>` only cares about `T`'s size and alignment for its allocation
/// 3. The actual bit patterns inside `T` don't matter when the Vec is empty
/// 4. When you take from the pool and populate it with your type, it's initialized correctly
///
/// The discriminant system is designed to ensure that different container **types** never
/// share pools (via the `LocationId`), and that the **memory layout** of type parameters
/// is compatible. As long as containers are properly emptied before pooling (which `reset()`
/// guarantees), the system is memory safe even with discriminant collisions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Discriminant {
    container: LocationId,
    // three 16 bit slots, the first in the low bits; an empty slot is 0
    elements: u64,
}

impl fmt::Debug for Discriminant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let elements = [0, 16, 32].map(|shift| ULayout((self.elements >> shift) as u16));
        f.debug_struct("Discriminant")
            .field("container", &self.container)
            .field("elements", &elements)
            .finish()
    }
}

impl Hash for Discriminant {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let elements = self.elements.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let elements = elements ^ (elements >> 32);
        state.write_u64(ptr::from_ref(self.container.0).addr() as u64 ^ elements)
    }
}

impl nohash::IsEnabled for Discriminant {}

impl Discriminant {
    /// return a new empty discriminant
    pub const fn empty(id: LocationId) -> Discriminant {
        Discriminant { container: id, elements: 0 }
    }

    /// build a discriminant for a type with no type variables (just a location
    /// id). Always returns Some
    pub const fn new(id: LocationId) -> Option<Discriminant> {
        Some(Self::empty(id))
    }

    /// Add a type parameter.
    ///
    /// Discriminant has 3 slots. Each slot can hold either a type
    /// parameter or a const SIZE. This will return None if the
    /// discriminant is full, or the type parameter's size or
    /// alignment are too big.
    pub const fn add_param<T>(self) -> Option<Self> {
        self.add(ULayout::new_layout::<T>())
    }

    /// Add a const SIZE
    ///
    /// Discriminant has 3 slots. Each slot can hold either a type
    /// parameter or a const SIZE. This will return None if the
    /// discriminant is full, or if the size is too large.
    pub const fn add_size<const SIZE: usize>(self) -> Option<Self> {
        self.add(ULayout::new_size(SIZE))
    }

    const fn add(mut self, l: Option<ULayout>) -> Option<Self> {
        let l = match l {
            None => return None,
            Some(l) => l,
        };
        let mut shift = 0;
        while shift < 48 {
            if (self.elements >> shift) as u16 == 0 {
                self.elements |= (l.0 as u64) << shift;
                return Some(self);
            }
            shift += 16
        }
        None
    }

    /// build a discriminant with one type param
    pub const fn new_p1<T>(id: LocationId) -> Option<Discriminant> {
        let d = Discriminant::empty(id);
        d.add_param::<T>()
    }

    /// build a discriminant with one type param and a size
    pub const fn new_p1_size<T, const SIZE: usize>(
        id: LocationId,
    ) -> Option<Discriminant> {
        let d = Discriminant::empty(id);
        let d = add_param!(d, T);
        d.add_size::<SIZE>()
    }

    /// build a discriminant with two type params
    pub const fn new_p2<T, U>(id: LocationId) -> Option<Discriminant> {
        let d = Discriminant::empty(id);
        let d = add_param!(d, T);
        d.add_param::<U>()
    }

    /// build a discriminant with two type params and a size
    pub const fn new_p2_size<T, U, const SIZE: usize>(
        id: LocationId,
    ) -> Option<Discriminant> {
        let d = Discriminant::empty(id);
        let d = add_param!(d, T);
        let d = add_param!(d, U);
        d.add_size::<SIZE>()
    }

    /// build a discriminant with three type params
    pub const fn new_p3<T, U, V>(id: LocationId) -> Option<Discriminant> {
        let d = Discriminant::empty(id);
        let d = add_param!(d, T);
        let d = add_param!(d, U);
        d.add_param::<V>()
    }
}

struct Opaque {
    t: *mut (),
    drop: unsafe fn(*mut ()),
}

impl Opaque {
    fn new<P>(pool: Box<P>) -> Self {
        unsafe fn drop_box<P>(t: *mut ()) {
            drop(unsafe { Box::from_raw(t as *mut P) })
        }
        Self { t: Box::into_raw(pool) as *mut (), drop: drop_box::<P> }
    }
}

impl Drop for Opaque {
    fn drop(&mut self) {
        unsafe { (self.drop)(self.t) }
    }
}

/// Trait for poolable objects
pub trait Poolable {
    /// allocate a new empty collection
    fn empty() -> Self;

    /// empty the collection and reset it to its default state so it
    /// can be put back in the pool.
    fn reset(&mut self);

    /// return the capacity of the collection
    fn capacity(&self) -> usize;

    /// return true if the object has really been dropped, e.g. if
    /// you're pooling an Arc then Arc::get_mut().is_some() == true.
    fn really_dropped(&mut self) -> bool {
        true
    }
}

/// Low level global pool trait for maximum control
///
/// Implementing this trait allows full low level control over where the pool
/// pointer is stored. For example if you are pooling an allocated data
/// structure, you could store the pool pointer in the allocation to keep the
/// size of the handle struct to a minimum. E.G. you're pooling a
/// [triomphe::ThinArc]. Or, if you have a static global pool, then you would
/// not need to keep a pool pointer at all.
///
/// The object's drop implementation should return the object to the
/// pool instead of deallocating it
///
/// Implementing this trait correctly is extremely tricky, and requires unsafe
/// code, therefore it is marked as unsafe.
///
/// Most of the time you should use the [GPooled](global::GPooled) wrapper.
pub unsafe trait RawPoolable: Sized {
    /// allocate a new empty object and set it's pool pointer to `pool`
    fn empty(pool: WeakPool<Self>) -> Self;

    /// empty the collection and reset it to its default state so it
    /// can be put back in the pool
    fn reset(&mut self);

    /// return the capacity of the collection
    fn capacity(&self) -> usize;

    /// Actually drop the inner object, don't put it back in the pool,
    /// make sure you do not call both this method and the drop
    /// implementation that puts the object back in the pool!
    fn really_drop(self);
}

/// Trait for isomorphicly poolable objects.
///
/// That is objects that can safely be pooled by memory layout and container
/// type. For example two `HashMap`s, `HashMap<usize, usize>` and
/// `HashMap<ArcStr, ArcStr>` are isomorphic, their memory allocations can be
/// used interchangably so long as they are empty.
pub unsafe trait IsoPoolable: Poolable {
    /// # Getting the Layout Right
    ///
    /// You must pass every type variable that can effect the layout
    /// of the container's inner allocation to Discriminant. Take
    /// HashMap as an example. If you build the discriminant such as
    /// `Discriminant::new_p1::<HashMap<K, V>>()` it would always be
    /// the same for any `K`, `V`, because the `HashMap` struct
    /// doesn't actually contain any `K`s or `V`s, just a pointer to
    /// some `K`s and `V`s. If you implemented discriminant this way
    /// it would cause undefined behavior when you tried to pool two
    /// HashMap's with `K`, `V` types that aren't isomorphic. Instead
    /// you must pass `K` and `V` to `Discriminant::new_p2::<K, V>()`
    /// to get the real layout of the inner collection of
    /// `HashMap`. This is why this trait is unsafe to implement, if
    /// you aren't careful when you build the discriminant very bad
    /// things will happen.
    ///
    /// # Why not TypeId
    ///
    /// The reason why Discriminant is used instead of
    /// [`TypeId`](std::any::TypeId) (which would accomplish the same
    /// goal) is twofold. First Discriminant is 2 words whose hash is
    /// one xor, and thus very fast to index, and second `TypeId` only
    /// supports types without references. However we often want to
    /// pool empty containers where the inner type is a reference,
    /// thus we cannot use `TypeId`.
    ///
    /// # Why Discriminant is an Option
    ///
    /// Discriminant is a compressed version of layout that squeezes 2
    /// layouts and a size into 8 bytes, next to a container type. As such
    /// there are some layouts that are too big to fit in it, and the
    /// constructor will return None in those cases. For the purpose
    /// of pooling containers of small objects these tradeoffs seemed
    /// worth it. If you must pool containers of huge objects like
    /// this, you can use the global pools.
    ///
    /// # Arc
    ///
    /// It is not safe to implement this trait for
    /// [`Arc`](std::sync::Arc) or in general for any container that
    /// can't be totally empty. This is because having the same
    /// Discriminant only guarantees that two types are isomorphic, it
    /// does not guarantee that they have the same bit patterns.
    /// Normal container types are safe in spite of this because reset
    /// makes sure they are empty, and thus no errent bit patterns
    /// exist in the container and all we care about is that the
    /// container's allocation is isomorphic with respect to the types
    /// we want to put in it. However `Arc` can never be empty, and
    /// since notch optimization may change the bit pattern of `None`
    /// depending on the type of `T`, it is not even safe to pool
    /// `Arc<Option<T>>`. Because if `T` and `U` were isomorphic, but
    /// notch optimization used a different bit pattern for `None`,
    /// then pooling these objects could cause undefined behavior.
    const DISCRIMINANT: Option<Discriminant>;
}
