//! A vector of zeros that may fail to allocate: the output of
//! [`Decoder::decode_to_vec`](crate::Decoder::decode_to_vec). The allocator is asked for zeroed
//! memory (`calloc`, whose fresh pages are not written twice), as `vec![0; len]` asks for it,
//! but a refusal is an error where `vec!` aborts. Safe code has no such allocation: with the
//! feature `simd`, this is the one `unsafe` outside the `simd` module; without it, the zeros are
//! written after a reservation that may fail.

use crate::error::{Error, Result};

/// `len` zeros, with a capacity of `len`, or [`Error::MemoryAllocation`] if the allocator
/// refuses them. Nothing is allocated for none.
#[cfg(feature = "simd")]
#[allow(unsafe_code)]
pub(crate) fn try_zeroed_vec(len: usize) -> Result<Vec<u8>> {
    use std::alloc::{Layout, alloc_zeroed};

    if len == 0 {
        return Ok(Vec::new());
    }
    // more than `isize::MAX` bytes: refused, as `try_reserve_exact` refuses them
    let layout = Layout::array::<u8>(len).map_err(|_| Error::MemoryAllocation)?;
    // SAFETY: `layout` is not of size 0 (`len > 0`), what `alloc_zeroed` asks of it.
    let pointer = unsafe { alloc_zeroed(layout) };
    if pointer.is_null() {
        return Err(Error::MemoryAllocation);
    }
    // SAFETY: `pointer` comes from the global allocator, the one `Vec` frees with, for the layout
    // of a `Vec<u8>` of capacity `len` (`len` bytes, aligned to 1); its `len` bytes are zeros, so
    // initialized `u8`s; the length is that capacity.
    Ok(unsafe { Vec::from_raw_parts(pointer, len, len) })
}

/// `len` zeros, with a capacity of `len`, or [`Error::MemoryAllocation`] if the allocator
/// refuses them: written by safe code.
#[cfg(not(feature = "simd"))]
pub(crate) fn try_zeroed_vec(len: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| Error::MemoryAllocation)?;
    out.resize(len, 0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeroed_vectors_hold_their_length_of_zeros() {
        for len in [0, 1, 7, 4096, 1 << 17] {
            let zeros = try_zeroed_vec(len);
            let shape = zeros.as_ref().map(|it| (it.len(), it.capacity()));
            assert_eq!(shape, Ok((len, len)));
            assert!(
                zeros.is_ok_and(|it| it.iter().all(|&byte| byte == 0)),
                "{len}"
            );
        }
        // more than `isize::MAX` bytes: refused before the allocator is asked
        assert_eq!(
            try_zeroed_vec(usize::MAX).map(|it| it.len()),
            Err(Error::MemoryAllocation)
        );
    }
}
