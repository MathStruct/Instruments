//! Generic access to a safetensors file: typed, shape-checked arrays and the header as a table.

use std::collections::BTreeMap;

use safetensors::{Dtype, SafeTensors};
use serde::Deserialize;

use crate::{Error, Result, invalid};

/// An owned, row-major array with its shape (the Julia shape, see the crate docs).
#[derive(Debug, Clone, PartialEq)]
pub struct Array<T> {
    shape: Vec<usize>,
    data: Vec<T>,
}

impl<T: Copy> Array<T> {
    /// The shape, outermost axis first.
    pub fn shape(&self) -> &[usize] {
        &self.shape
    }

    /// All elements, row-major (last axis fastest).
    pub fn data(&self) -> &[T] {
        &self.data
    }

    /// The flat row-major offset of `index`. Panics if `index` has the wrong rank or is out of
    /// bounds.
    pub fn offset(&self, index: &[usize]) -> usize {
        assert_eq!(index.len(), self.shape.len(), "index rank");
        index.iter().zip(&self.shape).fold(0, |acc, (&i, &n)| {
            assert!(
                i < n,
                "index {index:?} out of bounds for shape {:?}",
                self.shape
            );
            acc * n + i
        })
    }

    /// The element at `index` (0-based). Panics if out of bounds.
    pub fn at(&self, index: &[usize]) -> T {
        self.data[self.offset(index)]
    }

    /// The contiguous elements at a prefix of the axes, e.g. all partials of one string.
    pub fn row(&self, prefix: &[usize]) -> &[T] {
        assert!(
            prefix.len() < self.shape.len(),
            "prefix must leave at least one axis"
        );
        let inner: usize = self.shape[prefix.len()..].iter().product();
        let mut full = prefix.to_vec();
        full.resize(self.shape.len(), 0);
        let start = if inner == 0 { 0 } else { self.offset(&full) };
        &self.data[start..start + inner]
    }
}

/// An element type that can be read from a safetensors file.
pub trait Element: Copy + Sized {
    /// Its safetensors dtype.
    const DTYPE: Dtype;
    /// Decodes one little-endian element.
    fn from_le(bytes: &[u8]) -> Self;
}

macro_rules! element {
    ($t:ty, $d:ident) => {
        impl Element for $t {
            const DTYPE: Dtype = Dtype::$d;
            fn from_le(bytes: &[u8]) -> Self {
                <$t>::from_le_bytes(bytes.try_into().expect("element size"))
            }
        }
    };
}
element!(f32, F32);
element!(f64, F64);
element!(u8, U8);
element!(u16, U16);
element!(u32, U32);
element!(i32, I32);

/// One entry of a manifest's generated `[tensors]` table, and of a file header.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TensorEntry {
    /// safetensors dtype name, e.g. `"F32"`.
    pub dtype: String,
    /// The Julia shape.
    pub shape: Vec<usize>,
}

/// A parsed safetensors file.
pub struct TensorFile<'a> {
    file: &'static str,
    st: SafeTensors<'a>,
}

impl<'a> TensorFile<'a> {
    /// Parses a safetensors buffer, retaining the file name for errors.
    pub fn parse(file: &'static str, bytes: &'a [u8]) -> Result<Self> {
        let st = SafeTensors::deserialize(bytes)
            .map_err(|source| Error::SafeTensors { file, source })?;
        Ok(Self { file, st })
    }

    /// Every tensor's dtype and shape, by name.
    pub fn header(&self) -> BTreeMap<String, TensorEntry> {
        self.st
            .iter()
            .map(|(name, v)| {
                (
                    name.to_owned(),
                    TensorEntry {
                        dtype: v.dtype().to_string(),
                        shape: v.shape().to_vec(),
                    },
                )
            })
            .collect()
    }

    /// The file holds exactly the tensors of the manifest's `[tensors]` table.
    pub fn check_header(&self, tensors: &BTreeMap<String, TensorEntry>) -> Result<()> {
        if &self.header() != tensors {
            return invalid!(
                "the manifest's [tensors] table does not match {}",
                self.file
            );
        }
        Ok(())
    }

    /// The tensor names in the file.
    pub fn names(&self) -> Vec<&str> {
        self.st.names()
    }

    /// The tensor `name` as `T`, of rank `shape.len()`; `None` entries in `shape` accept any length.
    pub fn take<T: Element>(&self, name: &str, shape: &[Option<usize>]) -> Result<Array<T>> {
        let file = self.file;
        let Ok(view) = self.st.tensor(name) else {
            return invalid!("{file}: missing tensor `{name}`");
        };
        if view.dtype() != T::DTYPE {
            return invalid!(
                "{file}: tensor `{name}` has dtype {}, expected {}",
                view.dtype(),
                T::DTYPE
            );
        }
        let got = view.shape();
        let fits = got.len() == shape.len()
            && got
                .iter()
                .zip(shape)
                .all(|(g, s)| s.is_none_or(|s| s == *g));
        if !fits {
            let want: Vec<String> = shape
                .iter()
                .map(|s| s.map_or("_".into(), |n| n.to_string()))
                .collect();
            return invalid!(
                "{file}: tensor `{name}` has shape {got:?}, expected [{}]",
                want.join(", ")
            );
        }
        let size = std::mem::size_of::<T>();
        let data = view.data().chunks_exact(size).map(T::from_le).collect();
        Ok(Array {
            shape: got.to_vec(),
            data,
        })
    }
}
