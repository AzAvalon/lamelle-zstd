//! What a decoder keeps between calls: bounded by `Limits::max_retained`, freed by `shrink`, and
//! without effect on the next call's result. Not on WebAssembly, where libzstd is not built.
#![cfg(not(target_family = "wasm"))]

mod common;

use common::libzstd::{Settings, compress};
use common::{content, decode};
use lamelle_zstd::{DecodeOptions, Decoder, Limits};

fn options(max_retained: usize) -> DecodeOptions {
    DecodeOptions::new().with_limits(Limits::default().with_max_retained(max_retained))
}

/// A frame of `len` bytes of content, and the content.
fn frame(kind: usize, len: usize) -> (Vec<u8>, Vec<u8>) {
    let data = content(kind, len, 7);
    (compress(&data, Settings::level(3)), data)
}

/// A decode of a prefix of `frame`, which keeps a copy of the window, as a tile cut at a known
/// size does.
fn prefix(decoder: &mut Decoder, frame: &[u8], len: usize) -> Vec<u8> {
    let mut out = vec![0; len];
    assert_eq!(decoder.decode_prefix_into(frame, &mut out), Ok(len));
    out
}

#[test]
fn what_is_kept_is_bounded() {
    let (frame, data) = frame(0, 3 << 20);
    let mut decoder = Decoder::with_options(options(usize::MAX));
    assert_eq!(decode(&mut decoder, &frame, data.len()).unwrap(), data);
    assert!(decoder.retained_bytes() > 0, "the tables are kept");
    let kept = decoder.retained_bytes();
    // a prefix keeps a copy of what the frame wrote before the cut: megabytes
    let out = prefix(&mut decoder, &frame, 2 << 20);
    assert!(out == data[..2 << 20]);
    let with_copy = decoder.retained_bytes();
    assert!(with_copy >= 2 << 20, "{with_copy} bytes");
    // over the cap by one byte: all of it goes; at the cap: it stays
    decoder.set_options(options(with_copy - 1));
    prefix(&mut decoder, &frame, 2 << 20);
    assert_eq!(decoder.retained_bytes(), 0);
    decoder.set_options(options(usize::MAX));
    prefix(&mut decoder, &frame, 2 << 20);
    decoder.set_options(options(with_copy));
    prefix(&mut decoder, &frame, 2 << 20);
    assert_eq!(decoder.retained_bytes(), with_copy);
    // a cap that keeps the tables and not the copy
    decoder.set_options(options(kept));
    prefix(&mut decoder, &frame, 2 << 20);
    assert_eq!(decoder.retained_bytes(), 0);
    decoder.set_options(options(0));
    assert_eq!(decode(&mut decoder, &frame, data.len()).unwrap(), data);
    assert_eq!(decoder.retained_bytes(), 0);
}

#[test]
fn a_failed_decode_keeps_nothing() {
    let (frame, data) = frame(1, 1 << 20);
    let mut decoder = Decoder::with_options(options(usize::MAX));
    decode(&mut decoder, &frame, data.len()).unwrap();
    assert!(decoder.retained_bytes() > 0);
    assert!(decode(&mut decoder, &frame[..frame.len() / 2], data.len()).is_err());
    assert_eq!(decoder.retained_bytes(), 0);
}

#[test]
fn shrink_frees_and_the_next_decode_is_the_same() {
    for kind in 0..5 {
        let (frame, data) = frame(kind, 1 << 20);
        let mut decoder = Decoder::new();
        let first = decode(&mut decoder, &frame, data.len()).unwrap();
        assert!(first == data);
        let part = prefix(&mut decoder, &frame, 300_000);
        decoder.shrink();
        assert_eq!(decoder.retained_bytes(), 0, "kind {kind}");
        assert!(decode(&mut decoder, &frame, data.len()).unwrap() == data);
        assert!(prefix(&mut decoder, &frame, 300_000) == part);
        // and the tables built again are those of another frame's decode in between
        let (other, other_data) = self::frame((kind + 1) % 5, 1 << 19);
        decoder.shrink();
        assert!(decode(&mut decoder, &other, other_data.len()).unwrap() == other_data);
        assert!(decode(&mut decoder, &frame, data.len()).unwrap() == data);
    }
}
