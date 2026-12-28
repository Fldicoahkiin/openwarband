//! Numbers from a file that may be damaged.

use crate::{Error, Result, Source};
use glam::{Quat, Vec2, Vec3, Vec4};

/// Reads little-endian values one after the other.
pub struct Bytes<'a> {
    format: &'static str,
    source: &'a Source<'a>,
    data: &'a [u8],
    at: usize,
}

macro_rules! numbers {
    ($($name:ident)*) => {$(
        #[allow(dead_code, reason = "each format uses some of them")]
        pub fn $name(&mut self) -> Result<$name> {
            Ok($name::from_le_bytes(self.array()?))
        }
    )*};
}

impl<'a> Bytes<'a> {
    pub fn new(format: &'static str, source: &'a Source<'a>) -> Self {
        Self { format, source, data: source.bytes, at: 0 }
    }

    pub fn damaged(&self, what: impl Into<String>) -> Error {
        Error::Damaged { format: self.format, what: what.into(), at: Some(self.at) }
    }

    pub fn left(&self) -> usize {
        self.data.len() - self.at
    }

    pub fn take(&mut self, length: usize) -> Result<&'a [u8]> {
        if length > self.left() {
            return Err(self.damaged(format!(
                "the file ends too early: {length} bytes are missing or a number before is wrong"
            )));
        }
        self.at += length;
        Ok(&self.data[self.at - length..self.at])
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    numbers! { u8 i8 u16 i16 u32 i32 f32 }

    /// A number of things of type `T` that take at least `each` bytes in the file. It is compared
    /// with what is left of the file, and their memory is taken from what the model may use.
    pub fn count<T>(&mut self, each: usize, what: &str) -> Result<usize> {
        let at = self.at;
        let count = self.u32()? as usize;
        if count.checked_mul(each).is_none_or(|bytes| bytes > self.left()) {
            self.at = at;
            return Err(
                self.damaged(format!("there cannot be {count} {what} in the rest of the file"))
            );
        }
        self.source.spend_on::<T>(count, 0, what)?;
        Ok(count)
    }

    pub fn vec2(&mut self) -> Result<Vec2> {
        Ok(Vec2::new(self.f32()?, self.f32()?))
    }

    pub fn vec3(&mut self) -> Result<Vec3> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }

    pub fn vec4(&mut self) -> Result<Vec4> {
        Ok(Vec4::new(self.f32()?, self.f32()?, self.f32()?, self.f32()?))
    }

    pub fn quat(&mut self) -> Result<Quat> {
        Ok(Quat::from_vec4(self.vec4()?))
    }
}
