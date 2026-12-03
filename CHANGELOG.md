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

