# `bench/`: lamelle-zstd against other zstd decoders

This is a crate of the workspace (`lamelle-zstd-bench`) that is never published. It keeps the
libraries that lamelle-zstd is compared with out of the decoder's dependencies. It holds:

- the benchmark (`lamelle-zstd-bench run`);
- the list of the corpora with their SHA-256 (`corpus-zstd.tsv`);
- the benchmark site and the script that builds it (`pages/` and `ci/`);
- the reference run of [BENCH.md](../BENCH.md), from dedicated machines (`results/`). It is kept
  apart from the results of GitHub's runners: the site never shows it, and the two are never
  compared.

## The decoders

| Id | What |
|---|---|
| `lamelle-zstd` | this repository, with the vector and assembly kernels chosen at run time |
| `lamelle-zstd-scalar` | the same, capped at the portable code (`LAMELLE_ZSTD_SIMD=scalar`) |
| `libzstd` | libzstd (C) through the `zstd` crate, with a reused context (the reference of the bytes) |
| `ruzstd` | ruzstd, with a reused `FrameDecoder` |
| `petunia-zstd` | petunia-zstd (MPL-2.0; a dependency of this crate only), with a reused decoder |

The competitors are at their latest release on crates.io. Bun's zstd decoder is not a crate: it
joins local runs only, as an external command built outside the repository.

Other builds join a run as external commands, with `--external <id>=<command>`. A command takes
`-reps <n> <files>` (`.zst` files) and prints `median_ms=<ms>` after two warm-up passes. With
`-fnv <files>` it prints the FNV-1a 64 of each frame's content, which the run compares with
libzstd's. An external's id is `<lib>` or `<lib>@<variant>` (the row's `lib` and `variant`).
`lamelle-zstd-bench external <decoder>` makes the bench binary itself such a command.

## How it measures

- Every decoder decodes each frame of a corpus into a buffer of the size of its content (the
  largest one, reused), and the decoder is reused from frame to frame.
- All the files of a corpus are in memory. A measurement is a child process: two warm-up passes
  over the corpus, then `--reps` timed passes. The child reports the median pass and its peak
  resident memory.
- A run makes `--rounds` rounds. In each round, every decoder is measured once, in turn. The result
  is the median of the rounds, and every round is kept in `rounds_ms`.
- Before timing, every decoder's bytes are compared with libzstd's, frame by frame, in a poisoned
  buffer. A difference of lamelle-zstd fails the run; the differences of the others are recorded
  (`bytes`).
- `make bench` pins the run to one core (`taskset`).
- The speed is in MB of output per second (`mb_per_s`), and the ratio is `x_vs_libzstd`. A row's
  scenario names the processor family: `zstd x86_64`, `zstd aarch64` or `zstd wasm32`.

Results go to `--out`: `summary.json` (the rows that the site reads) and `results.jsonl`.

## The site

The history page and the page of one commit (`pages/`) show the runs that `ci/pages.py` stores.
Each run keeps what its runners recorded (processor, compiler and flags, rounds and passes) and
the versions of the other decoders from `Cargo.lock`. The pages show these in their section
"Measurement setup", and "not recorded" for a run without them. Both open on x86-64; the address
of a page keeps its filters.

## Pull requests

A pull request carrying the label `bench` runs `make bench-self` (and `make bench-self-wasm`)
instead of the comparison: lamelle-zstd of the pull request against its base (`BASE`, the merge
commit's first parent), no other library, on a few corpora (`BENCH_SELF_CORPORA`). Both builds are
externals of one `run`; each round measures base, pr, pr, base (rows `base-<kernel>`,
`pr-<kernel>`, and `.2` for the second pass), on one runner. `bench/ci/ab.py` reports PR / base per
corpus and kernel and flags a cell only past a noise bound; the `report` job puts it in the job
summary and in one comment on the pull request, replaced on each run. A run by hand takes the
inputs `mode`, `base` and `reps`.

## WebAssembly

`make bench-wasm` builds the bench binary for wasm32-wasip1 twice (with and without simd128) and
runs it under Node.js 24 or newer (`tools/wasi-run.mjs`). Each build is an external decoder of the
native harness: `lamelle-zstd` (variant `simd` or `scalar`), `ruzstd` and `petunia-zstd`, on the
same corpora. Their bytes are checked against libzstd's hashes. The rows have the scenario
`zstd wasm32`, and the results go to `BENCH_WASM_OUT` (default `target/bench-wasm`). On
WebAssembly, lamelle-zstd runs its portable safe code: the assembly kernels are for x86-64 and
aarch64 only.

## Corpora

`corpus-zstd.tsv` lists every frame with its SHA-256, its size and where it comes from. The files
are in lamelle's test-slide bucket under `codecs/zstd/`, and `make pull-corpus` downloads and
checks them. A corpus is a directory of `.zst` files, one frame each.

| Corpus | Frames | From |
|---|---|---|
| `czi-zstd0` | 1 | the SlidePreview subblock of Zeiss-5-SlidePreview-Zstd0.czi (OpenSlide's test data): 4.6 MB of 16-bit BGR, as the slide stores it |
| `czi-zstd1` | 1 | the same of Zeiss-5-SlidePreview-Zstd1-HiLo.czi (bytes split into high and low planes before zstd) |
| `gray16-l01`, `-l03`, `-l09`, `-l19` | 1 | channel 0 of `czi-zstd0` (1.5 MB of 16-bit gray), compressed by libzstd 1.6.0 at levels 1, 3, 9 and 19 (one shot: the content size is in the header) |
| `gray16-l03-checksum` | 1 | the same at level 3, with a checksum |
| `tiff-l3`, `tiff-l9` | 199 | 8-bit RGB tiles with tissue, decoded from JPEG tiles of public test slides (Aperio, Hamamatsu, Ventana and Philips) and compressed per tile as libtiff's ZSTD codec writes them: streamed, so with no content size, no checksum and the level's default window; levels 3 and 9 |
| `tiff-l3-checksum` | 50 | every fourth of those tiles, level 3, with a checksum |

## `make` targets

| Target | What |
|---|---|
| `make pull-corpus` | downloads the corpora to `CORPUS_DIR` (default `.corpus`) and checks them; needs `R2_BUCKET` and the `AWS_*` variables |
| `make bench` | the run (`BENCH_CORPORA`) on core `BENCH_CPU`, results in `BENCH_OUT` (default `target/bench`) |
| `make bench-wasm` | the WebAssembly run under Node.js 24, results in `BENCH_WASM_OUT` |
| `make bench-site` | the site of `BENCH_OUT` alone, in `target/site` |
| `make bench-preview` | serves `target/site` on `PORT` (default 18767) |

`.github/workflows/bench.yml` runs `make bench` on GitHub's Arm and x86-64 runners and
`make bench-wasm` on the x86-64 runner, then publishes the three on the
[benchmark site](https://azavalon.github.io/lamelle-zstd/).
