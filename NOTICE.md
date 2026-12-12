# Notice

This file records where the code of lamelle-zstd comes from, and the licences that come with it.

## Origin

lamelle-zstd starts from the zstd decoder of Bun:

- Origin: [oven-sh/bun](https://github.com/oven-sh/bun), directories `src/zstd/decoder` and
  `src/highway/unzstd` (the decoder's kernels), at commit
  `fdefac45188dcaa74f733f3a967f08578d000f5d` (2026-12-10).
- Licence of Bun: MIT. Bun's `LICENSE.md` at that commit is kept unchanged in
  [licenses/bun-LICENSE-fdefac45.md](licenses/bun-LICENSE-fdefac45.md). The MIT licence text is
  in [licenses/bun-MIT.txt](licenses/bun-MIT.txt).
- Bun's decoder derives from zstd 1.5.7 ([facebook/zstd](https://github.com/facebook/zstd)),
  which is dual-licensed under the BSD licence and the GPLv2. lamelle-zstd takes it under the BSD
  licence: [licenses/zstd-BSD.txt](licenses/zstd-BSD.txt). No zstd code is linked. The tests and
  the fuzz targets use libzstd (the `zstd` crate) as the reference.

## Changes from Bun's decoder

- It builds on stable Rust. Bun's unstable features are replaced: `hint_prefetch` by
  `_mm_prefetch` on x86-64 and `prfm` (stable `asm!`) on aarch64; `fn_align` (64-byte alignment
  of the functions that run the kernels) is dropped; `cold_path`, `cfg_select!` and
  `select_unpredictable` are stable; `Box::try_new_uninit` (`allocator_ext`) is `Box::new`;
  `const_trait_impl` and `maybe_uninit_fill` are no longer needed.
- Only whole inputs into a slice: the streaming decoder, the outputs that grow and the
  dictionaries are removed. The encoder is not imported.
- The tables of the kernels are initialized, and the code that builds them is safe. All `unsafe`
  is in the `simd` module, one operation per block.
- Safe code of its own decodes Huffman streams and sequences (instruction set `scalar`, and builds
  without the feature `simd`): it is the reference that the kernels are tested against.
- A block that does not fit leaves the decoder as it was, and a prefix of the content can be
  decoded (`decode_prefix_into`).
