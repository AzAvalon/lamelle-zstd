# Every task of lamelle-zstd, the same on a laptop and in CI: each CI job runs one or more of
# these targets. CONTRIBUTING.md lists the tools they need.

SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c

# The pinned nightly of the CI image (cargo-fuzz), else the latest
NIGHTLY ?= $(or $(RUST_NIGHTLY),nightly)

.PHONY: fmt lint lint-bench rules hack check-targets audit pre-commit test test-isa test-wasm test-baseline-cpu test-32bit fuzz-build fuzz asan msan miri coverage pull-corpus check-corpus bench bench-wasm bench-site bench-pages bench-preview bench-self bench-self-wasm bench-report

## Formats the code (`make lint` checks it).
fmt:
	cargo fmt --all

## rustfmt, clippy on every feature set, rustdoc.
lint:
	cargo fmt --all --check
	cargo clippy -p lamelle-zstd --all-targets --all-features -- -D warnings
	cargo clippy -p lamelle-zstd --all-targets --no-default-features -- -D warnings
	RUSTDOCFLAGS="-D warnings" cargo doc -p lamelle-zstd --no-deps --all-features

## clippy on the bench crate (bench/).
lint-bench:
	cargo clippy -p lamelle-zstd-bench --all-targets --all-features -- -D warnings

## The scripts of the bench site and of the pull request report, and their tests (no build).
rules:
	cd bench/ci && python3 -m unittest -q test_pages test_ab

## Every Cargo feature builds alone.
hack:
	cargo hack check -p lamelle-zstd --each-feature --no-dev-deps

## The other targets build: WebAssembly (the portable code) with SIMD (and relaxed-simd) and without, Linux and Apple
## arm64.
check-targets:
	rustup target add wasm32-unknown-unknown aarch64-unknown-linux-gnu aarch64-apple-darwin
	cargo clippy -p lamelle-zstd --all-features --target wasm32-unknown-unknown -- -D warnings
	RUSTFLAGS="-C target-feature=+simd128,+relaxed-simd" cargo clippy -p lamelle-zstd --all-features --target wasm32-unknown-unknown -- -D warnings
	RUSTFLAGS="-C target-feature=-simd128" cargo check -p lamelle-zstd --all-features --target wasm32-unknown-unknown
	cargo clippy -p lamelle-zstd --all-features --target aarch64-unknown-linux-gnu -- -D warnings
	cargo clippy -p lamelle-zstd --all-features --target aarch64-apple-darwin -- -D warnings

## cargo-deny (deny.toml): advisories (RustSec), licences, duplicate crates and sources of the
## workspace; the RustSec advisories of fuzz/Cargo.lock (the fuzz targets, not distributed).
audit:
	cargo deny --workspace check
	cargo deny --manifest-path fuzz/Cargo.toml check advisories

## The commit hooks on the whole tree (.pre-commit-config.yaml).
pre-commit:
	CI=1 uvx prek@0.5.12 run --all-files --show-diff-on-failure

## Unit and integration tests (every feature, then without the vector kernels: no unsafe code),
## then the doc tests.
test:
	cargo nextest run -p lamelle-zstd --all-features --no-fail-fast
	cargo nextest run -p lamelle-zstd --no-default-features --no-fail-fast
	cargo test -p lamelle-zstd --doc --all-features

## The tests with the vector kernels capped at each instruction set below the processor's best
## (LAMELLE_ZSTD_SIMD): on x86-64, scalar and SSE2 besides AVX2.
ISAS ?= $(if $(filter x86_64,$(shell uname -m)),scalar sse2,scalar)
test-isa:
	for isa in $(ISAS); do LAMELLE_ZSTD_SIMD=$$isa cargo nextest run -p lamelle-zstd --all-features --no-fail-fast; done

## Node.js 24 or newer runs the WebAssembly targets (the only runtime measured and tested).
NODE_CHECK = node -e 'if (+process.versions.node.split(".")[0] < 24) { console.error("Node.js 24 or newer is needed, found " + process.version); process.exit(1) }'

## The tests compiled to WebAssembly (wasm32-wasip1), with SIMD, with SIMD and relaxed-simd, and
## without, run by Node.js 24.
test-wasm:
	$(NODE_CHECK)
	rustup target add wasm32-wasip1
	for simd in +simd128 +simd128,+relaxed-simd -simd128; do \
		CARGO_TARGET_WASM32_WASIP1_RUNNER="node $(CURDIR)/tools/wasi-run.mjs" RUSTFLAGS="-C target-feature=$$simd" \
			cargo test --release -p lamelle-zstd --all-features --target wasm32-wasip1 || exit 1; \
	done

## x86-64 without the repository's x86-64-v3 default (.cargo/config.toml).
test-baseline-cpu:
	RUSTFLAGS="-C target-cpu=x86-64" cargo nextest run -p lamelle-zstd --all-features --no-fail-fast

## The tests on i686 Linux, a 32-bit target (needs gcc-multilib).
test-32bit:
	cargo nextest run -p lamelle-zstd --target i686-unknown-linux-gnu --all-features --no-fail-fast

# The machine's target: cargo-fuzz builds for its own target by default, which is musl when it was
# installed as a static binary (as in the CI image)
HOST := $(shell rustc -vV | sed -n 's/^host: //p')

## Every fuzz target builds (nightly, AddressSanitizer). The seeds and regressions replay in a
## normal test (fuzzing::tests).
fuzz-build:
	cargo +$(NIGHTLY) fuzz build -a --target $(HOST)

## One fuzz target (FUZZ_TARGET: decode or differential) for FUZZ_SECONDS, from the seeds of
## decode (both targets take them) and the corpus of earlier runs (fuzz/corpus/<target>). Failing
## inputs go to fuzz/artifacts/<target>.
FUZZ_SECONDS ?= 60
FUZZ_TARGET ?= decode
FUZZ_SEEDS = decode
fuzz:
	mkdir -p fuzz/corpus/$(FUZZ_TARGET)
	cargo +$(NIGHTLY) fuzz run -a --target $(HOST) $(FUZZ_TARGET) \
		fuzz/corpus/$(FUZZ_TARGET) fuzz/seeds/$(FUZZ_SEEDS) -- \
		-max_total_time=$(FUZZ_SECONDS) -rss_limit_mb=2048 -max_len=65536 -timeout=30

## The tests under AddressSanitizer (nightly): the Rust code and its standard library
## instrumented (-Zbuild-std); --target keeps build scripts uninstrumented. Out-of-bounds loads
## and stores of the vector kernels show here.
asan:
	RUSTFLAGS="-Zsanitizer=address" CARGO_PROFILE_DEV_DEBUG=line-tables-only ASAN_OPTIONS=detect_leaks=1 \
		cargo +$(NIGHTLY) nextest run --profile asan -p lamelle-zstd --all-features --no-fail-fast \
		-Zbuild-std --target $(HOST)

## The same under MemorySanitizer: reads of uninitialised memory. The C code of the tests (libzstd,
## the reference) is instrumented too (clang): what it writes counts as initialised.
MSAN_CFLAGS = -fsanitize=memory -fsanitize-memory-track-origins
msan:
	LAMELLE_TEST_REDUCED=1 RUSTFLAGS="-Zsanitizer=memory -Zsanitizer-memory-track-origins" CARGO_PROFILE_DEV_DEBUG=line-tables-only \
		CC_$(subst -,_,$(HOST))=clang CFLAGS_$(subst -,_,$(HOST))="$(MSAN_CFLAGS)" \
		cargo +$(NIGHTLY) nextest run --profile msan -p lamelle-zstd --all-features --no-fail-fast \
		-Zbuild-std --target $(HOST)

## Miri (nightly) on the unit tests, the vector kernels' included (Miri runs SSE2 and AVX2
## intrinsics, not the assembly): undefined behaviour in the unsafe code. Under Miri the tests take fewer inputs.
miri:
	MIRIFLAGS=-Zmiri-disable-isolation cargo +$(NIGHTLY) miri nextest run --profile miri -p lamelle-zstd --lib \
		--all-features --no-fail-fast

## Coverage of the tests (cargo-llvm-cov), as lcov.info.
coverage:
	cargo llvm-cov clean --workspace
	CARGO_PROFILE_DEV_DEBUG=0 cargo llvm-cov nextest -p lamelle-zstd --all-features --lcov --output-path lcov.info

# The corpora of the benchmark: the prefix codecs/zstd/ of the slide bucket of lamelle (Cloudflare
# R2, read with the AWS CLI and the AWS_* variables), one directory per corpus, each file with its
# SHA-256 in bench/corpus-zstd.tsv.
# the bucket of the corpora (CI: the variable R2_BUCKET)
R2_BUCKET ?=
CORPUS_BUCKET ?= s3://$(R2_BUCKET)/codecs/zstd
CORPUS_DIR ?= $(CURDIR)/target/corpus
BENCH_OUT ?= $(CURDIR)/target/bench
BENCH_WASM_OUT ?= $(CURDIR)/target/bench-wasm
BENCH_ROUNDS ?= 7
BENCH_REPS ?= 5
BENCH_CORPORA ?= czi-zstd0 czi-zstd1 gray16-l01 gray16-l03 gray16-l03-checksum gray16-l09 \
	gray16-l19 tiff-l3 tiff-l9 tiff-l3-checksum
# one core: the second when there is one (the first takes the interrupts)
BENCH_CPU ?= $(shell [ "$$(nproc)" -gt 1 ] && echo 1 || echo 0)

## Downloads the corpora to CORPUS_DIR, then checks them.
pull-corpus:
	test -n "$(R2_BUCKET)" || { echo "R2_BUCKET: the bucket of the corpora" >&2; exit 1; }
	mkdir -p $(CORPUS_DIR)
	aws s3 sync --only-show-errors --size-only $(CORPUS_BUCKET)/ $(CORPUS_DIR)/
	$(MAKE) check-corpus

## Every file of bench/corpus-zstd.tsv is in CORPUS_DIR, with its SHA-256.
check-corpus:
	cd $(CORPUS_DIR) && grep -v '^#' $(CURDIR)/bench/corpus-zstd.tsv | awk -F'\t' '{print $$2 "  " $$1}' \
		| sha256sum --check --quiet

## The benchmark (bench/README.md), one run on core BENCH_CPU: every decoder on each corpus of
## BENCH_CORPORA, into a buffer, bytes checked against libzstd first. Results in BENCH_OUT.
bench:
	cargo build --release --locked -p lamelle-zstd-bench
	taskset -c $(BENCH_CPU) target/release/lamelle-zstd-bench run --rounds $(BENCH_ROUNDS) --reps $(BENCH_REPS) \
		$(foreach c,$(BENCH_CORPORA),--corpus $(c)=$(CORPUS_DIR)/$(c)) \
		--flags "$$(rustc -V), RUSTFLAGS from .cargo/config.toml" --out $(BENCH_OUT)

## The same on WebAssembly (wasm32-wasip1) under Node.js 24 (tools/wasi-run.mjs): lamelle-zstd with
## and without simd128, ruzstd and petunia-zstd. External decoders of the native harness (bytes
## checked against libzstd's hashes), scenario "zstd wasm32". Results in BENCH_WASM_OUT. A side:
## <id>:<wasm>:<decoder>.
WASM_BENCH = target/wasm32-wasip1/release/lamelle-zstd-bench.wasm
WASM_BENCH_SCALAR = target/wasm-scalar/wasm32-wasip1/release/lamelle-zstd-bench.wasm
WASM_DECODERS = lamelle-zstd@simd lamelle-zstd@scalar ruzstd petunia-zstd
WASM_SIDES = lamelle-zstd@simd:$(WASM_BENCH):lamelle-zstd \
	lamelle-zstd@scalar:$(WASM_BENCH_SCALAR):lamelle-zstd \
	ruzstd:$(WASM_BENCH):ruzstd petunia-zstd:$(WASM_BENCH):petunia-zstd
bench-wasm:
	$(NODE_CHECK)
	rustup target add wasm32-wasip1
	cargo build --release --locked -p lamelle-zstd-bench
	RUSTFLAGS="-C target-feature=+simd128" cargo build --release --locked -p lamelle-zstd-bench --target wasm32-wasip1
	RUSTFLAGS="-C target-feature=-simd128" cargo build --release --locked -p lamelle-zstd-bench --target wasm32-wasip1 --target-dir target/wasm-scalar
	mkdir -p $(BENCH_WASM_OUT)/bin
	for side in $(WASM_SIDES); do \
		IFS=: read -r id wasm decoder <<< "$$side"; \
		printf '#!/bin/sh\nexec node --no-warnings %s %s external %s "$$@"\n' \
			$(CURDIR)/tools/wasi-run.mjs $(CURDIR)/$$wasm $$decoder > $(BENCH_WASM_OUT)/bin/$$id; \
		chmod +x $(BENCH_WASM_OUT)/bin/$$id; \
	done
	taskset -c $(BENCH_CPU) target/release/lamelle-zstd-bench run --decoders none \
		--scenario "zstd wasm32" --rounds $(BENCH_ROUNDS) --reps $(BENCH_REPS) \
		$(foreach c,$(BENCH_CORPORA),--corpus $(c)=$(CORPUS_DIR)/$(c)) \
		$(foreach d,$(WASM_DECODERS),--external $(d)=$(BENCH_WASM_OUT)/bin/$(d)) \
		--flags "$$(rustc -V), wasm32-wasip1 (+simd128 / -simd128), Node.js $$(node -v)" --out $(BENCH_WASM_OUT)

## The bench site from BENCH_OUT alone (no history), in target/site, as bench-pages writes it.
bench-site:
	rm -rf target/site-artifacts && mkdir -p target/site-artifacts/extra-0-1-bench-local
	cp $(BENCH_OUT)/summary.json target/site-artifacts/extra-0-1-bench-local/
	python3 -I bench/ci/pages.py --artifacts target/site-artifacts --site "" --out target/site \
		--sha $$(git rev-parse HEAD) --ref develop --event local --run-url local \
		--date "$$(git show -s --format=%cI HEAD)" --message "$$(git show -s --format=%s HEAD)"

## The bench site of a CI run (bench.yml's pages job): the summaries under `artifacts`, added to the
## runs of the live site SITE, in `site`. REF (develop or the release tag) and RUN_URL name the run.
bench-pages:
	python3 -I bench/ci/pages.py --artifacts artifacts --site "$$SITE/" --out site \
		--sha "$$(git rev-parse HEAD)" --ref "$$REF" --event "$$GITHUB_EVENT_NAME" --run-url "$$RUN_URL" \
		--date "$$(git show -s --format=%cI HEAD)" --message "$$(git show -s --format=%s HEAD)"

# A/B (bench/README.md, "Pull requests"): this tree against BASE, the decoder of lamelle alone (no
# other library), both builds as externals of one `run`: each round measures base, pr, pr, base
# (second pass: `.2`) so that the order does not favour a side. A row's variant is
# <side>-<kernel>[.2]; bench/ci/ab.py reports PR / base, flagged only past a noise bound.
BASE ?= HEAD^1
BENCH_SELF_OUT ?= $(CURDIR)/target/bench-self
BENCH_SELF_ROUNDS ?= 5
BENCH_SELF_REPS ?= 3
BENCH_SELF_CORPORA ?= czi-zstd0 gray16-l03 tiff-l3
SELF_RUN = taskset -c $(BENCH_CPU) target/release/lamelle-zstd-bench run --decoders none --rounds $(BENCH_SELF_ROUNDS) \
	--reps $(BENCH_SELF_REPS) $(foreach c,$(BENCH_SELF_CORPORA),--corpus $(c)=$(CORPUS_DIR)/$(c))
# BASE checked out in BENCH_SELF_OUT/base-src (a worktree, removed once built)
SELF_BASE_SRC = rm -rf $(BENCH_SELF_OUT) && mkdir -p $(BENCH_SELF_OUT)/bin && git worktree prune \
	&& git worktree add --detach $(BENCH_SELF_OUT)/base-src $(BASE)
SELF_REPORT = python3 -I bench/ci/ab.py $(BENCH_SELF_OUT) > $(BENCH_SELF_OUT)/ab.md; cat $(BENCH_SELF_OUT)/ab.md

## self: the SIMD and the scalar kernels of this tree against BASE, on core BENCH_CPU, BENCH_SELF_CORPORA.
## Results and ab.md in BENCH_SELF_OUT.
bench-self:
	$(SELF_BASE_SRC)
	cd $(BENCH_SELF_OUT)/base-src && CARGO_TARGET_DIR=$(BENCH_SELF_OUT)/base-target cargo build --release --locked -p lamelle-zstd-bench
	git worktree remove --force $(BENCH_SELF_OUT)/base-src
	cargo build --release --locked -p lamelle-zstd-bench
	args=(); \
	for k in simd scalar; do \
		if [ $$k = scalar ]; then env="LAMELLE_ZSTD_SIMD=scalar"; else env="-u LAMELLE_ZSTD_SIMD"; fi; \
		for p in base: pr: pr:.2 base:.2; do \
			side=$${p%%:*}; id="lamelle-zstd@$$side-$$k$${p#*:}"; bin=$(BENCH_SELF_OUT)/base-target/release/lamelle-zstd-bench; \
			[ $$side = pr ] && bin=$(CURDIR)/target/release/lamelle-zstd-bench; \
			printf '#!/bin/sh\nexec env %s %s external lamelle-zstd "$$@"\n' "$$env" "$$bin" > "$(BENCH_SELF_OUT)/bin/$$id"; \
			chmod +x "$(BENCH_SELF_OUT)/bin/$$id"; args+=(--external "$$id=$(BENCH_SELF_OUT)/bin/$$id"); \
		done; \
	done; \
	$(SELF_RUN) "$${args[@]}" --flags "$$(rustc -V), base $(BASE)" --out $(BENCH_SELF_OUT)
	$(SELF_REPORT)

## The same on WebAssembly: the two builds (simd128, no simd128) of this
## tree and of BASE, under Node.js 24. Results and ab.md in BENCH_SELF_OUT.
bench-self-wasm:
	$(NODE_CHECK)
	rustup target add wasm32-wasip1
	$(SELF_BASE_SRC)
	cargo build --release --locked -p lamelle-zstd-bench
	for k in simd:+simd128 scalar:-simd128; do \
		(cd $(BENCH_SELF_OUT)/base-src && RUSTFLAGS="-C target-feature=$${k#*:}" CARGO_TARGET_DIR=$(BENCH_SELF_OUT)/base-wasm-$${k%%:*} \
			cargo build --release --locked -p lamelle-zstd-bench --target wasm32-wasip1); \
		RUSTFLAGS="-C target-feature=$${k#*:}" cargo build --release --locked -p lamelle-zstd-bench --target wasm32-wasip1 \
			--target-dir $(BENCH_SELF_OUT)/pr-wasm-$${k%%:*}; \
	done
	git worktree remove --force $(BENCH_SELF_OUT)/base-src
	args=(); \
	for k in simd scalar; do \
		for p in base: pr: pr:.2 base:.2; do \
			side=$${p%%:*}; id="lamelle-zstd@$$side-$$k$${p#*:}"; \
			printf '#!/bin/sh\nexec node --no-warnings %s %s external lamelle-zstd "$$@"\n' $(CURDIR)/tools/wasi-run.mjs \
				"$(BENCH_SELF_OUT)/$$side-wasm-$$k/wasm32-wasip1/release/lamelle-zstd-bench.wasm" > "$(BENCH_SELF_OUT)/bin/$$id"; \
			chmod +x "$(BENCH_SELF_OUT)/bin/$$id"; args+=(--external "$$id=$(BENCH_SELF_OUT)/bin/$$id"); \
		done; \
	done; \
	$(SELF_RUN) --scenario "zstd wasm32" "$${args[@]}" \
		--flags "$$(rustc -V), wasm32-wasip1, Node.js $$(node -v), base $(BASE)" --out $(BENCH_SELF_OUT)
	$(SELF_REPORT)

## The comment of a pull request (bench.yml's report job): the self runs under `artifacts`, in
## ab.md. SHA and RUN_URL name the commit and the run.
bench-report:
	python3 -I bench/ci/ab.py artifacts --expected arm64,x86-64,wasm --sha "$$SHA" --run-url "$$RUN_URL" > ab.md

## Serves target/site on PORT (default 18767).
PORT ?= 18767
bench-preview:
	cd target/site && python3 -m http.server $(PORT)
