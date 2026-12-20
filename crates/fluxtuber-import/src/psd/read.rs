//! Reading big-endian numbers and byte runs from a PSD file without running past its end.

use crate::error::ImportError;
use crate::layered::bad;

/// A position in a byte slice; every read checks that the bytes are there.
pub(super) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// The next `n` bytes.
    pub(super) fn take(&mut self, n: usize) -> Result<&'a [u8], ImportError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| bad("the PSD file ends early"))?;
        let bytes = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| bad("the PSD file ends early"))?;
        self.pos = end;
        Ok(bytes)
    }

    /// The next `n` bytes as a reader of their own.
    pub(super) fn sub(&mut self, n: usize) -> Result<Reader<'a>, ImportError> {
        Ok(Reader::new(self.take(n)?))
    }

    /// Bytes not read yet.
    pub(super) fn left(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], ImportError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    pub(super) fn u8(&mut self) -> Result<u8, ImportError> {
        Ok(self.array::<1>()?[0])
    }

    pub(super) fn u16(&mut self) -> Result<u16, ImportError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    pub(super) fn i16(&mut self) -> Result<i16, ImportError> {
        Ok(i16::from_be_bytes(self.array()?))
    }

    pub(super) fn u32(&mut self) -> Result<u32, ImportError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    pub(super) fn i32(&mut self) -> Result<i32, ImportError> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    pub(super) fn four(&mut self) -> Result<[u8; 4], ImportError> {
        self.array()
    }
}

/// PackBits, as PSD compresses one row: a count byte, then either that many plus one literal
/// bytes or one byte repeated. `width` is how many bytes the row must give.
pub(super) fn packbits(row: &[u8], width: usize, out: &mut Vec<u8>) -> Result<(), ImportError> {
    let broken = || bad("a PSD layer row is damaged");
    let start = out.len();
    let mut i = 0;
    while i < row.len() && out.len() - start < width {
        let n = i8::from_be_bytes([row[i]]);
        i += 1;
        if n >= 0 {
            let run = usize::from(n.unsigned_abs()) + 1;
            out.extend_from_slice(row.get(i..i + run).ok_or_else(broken)?);
            i += run;
        } else if n != i8::MIN {
            let byte = *row.get(i).ok_or_else(broken)?;
            i += 1;
            let run = usize::from(n.unsigned_abs()) + 1;
            out.extend(std::iter::repeat_n(byte, run));
        }
    }
    if out.len() - start != width {
        return Err(broken());
    }
    Ok(())
}
