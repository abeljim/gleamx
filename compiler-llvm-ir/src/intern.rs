//! Shared interning and extra-data helpers.
//!
//! Rust-only helper for the port of the Zig compiler's
//! `lib/std/zig/llvm/Builder.zig` (Zig 0.17.1), https://codeberg.org/ziglang/zig,
//! MIT licensed. See `UPSTREAM.md`.
//!
//! - [`InternMap`] models `std.array_hash_map.Auto(void, void)` used with
//!   `getOrPutAdapted`: the keys live in side tables (`type_items`,
//!   `constant_items`, ...) and the map only records which index holds which
//!   key. Indices are assigned in insertion order, exactly like the Zig map.
//! - [`ExtraWord`] and [`ExtraData`] model Zig's `addExtra`/`extraData`
//!   reflection over a struct's fields: every extra struct is a sequence of
//!   32-bit words, written and read field by field in declaration order.
//! - [`ExtraDataTrail`] models the `trail.next(len, T, ...)` iteration over the
//!   variable-length data stored after an extra struct.

use std::hash::{BuildHasher, Hash};

use hashbrown::HashTable;

/// The hasher of every hash map in the crate: foldhash with its fixed seed.
/// Hash values never affect output (only lookup speed), so any hasher works;
/// this one is deterministic and much cheaper than std's SipHash-1-3, like
/// the Wyhash/`AutoContext` hashes upstream uses.
pub type FastHashBuilder = foldhash::fast::FixedState;

/// `std.AutoHashMapUnmanaged` (see `PORTING.md`), with [`FastHashBuilder`].
pub type HashMap<K, V> = std::collections::HashMap<K, V, FastHashBuilder>;

/// `std.array_hash_map.Auto` with real keys, with [`FastHashBuilder`].
pub type IndexMap<K, V> = indexmap::IndexMap<K, V, FastHashBuilder>;

/// `std.array_hash_map.Auto(K, void)`, with [`FastHashBuilder`].
pub type IndexSet<K> = indexmap::IndexSet<K, FastHashBuilder>;

/// Hashes a key for an [`InternMap`] lookup with [`FastHashBuilder`].
pub fn hash_of<T: Hash + ?Sized>(value: &T) -> u64 {
    FastHashBuilder::default().hash_one(value)
}

#[derive(Clone, Copy, Debug)]
struct InternEntry {
    index: u32,
    hash: u64,
}

/// Result of [`InternMap::get_or_put_assume_capacity_adapted`], mirroring
/// Zig's `GetOrPutResult` (without the `void` key/value pointers).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GetOrPutResult {
    pub found_existing: bool,
    pub index: usize,
}

/// An insertion-ordered set of indices into side tables, looked up by a hash
/// and an equality callback over the index (Zig's adapted context).
///
/// Like Zig's `ArrayHashMap(void, void)` (which stores hashes because `void`
/// equality is not "cheap"), each entry keeps its hash, so growing the table
/// never needs to re-read the side tables.
#[derive(Clone, Debug, Default)]
pub struct InternMap {
    table: HashTable<InternEntry>,
    len: usize,
}

impl InternMap {
    /// `.empty`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `count()`: the number of entries, including unindexed ones.
    pub fn count(&self) -> usize {
        self.len
    }

    /// `ensureUnusedCapacity`.
    pub fn ensure_unused_capacity(&mut self, additional: usize) {
        self.table.reserve(additional, |entry| entry.hash);
    }

    /// `ensureTotalCapacity`.
    pub fn ensure_total_capacity(&mut self, total: usize) {
        if total > self.len {
            self.ensure_unused_capacity(total - self.len);
        }
    }

    /// `getIndexAdapted`: the index of the entry with this hash for which `eql`
    /// returns true.
    pub fn get_index_adapted(
        &self,
        hash: u64,
        mut eql: impl FnMut(usize) -> bool,
    ) -> Option<usize> {
        self.table
            .find(hash, |entry| {
                entry.hash == hash && eql(entry.index as usize)
            })
            .map(|entry| entry.index as usize)
    }

    /// Adds a new entry with this hash at the next index and returns the
    /// index. The caller has already checked (with
    /// [`InternMap::get_index_adapted`]) that no equal entry exists. This is the
    /// second half of `getOrPutAssumeCapacityAdapted`, for callers whose `eql`
    /// needs to borrow the whole builder.
    pub fn put_new_assume_capacity(&mut self, hash: u64) -> usize {
        let index = self.len;
        let entry = InternEntry {
            index: u32::try_from(index).expect("intern map index overflow"),
            hash,
        };
        let _ = self.table.insert_unique(hash, entry, |entry| entry.hash);
        self.len += 1;
        index
    }

    /// `getOrPutAssumeCapacityAdapted`. On a miss the new entry gets index
    /// `count()`; the caller appends the key to its side tables.
    pub fn get_or_put_assume_capacity_adapted(
        &mut self,
        hash: u64,
        eql: impl FnMut(usize) -> bool,
    ) -> GetOrPutResult {
        match self.get_index_adapted(hash, eql) {
            Some(index) => GetOrPutResult {
                found_existing: true,
                index,
            },
            None => GetOrPutResult {
                found_existing: false,
                index: self.put_new_assume_capacity(hash),
            },
        }
    }

    /// `entries.addOneAssumeCapacity()`: reserves the next index without making
    /// it findable by lookup (used for distinct metadata nodes).
    pub fn add_one_unindexed_assume_capacity(&mut self) -> usize {
        let index = self.len;
        self.len += 1;
        index
    }

    /// `clearAndFree`.
    pub fn clear_and_free(&mut self) {
        *self = Self::default();
    }
}

/// `std.array_hash_map.Auto(K, void)` laid out like Zig's: the keys in
/// insertion order, plus a table of `u32` indices into them (Zig's index
/// header). An entry costs its key and a 4-byte slot, where an
/// [`IndexMap`] also stores a 64-bit hash per entry and a `usize` per slot;
/// hashes are recomputed from the keys when the table grows.
#[derive(Clone, Debug)]
pub struct ArraySet<K> {
    keys: Vec<K>,
    table: HashTable<u32>,
}

impl<K> Default for ArraySet<K> {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            table: HashTable::new(),
        }
    }
}

impl<K: Hash + Eq> ArraySet<K> {
    /// `count()`.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// `getOrPut(key)`: the index of `key`, adding it at the end if it is
    /// new, and whether it was already present (`found_existing`).
    pub fn get_or_put(&mut self, key: K) -> (usize, bool) {
        let hash = hash_of(&key);
        let keys = &self.keys;
        if let Some(&index) = self.table.find(hash, |&index| keys[index as usize] == key) {
            return (index as usize, true);
        }
        let index = self.keys.len();
        let keys = &self.keys;
        self.table.insert_unique(
            hash,
            u32::try_from(index).expect("array set index overflow"),
            |&index| hash_of(&keys[index as usize]),
        );
        self.keys.push(key);
        (index, false)
    }

    /// `keys()[index]`.
    pub fn get_index(&self, index: usize) -> Option<&K> {
        self.keys.get(index)
    }
}

/// A type stored as one `u32` word in an extra array: `u32` itself, index
/// enums (`@backingInt`/`@fromBackingInt`) and 32-bit packed structs
/// (`@bitCast`). Zig's `@ptrCast` of a `[]u32` trail to `[]const T` also goes
/// through this.
pub trait ExtraWord: Copy {
    fn from_word(word: u32) -> Self;
    fn to_word(self) -> u32;
}

impl ExtraWord for u32 {
    fn from_word(word: u32) -> Self {
        word
    }
    fn to_word(self) -> u32 {
        self
    }
}

/// Implements [`ExtraWord`] for `#[repr(transparent)]` `u32` newtypes.
#[macro_export]
macro_rules! impl_extra_word_newtype {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::intern::ExtraWord for $t {
            fn from_word(word: u32) -> Self {
                Self(word as _)
            }
            fn to_word(self) -> u32 {
                self.0 as u32
            }
        }
    )*};
}

/// Implements [`ExtraWord`] for types with `to_bits`/`from_bits` over `u32`
/// (packed structs) via `@bitCast`.
#[macro_export]
macro_rules! impl_extra_word_packed {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::intern::ExtraWord for $t {
            fn from_word(word: u32) -> Self {
                Self::from_bits(word as _)
            }
            fn to_word(self) -> u32 {
                self.to_bits() as u32
            }
        }
    )*};
}

/// Implements [`ExtraWord`] for `zig_enum!` enums via `@backingInt`.
#[macro_export]
macro_rules! impl_extra_word_enum {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::intern::ExtraWord for $t {
            fn from_word(word: u32) -> Self {
                Self::from_raw(word as _)
            }
            fn to_word(self) -> u32 {
                self as u32
            }
        }
    )*};
}

/// A struct stored in an extra array, one [`ExtraWord`] per field in Zig
/// declaration order (Zig's `addExtra`/`extraData` reflection).
pub trait ExtraData: Copy {
    /// Number of words (`@typeInfo(T).@"struct".field_names.len`).
    const LEN: usize;
    /// Reads the struct from the first [`ExtraData::LEN`] words of `extra`.
    fn from_extra(extra: &[u32]) -> Self;
    /// Appends the struct's words to `out`.
    fn to_extra(&self, out: &mut Vec<u32>);
}

/// Declares an extra-data struct and implements [`ExtraData`] for it, field
/// by field in declaration order. Every field type must implement
/// [`ExtraWord`].
#[macro_export]
macro_rules! extra_data {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            $(
                $(#[$fmeta:meta])*
                $fvis:vis $field:ident : $fty:ty
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        $vis struct $name {
            $(
                $(#[$fmeta])*
                $fvis $field: $fty,
            )*
        }

        impl $crate::intern::ExtraData for $name {
            const LEN: usize = { let names: &[&str] = &[$(stringify!($field)),*]; names.len() };

            fn from_extra(extra: &[u32]) -> Self {
                let words = &mut extra[..Self::LEN].iter().copied();
                $(
                    let $field = <$fty as $crate::intern::ExtraWord>::from_word(
                        words.next().unwrap(),
                    );
                )*
                let _ = words;
                Self { $($field),* }
            }

            fn to_extra(&self, out: &mut Vec<u32>) {
                $(out.push($crate::intern::ExtraWord::to_word(self.$field));)*
                let _ = out;
            }
        }
    };
}

/// Appends `value` to `extra` and returns the index of its first word
/// (the body of Zig's `add*ExtraAssumeCapacity`).
pub fn add_extra<T: ExtraData>(extra: &mut Vec<u32>, value: &T) -> u32 {
    let index = u32::try_from(extra.len()).expect("extra index overflow");
    value.to_extra(extra);
    index
}

/// The variable-length data stored after an extra struct
/// (`TypeExtraDataTrail`, `ConstantExtraDataTrail`, ...): an index into the
/// extra array that advances as items are read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ExtraDataTrail {
    pub index: u32,
}

impl ExtraDataTrail {
    /// `trail.next(len, T, ...)`: the next `len` words as `T`s.
    pub fn next<T: ExtraWord>(&mut self, len: u32, extra: &[u32]) -> Vec<T> {
        let start = self.index as usize;
        let items = extra[start..start + len as usize]
            .iter()
            .map(|&word| T::from_word(word))
            .collect();
        self.index += len;
        items
    }

    /// [`ExtraDataTrail::next`] into a reused buffer: clears `out` and fills
    /// it with the next `len` words as `T`s (upstream's `next` returns a
    /// slice of `extra`, so it never allocates either).
    pub fn next_into<T: ExtraWord>(&mut self, len: u32, extra: &[u32], out: &mut Vec<T>) {
        let start = self.index as usize;
        out.clear();
        out.extend(
            extra[start..start + len as usize]
                .iter()
                .map(|&word| T::from_word(word)),
        );
        self.index += len;
    }

    /// `trail.nextMut(len, T, ...)`: the next `len` raw words, writable in
    /// place (convert with [`ExtraWord`]).
    pub fn next_mut<'a>(&mut self, len: u32, extra: &'a mut [u32]) -> &'a mut [u32] {
        let start = self.index as usize;
        self.index += len;
        &mut extra[start..start + len as usize]
    }
}

/// `struct { data: T, trail: ExtraDataTrail }` returned by the
/// `*ExtraDataTrail` functions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ExtraDataTrailResult<T, Trail> {
    pub data: T,
    pub trail: Trail,
}

/// Reads a `T` at `index` and returns it with the trail that follows it
/// (the body of Zig's `*ExtraDataTrail` functions).
pub fn extra_data_trail<T: ExtraData>(
    extra: &[u32],
    index: u32,
) -> ExtraDataTrailResult<T, ExtraDataTrail> {
    let data = T::from_extra(&extra[index as usize..]);
    ExtraDataTrailResult {
        data,
        trail: ExtraDataTrail {
            index: index + T::LEN as u32,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    struct Idx(u32);
    crate::impl_extra_word_newtype!(Idx);

    crate::extra_data! {
        struct Pair {
            a: Idx,
            len: u32,
        }
    }

    #[test]
    fn extra_data_round_trips_in_field_order() {
        let mut extra = vec![99];
        let index = add_extra(&mut extra, &Pair { a: Idx(7), len: 2 });
        extra.extend([10, 11]);
        assert_eq!(index, 1);
        assert_eq!(extra, [99, 7, 2, 10, 11]);
        assert_eq!(Pair::LEN, 2);
        let mut result = extra_data_trail::<Pair>(&extra, index);
        assert_eq!(result.data, Pair { a: Idx(7), len: 2 });
        assert_eq!(result.trail.index, 3);
        let items: Vec<Idx> = result.trail.next(result.data.len, &extra);
        assert_eq!(items, [Idx(10), Idx(11)]);
        assert_eq!(result.trail.index, 5);
    }

    #[test]
    fn intern_map_assigns_insertion_indices() {
        let mut keys: Vec<&str> = Vec::new();
        let mut map = InternMap::new();
        for key in ["a", "b", "a", "c", "b"] {
            map.ensure_unused_capacity(1);
            let gop = map.get_or_put_assume_capacity_adapted(hash_of(key), |i| keys[i] == key);
            if !gop.found_existing {
                keys.push(key);
            }
        }
        assert_eq!(keys, ["a", "b", "c"]);
        assert_eq!(map.count(), 3);
        assert_eq!(
            map.get_index_adapted(hash_of("c"), |i| keys[i] == "c"),
            Some(2)
        );
        assert_eq!(map.add_one_unindexed_assume_capacity(), 3);
        assert_eq!(map.count(), 4);
        assert_eq!(
            map.get_index_adapted(hash_of("d"), |i| keys[i] == "d"),
            None
        );
    }
}
