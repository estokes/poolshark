use proc_macro::{Span, TokenStream};
use quote::quote;
use std::{
    cmp::max,
    collections::BTreeMap,
    fs::OpenOptions,
    io::{self, BufRead, BufReader, Seek, Write},
    path::{Path, PathBuf},
};

struct BuildEnv {
    out_dir: PathBuf,
    crate_name: String,
}

impl BuildEnv {
    fn get() -> Self {
        let mut t = Self { out_dir: PathBuf::new(), crate_name: String::new() };
        let mut args = std::env::args();
        let mut dep = PathBuf::new();
        while let Some(arg) = args.next() {
            if arg == "--out-dir" {
                t.out_dir = PathBuf::from(args.next().expect("missing out dir"));
            }
            if let Some(outdir) = arg.strip_prefix("--out-dir=") {
                t.out_dir = PathBuf::from(outdir);
            }
            if arg == "--crate-name" {
                t.crate_name = args.next().expect("missing crate name");
            }
            if let Some(name) = arg.strip_prefix("--crate-name=") {
                t.crate_name = name.to_owned();
            }
            if let Some(s) = arg.strip_prefix("dependency=") {
                dep = PathBuf::from(s)
            }
        }
        if !t.out_dir.is_dir() {
            if dep.is_dir() {
                t.out_dir = dep;
            } else {
                t.out_dir = PathBuf::from("target/debug/deps");
                if !t.out_dir.is_dir() {
                    panic!("could not find out dir")
                }
            }
        }
        if t.crate_name.is_empty() || t.crate_name.starts_with("-") {
            match std::env::var("CARGO_PKG_NAME") {
                Ok(n) => t.crate_name = n,
                Err(_) => {
                    let dir = t.out_dir.parent().expect("could not find crate name");
                    let dir = dir.parent().expect("could not find crate name");
                    let dir = dir.parent().expect("could not find crate name");
                    t.crate_name = String::from_utf8_lossy(
                        dir.file_name()
                            .expect("could not find crate name")
                            .as_encoded_bytes(),
                    )
                    .into_owned();
                }
            }
        }
        t
    }
}

fn allocate_id(path: &Path, key: String) -> u16 {
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(path)
        .expect("could not open location ids file");
    file.lock().expect("could not lock file");
    let mut reader = BufReader::new(file);
    let mut ids = BTreeMap::new();
    let mut max_id = 0;
    let mut buf = String::new();
    loop {
        buf.clear();
        match reader.read_line(&mut buf) {
            Ok(n) => {
                if n == 0 {
                    break;
                }
            }
            Err(e) => panic!("failed to read line {e}"),
        }
        if let Some((k, v)) = buf.rsplit_once('=') {
            let id: u16 = v.trim().parse().expect("invalid id");
            max_id = max(max_id, id);
            ids.insert(k.trim().to_string(), id);
        }
    }
    match ids.get(&key) {
        Some(id) => *id,
        None => {
            let id = max_id + 1;
            if id < max_id {
                panic!("too many poolshark location ids")
            }
            ids.insert(key, id);
            let mut file = reader.into_inner();
            file.seek(io::SeekFrom::Start(0)).expect("could not seek to beginning");
            for (k, v) in ids {
                write!(file, "{k} = {v}\n").expect("could not write line")
            }
            file.sync_all().expect("could not sync data");
            id
        }
    }
}

/// Generate a globally unique identifier for a source code position
///
/// Every time you invoke this macro it will return generate a unique LocationId
/// that corresponds to the position in the source code where it was invoked.
/// This works even across crates, so even if two crates in your project invoke
/// this macro on the exact same line and column of the exact same file the ID
/// will still be unique.
///
/// ### How?
///
/// The ids are stored in a file in the compiler's OUT_DIR, where it's
/// outputting all the object code for every crate. The file contains a btreemap
/// of ids where the key is crate_name::file_path::line_number::column_number
/// and the value is the id.
///
/// ### Failure Modes
///
/// - Your build system is so exceedingly strange that somehow you are calling
/// rustc without passing the crate name or the out dir through any known
/// mechanism (several are tried.). In this case the macro may produce a compile error.
///
/// - You are dynamicaly loading separately compiled code. In this case the ids
/// may conflict, however in our use case (poolshark) we don't care about this
/// case because separately compiled code will have separate thread local
/// structures and thus poolshark will still work fine
// CR claude for eric: [bug/high] `location_id!()` is unique within one crate and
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
#[proc_macro]
pub fn location_id(_input: TokenStream) -> TokenStream {
    let cfg = BuildEnv::get();
    let loc = Span::call_site();
    let key =
        format!("{}:{}:{}:{}", cfg.crate_name, loc.file(), loc.line(), loc.column());
    let path = cfg.out_dir.join(".poolshark_loc_ids");
    let id = allocate_id(&path, key);
    if cfg.crate_name == "poolshark" {
        quote!(crate::LocationId(#id)).into()
    } else {
        quote!(poolshark::LocationId(#id)).into()
    }
}
