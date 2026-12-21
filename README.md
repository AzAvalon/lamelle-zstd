# lamelle-zstd

[![CI](https://github.com/AzAvalon/lamelle-zstd/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/AzAvalon/lamelle-zstd/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

lamelle-zstd is a zstd decoder written in Rust. It gives the same bytes as libzstd. It is made for
the tiles of whole-slide images, as [lamelle](https://github.com/AzAvalon/lamelle) reads them:
it decodes into a buffer that you own, keeps its tables from one tile to the next, and allocates
nothing for the window that a frame declares. What it keeps is bounded: `Limits::max_retained`
(64 MiB by default) is the most it holds after a call, a call that leaves more or fails frees it,
`Decoder::shrink` frees it on demand and `Decoder::retained_bytes` tells what is held.

```rust
use lamelle_zstd::{Decoder, frame_content_size};

// a frame of the 5 bytes "hello", as `zstd` writes it
let tile = [
    0x28, 0xb5, 0x2f, 0xfd, 0x24, 0x05, 0x29, 0x00, 0x00, 0x68, 0x65, 0x6c, 0x6c, 0x6f, 0xa3, 0x6d, 0x9f, 0x88,
];
assert_eq!(frame_content_size(&tile)?, Some(5));
let mut decoder = Decoder::new();
let mut pixels = vec![0; 5];
assert_eq!(decoder.decode_into(&tile, &mut pixels)?, 5);
assert_eq!(pixels, b"hello");
# Ok::<(), lamelle_zstd::Error>(())
```

## What it reads

`decode_into` decodes one or more frames and skips skippable frames. Content that does not fit in
the buffer is an error. The buffer is the window: a frame that declares a window of 4 MiB and no
size, as libtiff writes them for tiles of 192 KiB, takes no more memory than one of the tile's
size. Checksums are verified where frames have them, and `DecodeOptions` turns that off. Frames
that need a dictionary are refused.

- `decode_prefix_into` decodes the start of the content, up to the end of the buffer, for streams
  cut at a known size. The block that the buffer ends in is decoded behind a copy of what its frame
  wrote before it (at most the buffer's size), and `Limits::max_window_log` refuses larger windows
  first.
- `decode_to_vec` returns a vector of at most a given size. With untrusted input, that size is the
  bound against a decompression bomb.

## Features

| Feature | What it adds |
|---|---|
| `simd` (default) | The kernels of Bun's decoder: assembly for x86-64 with BMI2 and AVX2 (chosen at run time) and for aarch64, and Rust on raw pointers. `LAMELLE_ZSTD_SIMD=scalar` caps them. With the zeroed allocation of `decode_to_vec` that may fail (`src/zeroed.rs`), this is the only code with `unsafe`: without the feature, the crate forbids `unsafe` and gives the same bytes, more slowly. Other targets (32-bit, WebAssembly) take the safe code. |
| `fuzzing` | The entry points of the fuzz targets. They are not part of the API. |

## Speed

On AWS x86-64 and Graviton3 machines, lamelle-zstd decodes slide tiles 1.1 to 1.4 times as fast as
libzstd. [BENCH.md](https://github.com/AzAvalon/lamelle-zstd/blob/develop/BENCH.md) gives the
numbers and how they were measured.

## Support

lamelle-zstd needs Rust 1.99 or later (edition 2024). CI tests it on Linux (x86-64 and aarch64)
and macOS (Apple silicon), on 32-bit x86, and on WebAssembly (`wasm32-wasip1`). Report a
vulnerability as [SECURITY.md](https://github.com/AzAvalon/lamelle-zstd/blob/develop/SECURITY.md)
explains, and read [CONTRIBUTING.md](https://github.com/AzAvalon/lamelle-zstd/blob/develop/CONTRIBUTING.md)
to build, test and send changes.

## License

lamelle-zstd is licensed under the MIT license or the Apache License, Version 2.0, at your option.
It derives from Bun's zstd decoder, which derives from zstd 1.5.7, taken under the BSD licence.
[NOTICE.md](https://github.com/AzAvalon/lamelle-zstd/blob/develop/NOTICE.md) gives the origins and
the licences that come with them. Unless you state otherwise, a contribution you submit is
licensed the same way, without any other terms.
