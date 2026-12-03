# 0.2.12

- a location id is now the address of a static that `location_id!`
  declares where it is invoked, so no two crates of a build share one.
  Ids were counted per crate. A type in one crate could get the
  discriminant of a type in another, the two then shared a pool, and a
  take of one was handed a container of the other
- as a result `location_id!` is a `macro_rules!` macro of this crate
  and `poolshark_derive` is no longer a dependency, `LocationId` has no
  public `u16` field and does not implement `Hash`, `Discriminant` is
  two words instead of 8 bytes, and the limit of 0xFFFF implementations
  of `IsoPoolable` in a project is gone
- a local pool reads a container out of its slot one word at a time. A
  take that followed a drop into the same pool loaded the slot wider
  than the drop had stored it and waited for the drop to reach the
  cache, 20 to 35 cycles on x86-64 where the take is not inlined

# 0.2.11

- a zero sized type parameter now takes its slot in the discriminant. It
  encoded the same as an empty slot, so `new_p2::<(), T>` and
  `new_p2::<T, ()>` were one discriminant, and a container whose layout
  depends on which parameter is zero sized could be handed an allocation
  of the wrong size

# 0.2.10

- prevent hash collisions on discriminant

# 0.2.9

- make arc newtypes repr(transparent)

# 0.2.8

- switch local pools to nohash from fxhash for a minor performance improvement
- add support for AHashMap and AHashSet

