use std::alloc::Layout;
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::fmt::{Debug, Display, Formatter};
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::mem::{ManuallyDrop, MaybeUninit};
use std::ops::{Deref, DerefMut};
use std::ptr::{self, NonNull};
use std::slice;

use crate::sexpr::{Sexpr, write_escaped};

const DEFAULT_ARENA_CAPACITY: usize = 4096;

pub(crate) struct ArenaAllocLimit;

#[cold]
#[inline(never)]
fn handle_alloc_err(has_limit: bool, silent_limit: bool) -> ! {
    if has_limit {
        if silent_limit {
            std::panic::resume_unwind(Box::new(ArenaAllocLimit));
        }
        panic!("arena allocation limit exceeded");
    }
    panic!("out of memory");
}

/// Bump arena that owns all node, list, and copied string memory for one AST.
///
/// Types allocated in this arena must not need `Drop`. When the arena drops,
/// it releases all chunks in `O(1)` without tree traversal.
#[derive(Debug)]
pub struct Arena {
    bump: bumpalo::Bump,
    silent_limit: bool,
}

impl Arena {
    /// Creates an arena with the default initial capacity of 4096 bytes.
    #[inline]
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_ARENA_CAPACITY)
    }

    /// Creates an arena with space pre-allocated for at least `capacity` bytes.
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            bump: bumpalo::Bump::with_capacity(capacity),
            silent_limit: false,
        }
    }

    /// Creates an arena with a maximum backing allocation of `max_bytes` bytes.
    #[inline]
    pub fn with_limit(max_bytes: usize) -> Self {
        let bump = bumpalo::Bump::new();
        bump.set_allocation_limit(Some(max_bytes));
        Self {
            bump,
            silent_limit: false,
        }
    }

    #[inline]
    pub(crate) fn with_silent_limit(max_bytes: usize) -> Self {
        let bump = bumpalo::Bump::new();
        bump.set_allocation_limit(Some(max_bytes));
        Self {
            bump,
            silent_limit: true,
        }
    }

    /// Sets or clears the backing allocation limit in bytes.
    #[inline]
    pub fn set_allocation_limit(&self, limit: Option<usize>) {
        self.bump.set_allocation_limit(limit);
    }

    /// Returns the backing allocation limit in bytes, or `None` when unlimited.
    #[inline]
    pub fn allocation_limit(&self) -> Option<usize> {
        self.bump.allocation_limit()
    }

    /// Runs `f` with a temporary arena and returns its result.
    ///
    /// The arena drops when `f` returns.
    pub fn with<F, R>(f: F) -> R
    where
        F: for<'a> FnOnce(&'a Arena) -> R,
    {
        let arena = Arena::new();
        f(&arena)
    }

    /// Allocates `value` in this arena and returns a mutable reference to it.
    ///
    /// If `T` needs drop glue, compilation fails.
    ///
    /// ```compile_fail
    /// let arena = dbt_asdl::Arena::new();
    /// let _ = arena.alloc(String::from("needs drop"));
    /// ```
    #[inline]
    #[allow(clippy::mut_from_ref)]
    pub fn alloc<T>(&self, value: T) -> &mut T {
        const { assert!(!std::mem::needs_drop::<T>()) };
        self.bump.try_alloc(value).unwrap_or_else(|_| {
            handle_alloc_err(self.bump.allocation_limit().is_some(), self.silent_limit)
        })
    }

    /// Copies `s` into this arena and returns an [`ArenaStr`] for the copy.
    #[inline]
    pub fn alloc_str<'a>(&'a self, s: &str) -> ArenaStr<'a> {
        let copied = self.bump.try_alloc_str(s).unwrap_or_else(|_| {
            handle_alloc_err(self.bump.allocation_limit().is_some(), self.silent_limit)
        });
        ArenaStr::from_str(copied)
    }

    /// Copies `src` into this arena and returns a mutable slice for the copy.
    #[inline]
    #[allow(clippy::mut_from_ref)]
    pub fn alloc_slice_copy<'a, T: Copy>(&'a self, src: &[T]) -> &'a mut [T] {
        self.bump.try_alloc_slice_copy(src).unwrap_or_else(|_| {
            handle_alloc_err(self.bump.allocation_limit().is_some(), self.silent_limit)
        })
    }

    #[inline]
    pub(crate) fn alloc_list_store<T>(&self, cap: usize) -> NonNull<T> {
        const { assert!(!std::mem::needs_drop::<T>()) };
        let layout = Layout::array::<T>(cap).expect("slice layout overflow");
        self.bump
            .try_alloc_layout(layout)
            .unwrap_or_else(|_| {
                handle_alloc_err(self.bump.allocation_limit().is_some(), self.silent_limit)
            })
            .cast::<T>()
    }

    /// Returns the total number of bytes allocated by the underlying bump chunks.
    #[inline]
    pub fn allocated_bytes(&self) -> usize {
        self.bump.allocated_bytes()
    }
}

impl Default for Arena {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

/// Non-null UTF-8 string slice in the input buffer or an [`Arena`].
///
/// The layout is C-compatible (`{ ptr, len }`) and matches `OptStr`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ArenaStr<'a> {
    ptr: NonNull<u8>,
    len: usize,
    _marker: PhantomData<&'a str>,
}

// SAFETY: `ArenaStr<'a>` is an immutable view of UTF-8 bytes valid for `'a`, like `&'a str`.
unsafe impl Send for ArenaStr<'_> {}
// SAFETY: See the `Send` implementation.
unsafe impl Sync for ArenaStr<'_> {}

impl<'a> ArenaStr<'a> {
    /// An empty string slice.
    pub const EMPTY: Self = Self {
        ptr: NonNull::dangling(),
        len: 0,
        _marker: PhantomData,
    };

    /// Creates an [`ArenaStr`] that borrows `s` directly.
    #[inline]
    pub const fn from_str(s: &'a str) -> Self {
        // SAFETY: A Rust `&str` pointer is always non-null.
        let ptr = unsafe { NonNull::new_unchecked(s.as_ptr().cast_mut()) };
        Self {
            ptr,
            len: s.len(),
            _marker: PhantomData,
        }
    }

    /// Returns the underlying string slice with lifetime `'a`.
    #[inline]
    pub const fn as_str(self) -> &'a str {
        // SAFETY: `self.ptr` and `self.len` come from a valid UTF-8 `&'a str` or `EMPTY`.
        let bytes = unsafe { slice::from_raw_parts(self.ptr.as_ptr(), self.len) };
        // SAFETY: The bytes are valid UTF-8.
        unsafe { std::str::from_utf8_unchecked(bytes) }
    }

    /// Returns the byte length of this string.
    #[inline]
    pub const fn len(self) -> usize {
        self.len
    }

    /// Returns `true` if this string has length zero.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.len == 0
    }
}

impl Default for ArenaStr<'_> {
    #[inline]
    fn default() -> Self {
        Self::EMPTY
    }
}

impl Deref for ArenaStr<'_> {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for ArenaStr<'_> {
    #[inline]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for ArenaStr<'_> {
    #[inline]
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl<'a> From<&'a str> for ArenaStr<'a> {
    #[inline]
    fn from(s: &'a str) -> Self {
        Self::from_str(s)
    }
}

impl PartialEq for ArenaStr<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl PartialEq<str> for ArenaStr<'_> {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for ArenaStr<'_> {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<ArenaStr<'_>> for str {
    #[inline]
    fn eq(&self, other: &ArenaStr<'_>) -> bool {
        self == other.as_str()
    }
}

impl PartialEq<ArenaStr<'_>> for &str {
    #[inline]
    fn eq(&self, other: &ArenaStr<'_>) -> bool {
        *self == other.as_str()
    }
}

impl Eq for ArenaStr<'_> {}

impl PartialOrd for ArenaStr<'_> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ArenaStr<'_> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl Hash for ArenaStr<'_> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl Debug for ArenaStr<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(self.as_str(), f)
    }
}

impl Display for ArenaStr<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Display::fmt(self.as_str(), f)
    }
}

impl Sexpr for ArenaStr<'_> {
    fn write_sexpr(&self, out: &mut String) {
        write_escaped(self.as_str(), out);
    }
}

/// Optional UTF-8 string slice in the C-compatible arena layout.
///
/// A null `ptr` represents `None`. A non-null `ptr` represents `Some`, even when `len` is zero.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OptStr<'a> {
    ptr: *const u8,
    len: usize,
    _marker: PhantomData<Option<&'a str>>,
}

// SAFETY: `OptStr<'a>` is an immutable optional view of UTF-8 bytes valid for `'a`.
unsafe impl Send for OptStr<'_> {}
// SAFETY: See the `Send` implementation.
unsafe impl Sync for OptStr<'_> {}

impl<'a> OptStr<'a> {
    /// The absent (`None`) optional string.
    pub const NONE: Self = Self {
        ptr: ptr::null(),
        len: 0,
        _marker: PhantomData,
    };

    /// Wraps `s` as a present optional string.
    #[inline]
    pub const fn some(s: ArenaStr<'a>) -> Self {
        Self {
            ptr: s.ptr.as_ptr(),
            len: s.len,
            _marker: PhantomData,
        }
    }

    /// Borrows `s` as a present optional string.
    #[inline]
    pub const fn from_str(s: &'a str) -> Self {
        Self::some(ArenaStr::from_str(s))
    }

    /// Returns `true` if this value is `None`.
    #[inline]
    pub const fn is_none(self) -> bool {
        self.ptr.is_null()
    }

    /// Returns `true` if this value is `Some`.
    #[inline]
    pub const fn is_some(self) -> bool {
        !self.ptr.is_null()
    }

    /// Converts this value into `Option<ArenaStr<'a>>`.
    #[inline]
    pub const fn get(self) -> Option<ArenaStr<'a>> {
        match NonNull::new(self.ptr.cast_mut()) {
            Some(ptr) => Some(ArenaStr {
                ptr,
                len: self.len,
                _marker: PhantomData,
            }),
            None => None,
        }
    }

    /// Converts this value into `Option<&'a str>`.
    #[inline]
    pub const fn as_str(self) -> Option<&'a str> {
        match self.get() {
            Some(s) => Some(s.as_str()),
            None => None,
        }
    }
}

impl Default for OptStr<'_> {
    #[inline]
    fn default() -> Self {
        Self::NONE
    }
}

impl<'a> From<Option<ArenaStr<'a>>> for OptStr<'a> {
    #[inline]
    fn from(value: Option<ArenaStr<'a>>) -> Self {
        match value {
            Some(s) => Self::some(s),
            None => Self::NONE,
        }
    }
}

impl<'a> From<Option<&'a str>> for OptStr<'a> {
    #[inline]
    fn from(value: Option<&'a str>) -> Self {
        match value {
            Some(s) => Self::from_str(s),
            None => Self::NONE,
        }
    }
}

impl PartialEq for OptStr<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for OptStr<'_> {}

impl Hash for OptStr<'_> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl Debug for OptStr<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Debug::fmt(&self.as_str(), f)
    }
}

impl Sexpr for OptStr<'_> {
    fn write_sexpr(&self, out: &mut String) {
        self.as_str().write_sexpr(out);
    }
}

/// Maximum number of elements stored inline in an [`ArenaList`].
#[cfg(target_pointer_width = "32")]
pub const ARENA_LIST_INLINE_CAPACITY: usize = 4;
/// Maximum number of elements stored inline in an [`ArenaList`].
#[cfg(not(target_pointer_width = "32"))]
pub const ARENA_LIST_INLINE_CAPACITY: usize = 3;

const ARENA_LIST_INITIAL_SPILL_CAPACITY: usize = 8;

#[repr(C)]
pub(crate) union ArenaListStorage<T> {
    inline: ManuallyDrop<[MaybeUninit<T>; ARENA_LIST_INLINE_CAPACITY]>,
    spilled: NonNull<T>,
}

/// Growable C-compatible list backed by an [`Arena`].
///
/// The list stores up to [`ARENA_LIST_INLINE_CAPACITY`] elements inline. If
/// more elements are added, the list moves them into a buffer in `arena`.
/// Elements must not need `Drop`.
#[repr(C)]
pub struct ArenaList<'a, T> {
    pub(crate) len: u32,
    pub(crate) cap: u32,
    pub(crate) storage: ArenaListStorage<T>,
    _marker: PhantomData<&'a [T]>,
}

// SAFETY: `ArenaList<'a, T>` owns its elements exclusively and has no interior mutability.
unsafe impl<T: Send> Send for ArenaList<'_, T> {}
// SAFETY: Shared references to `ArenaList<'a, T>` only expose `&[T]`.
unsafe impl<T: Sync> Sync for ArenaList<'_, T> {}

impl<'a, T> ArenaList<'a, T> {
    /// Creates an empty list with inline storage.
    ///
    /// If `T` needs drop glue, compilation fails.
    ///
    /// ```compile_fail
    /// let _list: dbt_asdl::ArenaList<'_, String> = dbt_asdl::ArenaList::new();
    /// ```
    #[inline(always)]
    pub const fn new() -> Self {
        const { assert!(!std::mem::needs_drop::<T>()) };
        Self {
            len: 0,
            cap: 0,
            storage: ArenaListStorage {
                inline: ManuallyDrop::new(
                    [const { MaybeUninit::uninit() }; ARENA_LIST_INLINE_CAPACITY],
                ),
            },
            _marker: PhantomData,
        }
    }

    /// Creates an empty list with space for at least `cap` elements.
    ///
    /// Keeps inline storage when `cap` fits within [`ARENA_LIST_INLINE_CAPACITY`].
    #[inline]
    pub fn with_capacity_in(cap: usize, arena: &'a Arena) -> Self {
        const { assert!(!std::mem::needs_drop::<T>()) };
        if cap <= ARENA_LIST_INLINE_CAPACITY {
            return Self::new();
        }
        let alloc_cap = cap.max(ARENA_LIST_INITIAL_SPILL_CAPACITY);
        let cap_u32 = u32::try_from(alloc_cap).expect("ArenaList capacity overflow");
        let dst = arena.alloc_list_store::<T>(alloc_cap);
        Self {
            len: 0,
            cap: cap_u32,
            storage: ArenaListStorage { spilled: dst },
            _marker: PhantomData,
        }
    }

    /// Returns the number of elements in the list.
    #[inline(always)]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    /// Returns `true` if the list contains no elements.
    #[inline(always)]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline(always)]
    fn data_ptr(&self) -> *const T {
        if self.cap == 0 {
            // SAFETY: `cap == 0` selects the inline array, and `MaybeUninit<T>` has the layout of `T`.
            unsafe { self.storage.inline.as_ptr().cast::<T>() }
        } else {
            // SAFETY: `cap > 0` selects the spilled arena buffer.
            unsafe { self.storage.spilled.as_ptr().cast_const() }
        }
    }

    #[inline(always)]
    fn data_ptr_mut(&mut self) -> *mut T {
        if self.cap == 0 {
            // SAFETY: `cap == 0` selects the inline array, and `MaybeUninit<T>` has the layout of `T`.
            unsafe { (*self.storage.inline).as_mut_ptr().cast::<T>() }
        } else {
            // SAFETY: `cap > 0` selects the spilled arena buffer.
            unsafe { self.storage.spilled.as_ptr() }
        }
    }

    /// Returns a shared slice of all elements in the list.
    #[inline(always)]
    pub fn as_slice(&self) -> &[T] {
        // SAFETY: The first `self.len` elements in the active buffer are initialized.
        unsafe { slice::from_raw_parts(self.data_ptr(), self.len as usize) }
    }

    /// Returns a mutable slice of all elements in the list.
    #[inline(always)]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        let len = self.len as usize;
        // SAFETY: The first `len` elements in the active buffer are initialized.
        unsafe { slice::from_raw_parts_mut(self.data_ptr_mut(), len) }
    }

    /// Appends `value` to the list. Allocates or grows storage in `arena` when full.
    #[inline]
    pub fn push(&mut self, value: T, arena: &'a Arena) {
        const { assert!(!std::mem::needs_drop::<T>()) };
        let len = self.len as usize;
        if self.cap == 0 {
            if len < ARENA_LIST_INLINE_CAPACITY {
                // SAFETY: `cap == 0` selects the inline array and `len` is in bounds.
                unsafe {
                    (*self.storage.inline).get_unchecked_mut(len).write(value);
                }
                self.len = (len + 1) as u32;
                return;
            }
            self.spill_and_push(value, arena);
        } else if len < self.cap as usize {
            // SAFETY: `cap > 0` selects the spilled buffer and `len < cap`.
            unsafe {
                self.storage.spilled.as_ptr().add(len).write(value);
            }
            self.len = (len + 1) as u32;
        } else {
            self.grow_and_push(value, arena);
        }
    }

    /// Removes and returns the last element. If the list is empty, returns `None`.
    #[inline]
    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        let idx = self.len as usize;
        let ptr = self.data_ptr_mut();
        // SAFETY: Slot `idx` was initialized before `len` decreased. `T` has no drop glue.
        Some(unsafe { ptr.add(idx).read() })
    }

    /// Shortens the list to keep the first `len` elements.
    ///
    /// If `len` is greater than or equal to the current length, the list does not change.
    #[inline]
    pub fn truncate(&mut self, len: usize) {
        if len < self.len as usize {
            self.len = len as u32;
        }
    }

    /// Appends all elements yielded by `iter` into this list using `arena`.
    #[inline]
    pub fn extend_in<I: IntoIterator<Item = T>>(&mut self, iter: I, arena: &'a Arena) {
        for item in iter {
            self.push(item, arena);
        }
    }

    /// Builds a list from all elements yielded by `iter` using `arena`.
    #[inline]
    pub fn from_iter_in<I: IntoIterator<Item = T>>(iter: I, arena: &'a Arena) -> Self {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        let mut list = Self::with_capacity_in(lower, arena);
        for item in iter {
            list.push(item, arena);
        }
        list
    }

    /// Copies every element of `src` into a new list.
    #[inline]
    pub fn from_slice_in(src: &[T], arena: &'a Arena) -> Self
    where
        T: Copy,
    {
        const { assert!(!std::mem::needs_drop::<T>()) };
        let len = src.len();
        if len <= ARENA_LIST_INLINE_CAPACITY {
            let mut list = Self::new();
            // SAFETY: `len <= ARENA_LIST_INLINE_CAPACITY` and `list` uses inline storage.
            unsafe {
                ptr::copy_nonoverlapping(
                    src.as_ptr(),
                    (*list.storage.inline).as_mut_ptr().cast::<T>(),
                    len,
                );
            }
            list.len = len as u32;
            return list;
        }
        let len_u32 = u32::try_from(len).expect("ArenaList capacity overflow");
        let dst = arena.alloc_list_store::<T>(len);
        // SAFETY: `dst` has space for `len` elements of `T`.
        unsafe {
            ptr::copy_nonoverlapping(src.as_ptr(), dst.as_ptr(), len);
        }
        Self {
            len: len_u32,
            cap: len_u32,
            storage: ArenaListStorage { spilled: dst },
            _marker: PhantomData,
        }
    }

    #[cold]
    #[inline(never)]
    fn spill_and_push(&mut self, value: T, arena: &'a Arena) {
        debug_assert_eq!(self.cap, 0);
        debug_assert_eq!(self.len as usize, ARENA_LIST_INLINE_CAPACITY);
        let dst = arena.alloc_list_store::<T>(ARENA_LIST_INITIAL_SPILL_CAPACITY);
        // SAFETY: `cap == 0` selects the inline array with `ARENA_LIST_INLINE_CAPACITY`
        // initialized elements, and `dst` holds `ARENA_LIST_INITIAL_SPILL_CAPACITY` elements.
        unsafe {
            ptr::copy_nonoverlapping(
                self.storage.inline.as_ptr().cast::<T>(),
                dst.as_ptr(),
                ARENA_LIST_INLINE_CAPACITY,
            );
            dst.as_ptr().add(ARENA_LIST_INLINE_CAPACITY).write(value);
        }
        self.storage.spilled = dst;
        self.cap = ARENA_LIST_INITIAL_SPILL_CAPACITY as u32;
        self.len = (ARENA_LIST_INLINE_CAPACITY + 1) as u32;
    }

    #[cold]
    #[inline(never)]
    fn grow_and_push(&mut self, value: T, arena: &'a Arena) {
        debug_assert!(self.cap > 0);
        debug_assert_eq!(self.len, self.cap);
        let old_cap = self.cap as usize;
        let new_cap = self
            .cap
            .checked_mul(2)
            .expect("ArenaList capacity overflow");
        let dst = arena.alloc_list_store::<T>(new_cap as usize);
        // SAFETY: `self.storage.spilled` holds `old_cap` initialized elements,
        // and `dst` holds `new_cap` elements.
        unsafe {
            ptr::copy_nonoverlapping(self.storage.spilled.as_ptr(), dst.as_ptr(), old_cap);
            dst.as_ptr().add(old_cap).write(value);
        }
        self.storage.spilled = dst;
        self.cap = new_cap;
        self.len = (old_cap + 1) as u32;
    }
}

impl<T> Default for ArenaList<'_, T> {
    #[inline(always)]
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Deref for ArenaList<'_, T> {
    type Target = [T];

    #[inline(always)]
    fn deref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T> DerefMut for ArenaList<'_, T> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut [T] {
        self.as_mut_slice()
    }
}

impl<'b, T> IntoIterator for &'b ArenaList<'_, T> {
    type Item = &'b T;
    type IntoIter = slice::Iter<'b, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl<'b, T> IntoIterator for &'b mut ArenaList<'_, T> {
    type Item = &'b mut T;
    type IntoIter = slice::IterMut<'b, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_mut_slice().iter_mut()
    }
}

impl<T: PartialEq> PartialEq for ArenaList<'_, T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: PartialEq> PartialEq<[T]> for ArenaList<'_, T> {
    #[inline]
    fn eq(&self, other: &[T]) -> bool {
        self.as_slice() == other
    }
}

impl<T: PartialEq> PartialEq<&[T]> for ArenaList<'_, T> {
    #[inline]
    fn eq(&self, other: &&[T]) -> bool {
        self.as_slice() == *other
    }
}

impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for ArenaList<'_, T> {
    #[inline]
    fn eq(&self, other: &[T; N]) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: PartialEq, const N: usize> PartialEq<&[T; N]> for ArenaList<'_, T> {
    #[inline]
    fn eq(&self, other: &&[T; N]) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: Eq> Eq for ArenaList<'_, T> {}

impl<T: Hash> Hash for ArenaList<'_, T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_slice().hash(state);
    }
}

impl<T: Debug> Debug for ArenaList<'_, T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.as_slice()).finish()
    }
}

impl<T: Sexpr> Sexpr for ArenaList<'_, T> {
    fn write_sexpr(&self, out: &mut String) {
        self.as_slice().write_sexpr(out);
    }
}

/// Constructs an [`ArenaList`].
///
/// Use `arena_list![]` for a `const`-compatible empty list, or
/// `arena_list![in arena; a, b, c]` to populate a list in `arena`.
#[macro_export]
macro_rules! arena_list {
    () => {
        $crate::ArenaList::new()
    };
    (in $arena:expr $(;)?) => {{
        let _: &$crate::Arena = $arena;
        $crate::ArenaList::new()
    }};
    (in $arena:expr; $($elem:expr),+ $(,)?) => {{
        let __arena: &$crate::Arena = $arena;
        let mut __list = $crate::ArenaList::with_capacity_in(
            const { [$({ let _ = stringify!($elem); }),+].len() },
            __arena,
        );
        $(__list.push($elem, __arena);)+
        __list
    }};
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::mem::{align_of, needs_drop, offset_of, size_of};

    use super::*;
    use crate::sexpr::StringList;

    fn assert_send_sync<T: Send + Sync>() {}

    fn hash_of<T: Hash + ?Sized>(value: &T) -> u64 {
        let mut h = DefaultHasher::new();
        value.hash(&mut h);
        h.finish()
    }

    #[test]
    fn arena_types_have_expected_c_abi_layout_and_no_drop_glue() {
        assert_send_sync::<ArenaStr<'_>>();
        assert_send_sync::<OptStr<'_>>();
        assert_send_sync::<ArenaList<'_, i32>>();
        assert_send_sync::<ArenaList<'_, ArenaStr<'_>>>();
        assert_send_sync::<ArenaList<'_, &u8>>();

        assert!(!needs_drop::<ArenaStr<'_>>());
        assert!(!needs_drop::<OptStr<'_>>());
        assert!(!needs_drop::<ArenaList<'_, i32>>());
        assert!(!needs_drop::<ArenaList<'_, ArenaStr<'_>>>());
        assert!(!needs_drop::<ArenaList<'_, ArenaList<'_, i32>>>());

        assert_eq!(size_of::<ArenaStr<'_>>(), 2 * size_of::<usize>());
        assert_eq!(align_of::<ArenaStr<'_>>(), align_of::<usize>());
        assert_eq!(offset_of!(ArenaStr<'_>, ptr), 0);
        assert_eq!(offset_of!(ArenaStr<'_>, len), size_of::<usize>());

        assert_eq!(size_of::<OptStr<'_>>(), 2 * size_of::<usize>());
        assert_eq!(align_of::<OptStr<'_>>(), align_of::<usize>());
        assert_eq!(offset_of!(OptStr<'_>, ptr), 0);
        assert_eq!(offset_of!(OptStr<'_>, len), size_of::<usize>());

        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(size_of::<ArenaStr<'_>>(), 16);
            assert_eq!(align_of::<ArenaStr<'_>>(), 8);
            assert_eq!(size_of::<OptStr<'_>>(), 16);
            assert_eq!(align_of::<OptStr<'_>>(), 8);

            assert_eq!(size_of::<ArenaList<'_, *const u8>>(), 32);
            assert_eq!(align_of::<ArenaList<'_, *const u8>>(), 8);
            assert_eq!(offset_of!(ArenaList<'_, *const u8>, len), 0);
            assert_eq!(offset_of!(ArenaList<'_, *const u8>, cap), 4);
            assert_eq!(offset_of!(ArenaList<'_, *const u8>, storage), 8);

            assert_eq!(size_of::<ArenaList<'_, ArenaStr<'_>>>(), 56);
            assert_eq!(align_of::<ArenaList<'_, ArenaStr<'_>>>(), 8);
            assert_eq!(offset_of!(ArenaList<'_, ArenaStr<'_>>, storage), 8);

            assert_eq!(size_of::<ArenaList<'_, u8>>(), 16);
            assert_eq!(align_of::<ArenaList<'_, u8>>(), 8);
            assert_eq!(offset_of!(ArenaList<'_, u8>, storage), 8);

            assert_eq!(size_of::<ArenaList<'_, i32>>(), 24);
            assert_eq!(align_of::<ArenaList<'_, i32>>(), 8);
            assert_eq!(offset_of!(ArenaList<'_, i32>, storage), 8);
        }

        #[cfg(target_pointer_width = "32")]
        {
            assert_eq!(size_of::<ArenaList<'_, *const u8>>(), 24);
            assert_eq!(align_of::<ArenaList<'_, *const u8>>(), 4);
        }
    }

    #[test]
    fn arena_alloc_helpers_and_with_scope() {
        let result = Arena::with(|arena| {
            let num = arena.alloc(42_i32);
            *num += 1;
            let copied = arena.alloc_str("hello");
            let slice = arena.alloc_slice_copy(&[1_u8, 2, 3]);
            slice[1] = 20;
            assert!(arena.allocated_bytes() >= 4096);
            (*num, copied.as_str().to_owned(), slice.to_vec())
        });
        assert_eq!(result, (43, "hello".to_string(), vec![1, 20, 3]));

        let small = Arena::with_capacity(64);
        let s = small.alloc_str("abc");
        assert_eq!(s, "abc");
        assert!(small.allocated_bytes() > 0);
    }

    #[test]
    #[cfg_attr(not(panic = "unwind"), ignore = "needs panic=unwind")]
    fn arena_allocation_limit_panics_publicly_and_unwinds_silently_for_ffi() {
        let public = Arena::with_limit(64);
        assert_eq!(public.allocation_limit(), Some(64));
        let public_err = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = public.alloc_slice_copy(&[0_u8; 256]);
        }))
        .expect_err("public allocation above limit must panic");
        assert!(!public_err.is::<ArenaAllocLimit>());
        assert_eq!(public_err.downcast_ref::<&str>(), Some(&"arena allocation limit exceeded"));

        let silent = Arena::with_silent_limit(64);
        assert_eq!(silent.allocation_limit(), Some(64));
        let silent_err = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = silent.alloc_slice_copy(&[0_u8; 256]);
        }))
        .expect_err("silent allocation above limit must unwind with marker");
        assert!(silent_err.is::<ArenaAllocLimit>());

        silent.set_allocation_limit(None);
        assert_eq!(silent.allocation_limit(), None);
        let big = silent.alloc_slice_copy(&[7_u8; 256]);
        assert_eq!(big.len(), 256);
    }

    #[test]
    fn arena_str_preserves_lifetime_and_traits() {
        let input = String::from("select");
        let a = ArenaStr::from_str(&input);
        let borrowed: &str = a.as_str();
        assert_eq!(borrowed.as_ptr(), input.as_ptr());
        assert_eq!(a.len(), 6);
        assert!(!a.is_empty());

        let empty = ArenaStr::default();
        assert_eq!(empty, ArenaStr::EMPTY);
        assert_eq!(empty, "");
        assert_eq!("", empty);
        assert!(empty.is_empty());
        assert_eq!(empty.len(), 0);
        assert_eq!(empty.as_str(), "");

        let b: ArenaStr<'_> = "select".into();
        let c = ArenaStr::from_str("where");
        assert_eq!(a, b);
        assert_eq!(a, "select");
        assert_eq!(*a, *"select");
        assert_eq!(a.as_ref(), "select");
        assert!(a < c);
        assert_eq!(hash_of(&a), hash_of(&"select"));
        assert_eq!(format!("{a}"), "select");
        assert_eq!(format!("{a:?}"), "\"select\"");
        assert_eq!(a.to_sexpr(), "\"select\"");

        let mut map: HashMap<ArenaStr<'_>, i32> = HashMap::new();
        map.insert(a, 7);
        assert_eq!(map.get("select"), Some(&7));
    }

    #[test]
    fn opt_str_distinguishes_none_from_some_empty() {
        let none = OptStr::NONE;
        let some_empty = OptStr::some(ArenaStr::EMPTY);
        let from_empty = OptStr::from_str("");
        let some_val = OptStr::from_str("abc");

        assert!(none.is_none());
        assert!(!none.is_some());
        assert_eq!(none.get(), None);
        assert_eq!(none.as_str(), None);
        assert_eq!(none, OptStr::default());
        assert_eq!(none.to_sexpr(), "None");
        assert_eq!(format!("{none:?}"), "None");

        assert!(!some_empty.is_none());
        assert!(some_empty.is_some());
        assert_eq!(some_empty.get(), Some(ArenaStr::EMPTY));
        assert_eq!(some_empty.as_str(), Some(""));
        assert_eq!(some_empty, from_empty);
        assert_ne!(none, some_empty);
        assert_eq!(some_empty.to_sexpr(), "\"\"");
        assert_eq!(format!("{some_empty:?}"), "Some(\"\")");

        assert_eq!(OptStr::from(Some(ArenaStr::from_str("abc"))), some_val);
        assert_eq!(OptStr::from(None::<ArenaStr<'_>>), none);
        assert_eq!(OptStr::from(Some("abc")), some_val);
        assert_eq!(OptStr::from(None::<&str>), none);
        assert_eq!(hash_of(&some_val), hash_of(&Some("abc")));
        assert_eq!(hash_of(&none), hash_of(&None::<&str>));
        assert_eq!(some_val.to_sexpr(), "\"abc\"");
    }

    #[test]
    fn arena_list_inline_spill_grow_pop_and_truncate() {
        Arena::with(|arena| {
            let mut list = ArenaList::<usize>::new();

            assert!(list.is_empty());
            assert_eq!(list.len(), 0);
            assert_eq!(list.cap, 0);
            assert!(list.as_slice().is_empty());
            assert_eq!(list.pop(), None);
            list.truncate(5);
            assert_eq!(list.len(), 0);

            for value in 0..ARENA_LIST_INLINE_CAPACITY {
                list.push(value, arena);
                assert_eq!(list.cap, 0);
                assert_eq!(list.len(), value + 1);
                assert_eq!(list[value], value);
            }
            assert_eq!(list.get(ARENA_LIST_INLINE_CAPACITY), None);

            list.truncate(10);
            assert_eq!(list.len(), ARENA_LIST_INLINE_CAPACITY);
            assert_eq!(list.pop(), Some(ARENA_LIST_INLINE_CAPACITY - 1));
            list.truncate(1);
            assert_eq!(list, [0]);
            assert_eq!(list.cap, 0);

            for value in 1..ARENA_LIST_INLINE_CAPACITY {
                list.push(value, arena);
            }
            assert_eq!(list.cap, 0);

            list.push(ARENA_LIST_INLINE_CAPACITY, arena);
            assert_eq!(list.cap as usize, ARENA_LIST_INITIAL_SPILL_CAPACITY);
            assert_eq!(list.len(), ARENA_LIST_INLINE_CAPACITY + 1);

            for value in (ARENA_LIST_INLINE_CAPACITY + 1)..ARENA_LIST_INITIAL_SPILL_CAPACITY {
                list.push(value, arena);
                assert_eq!(list.cap as usize, ARENA_LIST_INITIAL_SPILL_CAPACITY);
            }

            list.push(ARENA_LIST_INITIAL_SPILL_CAPACITY, arena);
            assert_eq!(list.cap as usize, 2 * ARENA_LIST_INITIAL_SPILL_CAPACITY);

            for value in (ARENA_LIST_INITIAL_SPILL_CAPACITY + 1)..35 {
                list.push(value, arena);
            }
            assert_eq!(list.len(), 35);
            assert_eq!(list.cap, 64);
            assert!(list.iter().copied().eq(0..35));
            assert!((&list).into_iter().copied().eq(0..35));

            list.truncate(100);
            assert_eq!(list.len(), 35);
            list.truncate(5);
            assert_eq!(list.pop(), Some(4));
            list.push(40, arena);
            assert_eq!(list, [0, 1, 2, 3, 40]);
            assert_eq!(list.cap, 64);
            assert_eq!(format!("{list:?}"), "[0, 1, 2, 3, 40]");

            for elem in &mut list {
                *elem += 1;
            }
            assert_eq!(list, [1, 2, 3, 4, 41]);
        });
    }

    #[test]
    fn arena_list_constructors_nested_non_copy_zst_and_overaligned() {
        #[derive(Debug, PartialEq, Eq)]
        struct NonCopyHolder<'a> {
            xs: ArenaList<'a, i32>,
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(align(32))]
        struct Aligned(usize);

        Arena::with(|arena| {
            const EMPTY_CONST: ArenaList<'static, i32> = arena_list![];
            assert!(EMPTY_CONST.is_empty());

            let empty_in: ArenaList<'_, i32> = arena_list![in arena];
            assert!(empty_in.is_empty());

            let small = arena_list![in arena; 10_i32, 20, 30];
            assert_eq!(small.cap, 0);
            assert_eq!(small, [10, 20, 30]);
            assert_eq!(small, &[10, 20, 30]);
            assert_eq!(small.to_sexpr(), "[10 20 30]");

            let mut large = arena_list![in arena; 1_i32, 2, 3, 4, 5,];
            assert!(large.cap >= 8);
            assert_eq!(large, [1, 2, 3, 4, 5]);
            large.extend_in([6, 7], arena);
            assert_eq!(large, [1, 2, 3, 4, 5, 6, 7]);
            assert_eq!(hash_of(&large), hash_of(&[1_i32, 2, 3, 4, 5, 6, 7][..]));

            let mut from_slice_inline = ArenaList::from_slice_in(&[1_i32, 2], arena);
            assert_eq!(from_slice_inline.cap, 0);
            assert_eq!(from_slice_inline, [1, 2]);
            from_slice_inline.push(3, arena);
            assert_eq!(from_slice_inline.cap, 0);

            let mut from_slice_spilled = ArenaList::from_slice_in(&[1_i32, 2, 3, 4, 5], arena);
            assert_eq!(from_slice_spilled.cap, 5);
            from_slice_spilled.push(6, arena);
            assert_eq!(from_slice_spilled.cap, 10);
            assert_eq!(from_slice_spilled, [1, 2, 3, 4, 5, 6]);

            let mut count = 0_i32;
            let from_unknown_hint = ArenaList::from_iter_in(
                std::iter::from_fn(|| {
                    if count < 5 {
                        count += 1;
                        Some(count)
                    } else {
                        None
                    }
                }),
                arena,
            );
            assert_eq!(from_unknown_hint, [1, 2, 3, 4, 5]);

            let mut nested = ArenaList::<NonCopyHolder<'_>>::new();
            for i in 0..5 {
                nested.push(
                    NonCopyHolder {
                        xs: arena_list![in arena; i, i * 10],
                    },
                    arena,
                );
            }
            assert_eq!(nested.len(), 5);
            assert_eq!(nested[4].xs, [4, 40]);
            let popped = nested.pop().unwrap();
            assert_eq!(popped.xs, [4, 40]);
            assert_eq!(nested.len(), 4);

            let mut units = ArenaList::<()>::new();
            let mut aligned = ArenaList::<Aligned>::new();
            assert_eq!(aligned.as_ptr().align_offset(32), 0);
            for value in 0..20 {
                units.push((), arena);
                aligned.push(Aligned(value), arena);
                assert_eq!(aligned.as_ptr().align_offset(32), 0);
            }
            assert_eq!((units.len(), units.cap), (20, 32));
            assert_eq!(units.pop(), Some(()));
            assert_eq!(aligned.cap, 32);
            assert!(aligned.iter().map(|v| v.0).eq(0..20));

            let strs = arena_list![
                in arena;
                ArenaStr::from_str("db"),
                arena.alloc_str("users"),
                ArenaStr::from_str("id"),
            ];
            let sl = StringList::Arena(&strs);
            assert_eq!(sl.len(), 3);
            assert!(!sl.is_empty());
            assert_eq!(sl.get(1), Some("users"));
            assert_eq!(sl.get(3), None);
            assert_eq!(sl.into_iter().collect::<Vec<_>>(), vec!["db", "users", "id"]);
            assert_eq!(sl.to_sexpr(), "[\"db\" \"users\" \"id\"]");
        });
    }
}
