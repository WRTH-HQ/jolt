//! The types the checker gives to expressions.

use super::undecided::Undecided;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Type {
    Number,
    F32,
    Integer(Integer),
    Boolean,
    String,
    // types #strings
    StringPos,
    Object(Object),
    Optional(Optional),
    /// One of a fixed set of strings.
    /// [`Types::string_number`](super::Types::string_number) gives the
    /// number that stands for each.
    StringSet(StringSet),
    Union(Union),
    Enum(Enum),
    /// An array that grows, `T[]`.
    /// [`Types::element`](super::Types::element) gives the type of its
    /// elements.
    // types #arrays-map-and-set
    Array(Array),
    /// A fixed-size inline array, `Array<T, N>`.
    /// [`Types::fixed_element`](super::Types::fixed_element) and
    /// [`Types::fixed_length`](super::Types::fixed_length) give its element
    /// type and length.
    // low-level #fixed-size-arrays
    FixedArray(FixedArray),
    /// A part of an array where it is, `View<T>`: a borrow of the array.
    /// It is a view of arrays of the type it holds, of one of three
    /// kinds.
    // types #a-part-of-an-array-is-a-view
    View(Array, ViewKind),
    /// A function used as a value.
    /// [`Types::callable`](super::Types::callable) gives what it takes
    /// and returns.
    // ownership #6
    Function(Callable),
    // concurrency #starting-tasks
    Promise(Promise),
    /// A handle to a queue between tasks, `Channel<T>`.
    /// [`Types::sent`](super::Types::sent) gives the type of the values
    /// that go through it.
    // concurrency #two-ways-for-tasks-to-exchange-data
    Channel(Channel),
    /// A handle to an object that many handles share, `Shared<T>`.
    /// [`Types::shared`](super::Types::shared) gives the type of the
    /// object.
    Shared(Shared),
    Weak(Shared),
    // concurrency #keeping-a-changing-set-of-tasks
    TaskGroup,
    /// A raw memory address with no ownership tracking, `Pointer<T>`.
    /// [`Types::pointee`](super::Types::pointee) gives the target type.
    // low-level #raw-pointers
    Pointer(Pointer),
    /// A lock-free atomic value stored inline, `Atomic<T>`.
    /// [`Types::atomic_inner`](super::Types::atomic_inner) gives its inner type.
    // low-level #atomics
    Atomic(Atomic),
    /// A bump allocator over a heap or caller-provided buffer, `Arena`.
    Arena,
    Null,
    Void,
    Error,
    /// The type of a whole-number literal until the code around it decides
    /// between `number` and an integer type. No [`Types`](super::Types)
    /// holds one.
    Undecided(Undecided),
}

impl Type {
    pub(super) fn described(self) -> &'static str {
        match self {
            Self::Number | Self::Undecided(_) => "a `number`",
            Self::F32 => "an `f32`",
            Self::Integer(integer) => integer.described(),
            Self::Boolean => "a `boolean`",
            Self::String => "a `string`",
            Self::StringPos => "a `StringPos`",
            Self::Object(_) => "an object",
            Self::Optional(_) => "a value that may be `null`",
            Self::Array(_) => "an array",
            Self::FixedArray(_) => "a fixed-size array",
            Self::View(_, ViewKind::Reads) => "a view",
            Self::View(_, ViewKind::Writes) => "a `mut` view",
            Self::View(_, ViewKind::Picks) => "a lazy view",
            Self::StringSet(_) => "one of a set of strings",
            Self::Union(_) => "a value of one of several types",
            Self::Enum(_) => "a member of an `enum`",
            Self::Function(_) => "a function",
            Self::Promise(_) => "a promise",
            Self::Channel(_) => "a channel",
            Self::Shared(_) => "a shared object",
            Self::Weak(_) => "a weak handle",
            Self::TaskGroup => "a `TaskGroup`",
            Self::Pointer(_) => "a pointer",
            Self::Atomic(_) => "an `Atomic`",
            Self::Arena => "an `Arena`",
            Self::Null => "`null`",
            Self::Void => "nothing",
            Self::Error => "unknown",
        }
    }

    pub(super) fn is_number(self) -> bool {
        matches!(
            self,
            Self::Number | Self::F32 | Self::Integer(_) | Self::Undecided(_) | Self::Error
        )
    }
}

/// What a view does with the elements of its array.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewKind {
    Reads,
    Writes,
    /// It reads the ones a function picks, when it is gone through: the
    /// lazy view that `filter` gives. Which function is known where the
    /// view is made, and is no part of the value.
    Picks,
}

/// An object type, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Object(u32);

impl Object {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }

    pub fn index_raw(self) -> u32 {
        self.0
    }
}

/// An enum, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Enum(u32);

impl Enum {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// An array type, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Array(u32);

impl Array {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A fixed-size array type, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FixedArray(u32);

impl FixedArray {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// An optional type, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Optional(u32);

impl Optional {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A function type, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Callable(u32);

impl Callable {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A channel type, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Channel(u32);

impl Channel {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A type of shared object, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shared(u32);

impl Shared {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A promise type, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Promise(u32);

impl Promise {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A type that is a fixed set of strings, as the checker's table of them
/// knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StringSet(u32);

impl StringSet {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A pointer type, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pointer(u32);

impl Pointer {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// A union type, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Union(u32);

impl Union {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

/// An integer type with a size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Integer {
    I8,
    I16,
    I32,
    I64,
    Isize,
    U8,
    U16,
    U32,
    U64,
    Usize,
}

impl Integer {
    pub(super) fn named(name: &str) -> Option<Self> {
        Some(match name {
            "i8" => Self::I8,
            "i16" => Self::I16,
            "i32" => Self::I32,
            "i64" => Self::I64,
            "isize" => Self::Isize,
            "u8" => Self::U8,
            "u16" => Self::U16,
            "u32" => Self::U32,
            "u64" => Self::U64,
            "usize" => Self::Usize,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::Isize => "isize",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::Usize => "usize",
        }
    }

    /// The type as a message names it: "an `i8`".
    pub fn described(self) -> &'static str {
        match self {
            Self::I8 => "an `i8`",
            Self::I16 => "an `i16`",
            Self::I32 => "an `i32`",
            Self::I64 => "an `i64`",
            Self::Isize => "an `isize`",
            Self::U8 => "a `u8`",
            Self::U16 => "a `u16`",
            Self::U32 => "a `u32`",
            Self::U64 => "a `u64`",
            Self::Usize => "a `usize`",
        }
    }

    pub fn bits(self) -> u32 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 => 16,
            Self::I32 | Self::U32 => 32,
            Self::I64 | Self::U64 | Self::Isize | Self::Usize => 64,
        }
    }

    pub fn is_signed(self) -> bool {
        matches!(
            self,
            Self::I8 | Self::I16 | Self::I32 | Self::I64 | Self::Isize
        )
    }

    /// The smallest value the type holds.
    pub fn min(self) -> i128 {
        if self.is_signed() {
            -(1 << (self.bits() - 1))
        } else {
            0
        }
    }

    /// The largest value the type holds.
    pub fn max(self) -> i128 {
        if self.is_signed() {
            (1 << (self.bits() - 1)) - 1
        } else {
            (1 << self.bits()) - 1
        }
    }

    // types #numbers
    pub(super) fn widens_to(self, wider: Integer) -> bool {
        self.is_signed() == wider.is_signed() && self.bits() < wider.bits()
    }
}

/// An inline atomic type, as the checker's table of them knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Atomic(u32);

impl Atomic {
    pub(super) fn new(index: usize) -> Self {
        Self(index as u32)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}
