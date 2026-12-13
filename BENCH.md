# Benchmarks

This page shows how fast lamelle-zstd decodes the zstd frames of whole-slide images, compared with
libzstd, ruzstd, petunia-zstd and Bun's zstd decoder. The numbers come from one run on dedicated
AWS EC2 machines, on the code of version 0.1.0 before its release. They are the reference that this
page keeps.

The full table, one line per measured cell, is
[bench/results/aws/cells.tsv](bench/results/aws/cells.tsv). The benchmark also runs on GitHub's
runners on every push to `develop` (see [How to run it](#how-to-run-it)). Those machines are
shared and noisier, so their results are never compared with the numbers on this page.

## How we measured

- **Machines:** an AWS EC2 m6a.2xlarge (AMD EPYC 7R13, 8 vCPUs) for x86-64 and an m7g.2xlarge
  (Graviton3, 8 vCPUs) for arm64, on Linux. Nothing else ran on a machine during a run.
  WebAssembly ran under Node.js 24.23.0 on the x86-64 machine.
- **Build:** the release profile (thin LTO), Rust 1.99.0, with the repository's flags
  (`.cargo/config.toml`). WebAssembly is wasm32-wasip1, built with and without simd128.
- **Decoders:** lamelle-zstd, which picks its kernels at run time (assembly and vectors on x86-64
  and aarch64), and the same capped at its portable safe code (`LAMELLE_ZSTD_SIMD=scalar`, which is
  also the code of WebAssembly and of a build without `simd`). libzstd 1.6.0 through the zstd crate
  0.14.5, with a reused context. ruzstd 0.9.1 and petunia-zstd 0.1.2, each at its latest release,
  with a reused decoder. Bun's zstd decoder at commit fdefac45 is a local build, not a crate (Rust
  nightly-2026-11-14, fat LTO, `target-cpu=x86-64-v3` on x86-64), run as an external command. The
  repository's benchmark never builds it.
- **Method:** each frame of a corpus is decoded into a buffer that the caller owns, with all the
  files in memory. The run is pinned to one core whose SMT sibling stays idle. Each measurement
  runs in its own process: two warm-up passes, then 7 timed passes, and the median pass counts. A
  run makes 7 rounds, and each round measures every decoder once, in turn. The result is the
  median of the rounds. The speed is in MB of output per second.
- **Corpora:** the two Zeiss CZI SlidePreview subblocks, a 16-bit gray plane of the first at four
  levels, and 199 tiles of 8-bit RGB as libtiff writes them. [bench/README.md](bench/README.md#corpora)
  lists them, and [bench/corpus-zstd.tsv](bench/corpus-zstd.tsv) gives the SHA-256 of every file.
- **Bytes:** before a decoder is timed, its output is checked against libzstd's. Every decoder,
  Bun's and every WebAssembly build included, gives the same bytes on every frame.

## Results

MB of output per second, higher is better. In brackets: the speed against libzstd on the same
machine.

### x86-64 (AMD EPYC 7R13)

| Corpus | lamelle-zstd | lamelle-zstd, portable | libzstd (crate) | ruzstd | petunia-zstd | Bun (local build, not a crate) | lamelle-zstd ÷ Bun |
|---|---:|---:|---:|---:|---:|---:|---:|
| czi-zstd0 | 1434 (x1.39) | 760 (x0.74) | 1031 (x1.00) | 282 (x0.27) | 938 (x0.91) | 1436 (x1.39) | x1.00 |
| czi-zstd1 | 2374 (x1.15) | 1191 (x0.57) | 2073 (x1.00) | 365 (x0.18) | 1863 (x0.90) | 2391 (x1.15) | x0.99 |
| gray16-l01 | 1572 (x1.29) | 737 (x0.60) | 1220 (x1.00) | 232 (x0.19) | 1097 (x0.90) | 1582 (x1.30) | x0.99 |
| gray16-l03 | 1296 (x1.36) | 664 (x0.70) | 952 (x1.00) | 267 (x0.28) | 865 (x0.91) | 1302 (x1.37) | x0.99 |
| gray16-l03-checksum | 1203 (x1.35) | 637 (x0.72) | 890 (x1.00) | 267 (x0.30) | 863 (x0.97) | 1209 (x1.36) | x1.00 |
| gray16-l09 | 1356 (x1.35) | 690 (x0.69) | 1005 (x1.00) | 256 (x0.26) | 911 (x0.91) | 1364 (x1.36) | x0.99 |
| gray16-l19 | 1474 (x1.39) | 713 (x0.67) | 1063 (x1.00) | 264 (x0.25) | 952 (x0.90) | 1477 (x1.39) | x1.00 |
| tiff-l3 | 1406 (x1.35) | 696 (x0.67) | 1042 (x1.00) | 246 (x0.24) | 956 (x0.92) | 1406 (x1.35) | x1.00 |
| tiff-l9 | 1435 (x1.38) | 714 (x0.69) | 1041 (x1.00) | 254 (x0.24) | 952 (x0.92) | 1445 (x1.39) | x0.99 |
| tiff-l3-checksum | 1350 (x1.35) | 677 (x0.68) | 998 (x1.00) | 251 (x0.25) | 983 (x0.98) | 1365 (x1.37) | x0.99 |

### arm64 (Graviton3)

| Corpus | lamelle-zstd | lamelle-zstd, portable | libzstd (crate) | ruzstd | petunia-zstd | Bun (local build, not a crate) | lamelle-zstd ÷ Bun |
|---|---:|---:|---:|---:|---:|---:|---:|
| czi-zstd0 | 1154 (x1.30) | 597 (x0.67) | 890 (x1.00) | 226 (x0.25) | 699 (x0.79) | 1159 (x1.30) | x1.00 |
| czi-zstd1 | 2092 (x1.08) | 1146 (x0.59) | 1945 (x1.00) | 300 (x0.15) | 1490 (x0.77) | 1832 (x0.94) | x1.14 |
| gray16-l01 | 1359 (x1.25) | 696 (x0.64) | 1086 (x1.00) | 209 (x0.19) | 904 (x0.83) | 1358 (x1.25) | x1.00 |
| gray16-l03 | 1176 (x1.36) | 592 (x0.68) | 865 (x1.00) | 247 (x0.28) | 746 (x0.86) | 1176 (x1.36) | x1.00 |
| gray16-l03-checksum | 1077 (x1.30) | 570 (x0.69) | 831 (x1.00) | 247 (x0.30) | 743 (x0.90) | 1076 (x1.29) | x1.00 |
| gray16-l09 | 1222 (x1.35) | 618 (x0.68) | 906 (x1.00) | 238 (x0.26) | 780 (x0.86) | 1226 (x1.35) | x1.00 |
| gray16-l19 | 1248 (x1.32) | 636 (x0.67) | 948 (x1.00) | 229 (x0.24) | 801 (x0.84) | 1232 (x1.30) | x1.01 |
| tiff-l3 | 1199 (x1.27) | 630 (x0.67) | 947 (x1.00) | 212 (x0.22) | 790 (x0.83) | 1187 (x1.25) | x1.01 |
| tiff-l9 | 1232 (x1.29) | 645 (x0.67) | 958 (x1.00) | 223 (x0.23) | 802 (x0.84) | 1234 (x1.29) | x1.00 |
| tiff-l3-checksum | 1125 (x1.22) | 615 (x0.67) | 920 (x1.00) | 215 (x0.23) | 809 (x0.88) | 1113 (x1.21) | x1.01 |

On czi-zstd1, a frame of mostly Huffman-coded literals, lamelle-zstd builds its table of literal
pairs from fewer symbols on aarch64 than on x86-64; Bun's decoder does not, and runs at x0.94 of
libzstd there.

### WebAssembly (Node.js 24 on the x86-64 machine)

Time to decode the whole corpus in milliseconds, lower is better, median of 7 rounds. libzstd does
not run here. lamelle-zstd runs its portable safe code on WebAssembly (its kernels are x86-64 and
aarch64 only). The last column is petunia-zstd's time over ours: above x1.00 we are faster.

With simd128:

| Corpus | lamelle-zstd | ruzstd | petunia-zstd | petunia-zstd ÷ lamelle-zstd |
|---|---:|---:|---:|---:|
| czi-zstd0 | 7.47 | 25.34 | 7.47 | x1.00 |
| czi-zstd1 | 3.97 | 17.37 | 4.19 | x1.06 |
| gray16-l01 | 2.18 | 9.49 | 2.33 | x1.07 |
| gray16-l03 | 2.71 | 8.42 | 2.74 | x1.01 |
| gray16-l03-checksum | 2.83 | 8.43 | 2.73 | x0.96 |
| gray16-l09 | 2.59 | 8.81 | 2.61 | x1.01 |
| gray16-l19 | 2.47 | 9.1 | 2.57 | x1.04 |
| tiff-l3 | 130.3 | 460.1 | 132.5 | x1.02 |
| tiff-l9 | 128.9 | 447.4 | 129.5 | x1.00 |
| tiff-l3-checksum | 32.96 | 111.9 | 31.9 | x0.97 |

Without simd128:

| Corpus | lamelle-zstd | ruzstd | petunia-zstd | petunia-zstd ÷ lamelle-zstd |
|---|---:|---:|---:|---:|
| czi-zstd0 | 7.55 | 25.18 | 7.58 | x1.00 |
| czi-zstd1 | 4.06 | 17.16 | 4.28 | x1.05 |
| gray16-l01 | 2.24 | 9.32 | 2.38 | x1.06 |
| gray16-l03 | 2.75 | 8.24 | 2.79 | x1.01 |
| gray16-l03-checksum | 2.88 | 8.27 | 2.79 | x0.97 |
| gray16-l09 | 2.64 | 8.65 | 2.66 | x1.01 |
| gray16-l19 | 2.52 | 8.98 | 2.62 | x1.04 |
| tiff-l3 | 134.8 | 454.1 | 131.5 | x0.98 |
| tiff-l9 | 131.9 | 441.2 | 129.8 | x0.98 |
| tiff-l3-checksum | 33.61 | 110.5 | 31.95 | x0.95 |

We are ahead of or level with petunia-zstd (within 1%) on every corpus except the two checksum
corpora, where we are 3% to 5% behind. That is not a like-for-like comparison: **petunia-zstd 0.1.2 does not
verify the zstd content checksum, and lamelle-zstd does** (xxHash64, on by default; the two
corpora are `gray16-l03-checksum` and `tiff-l3-checksum`). On the same two
corpora natively, with verification off, lamelle-zstd would run about 6% faster (x1.50 petunia-zstd
on x86-64, x1.52 to x1.57 on arm64); we keep verification on, and the benchmark has no decoder that
turns it off.

On the portable build without simd128, `tiff-l3` (x0.98) and `tiff-l9` (x0.98) are also a little
behind.

## How to run it

`make pull-corpus` downloads the corpora (it needs read access to the bucket, `R2_BUCKET` and the
`AWS_*` variables). `make bench` then runs the native benchmark and `make bench-wasm` the
WebAssembly one. [bench/README.md](bench/README.md) explains the options. On GitHub,
`.github/workflows/bench.yml` runs both on every push to `develop` and on every release, and
publishes the results on the [benchmark site](https://azavalon.github.io/lamelle-zstd/).
