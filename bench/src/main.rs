//! The benchmark: zstd decoders against each other on sets of frames (bench/README.md).
//!
//!   lamelle-zstd-bench run --corpus <name>=<dir> ... [--decoders a,b] [--external <id>=<command>]
//!                          [--rounds 7] [--reps 5] [--scenario <name>] [--flags <text>] --out <dir>
//!   lamelle-zstd-bench time --decoder <id> --dir <dir> --reps <n>        (one measurement, in a child)
//!   lamelle-zstd-bench external <id> -reps <n> <files> | -fnv <files>   (an external decoder)
//!
//! All files of a corpus are in memory. A measurement is a child process: two warm-up passes over
//! the corpus, then `reps` timed passes, the median kept, and the child's peak memory. The parent
//! runs `rounds` rounds, each decoder once per round, in turn, and keeps the median of the rounds.
//! Before timing, every decoder's bytes are compared with libzstd's, frame by frame: lamelle-zstd
//! must be byte-identical (a difference fails the run); the others' differences are recorded. The
//! speed is in MB/s of output.
//!
//! An external decoder (`--external`: another build, such as Bun's decoder) is a command that takes
//! `-reps <n> <files>`, prints `median_ms=<ms>` after two warm-up passes, and with `-fnv <files>`
//! prints the FNV-1a 64 of each frame's content (with the offset 1469598103934665603, as those
//! tools have it). `external` makes this binary one: on WebAssembly (wasm32-wasip1, run by Node.js:
//! `make bench-wasm`) it is what it is for. An external's id is `<lib>@<variant>` or `<lib>`;
//! `--scenario` names the rows' scenario.

use lamelle_zstd_bench::Error;
use lamelle_zstd_bench::zstd;
use std::path::PathBuf;
#[cfg(not(target_family = "wasm"))]
use std::process::Command;
use std::process::ExitCode;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|it| it == name)
        .and_then(|at| args.get(at + 1))
        .cloned()
}

#[cfg(not(target_family = "wasm"))]
fn args_of(args: &[String], name: &str) -> Vec<String> {
    args.windows(2)
        .filter(|it| it[0] == name)
        .map(|it| it[1].clone())
        .collect()
}

/// The peak resident memory of this process, in MiB (Linux).
fn peak_mib() -> Option<f64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|it| it.starts_with("VmHWM:"))?;
    let kib: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib / 1024.0)
}

/// FNV-1a 64 as the external commands compute it: with the offset 1469598103934665603 (the
/// standard offset without its last digit, as the C tool of the earlier studies has it).
fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(1_469_598_103_934_665_603, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
    })
}

#[cfg(not(target_family = "wasm"))]
fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(f64::NAN)
}

#[cfg(not(target_family = "wasm"))]
/// A decoder of the run: id, library, variant, its vector cap.
type Side = (
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
);

#[cfg(not(target_family = "wasm"))]
/// One corpus of a run: what it is, what was checked, and the times of every round.
struct Cell<'a> {
    name: &'a str,
    scenario: &'a str,
    count: usize,
    amount: f64,
    decoders: &'a [&'a Side],
    checks: Vec<String>,
    externals: &'a [(String, String)],
    external_checks: Vec<String>,
}

#[cfg(not(target_family = "wasm"))]
/// The rounds of a corpus: each decoder (a child) and each external once per round, in turn.
/// Returns the decoders' times and peaks, and the externals' times.
#[allow(clippy::type_complexity)]
fn measure(
    cell: &Cell,
    dir: &std::path::Path,
    files: &[PathBuf],
    rounds: usize,
    reps: &str,
) -> Result<(Vec<Vec<f64>>, Vec<Vec<f64>>, Vec<Vec<f64>>), Error> {
    let me = std::env::current_exe()?;
    let name = cell.name;
    let mut times = vec![Vec::new(); cell.decoders.len()];
    let mut peaks = vec![Vec::new(); cell.decoders.len()];
    let mut external_times = vec![Vec::new(); cell.externals.len()];
    for round in 0..rounds {
        for (nth, (id, _, _, cap)) in cell.decoders.iter().enumerate() {
            let mut child = Command::new(&me);
            child
                .args(["time", "--decoder", id, "--reps", reps, "--dir"])
                .arg(dir);
            match cap {
                Some(cap) => child.env("LAMELLE_ZSTD_SIMD", cap),
                None => child.env_remove("LAMELLE_ZSTD_SIMD"),
            };
            let output = child.output()?;
            let text = String::from_utf8_lossy(&output.stdout);
            let fields: Vec<f64> = text
                .split_whitespace()
                .filter_map(|it| it.parse().ok())
                .collect();
            match fields[..] {
                [median, _, peak] if output.status.success() => {
                    times[nth].push(median);
                    peaks[nth].push(peak);
                }
                _ => eprintln!(
                    "{name}: {id}: round {round} failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
            }
        }
        for ((id, command), times) in cell.externals.iter().zip(&mut external_times) {
            let output = Command::new(command)
                .args(["-reps", reps])
                .args(files)
                .output()?;
            let text = String::from_utf8_lossy(&output.stdout);
            let ms = text
                .split_whitespace()
                .find_map(|it| it.strip_prefix("median_ms="))
                .and_then(|it| it.parse().ok());
            match ms {
                Some(ms) if output.status.success() => times.push(ms),
                _ => eprintln!(
                    "{name}: {id}: round {round} failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
            }
        }
    }
    Ok((times, peaks, external_times))
}

#[cfg(not(target_family = "wasm"))]
/// The decoders that failed in a round: their times are dropped, and the reason of one that passed
/// the check becomes `timing failed`.
fn timing_failed<'a>(
    ids: impl Iterator<Item = &'a str>,
    times: &mut [Vec<f64>],
    checks: &mut [String],
    rounds: usize,
) -> Vec<&'a str> {
    let mut failed = Vec::new();
    for ((id, times), check) in ids.zip(times).zip(checks) {
        if times.len() < rounds {
            times.clear();
            if check == "identical" {
                *check = "timing failed".into();
            }
            failed.push(id);
        }
    }
    failed
}

#[cfg(not(target_family = "wasm"))]
/// The summary rows of a corpus, externals first.
fn rows_of(
    cell: &Cell,
    mut times: Vec<Vec<f64>>,
    mut peaks: Vec<Vec<f64>>,
    mut external_times: Vec<Vec<f64>>,
) -> Vec<String> {
    let (name, scenario, count, amount) = (cell.name, cell.scenario, cell.count, cell.amount);
    let reference_ms = cell
        .decoders
        .iter()
        .position(|(id, ..)| *id == "libzstd")
        .map(|at| median(&mut times[at].clone()));
    let rounds_of = |times: &[f64]| {
        times
            .iter()
            .map(|it| format!("{it:.3}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut rows = Vec::new();
    let mut failed = Vec::new();
    let mut ok = |lib: &str,
                  id: &str,
                  variant: &str,
                  times: &mut Vec<f64>,
                  peak: Option<f64>,
                  check: &str| {
        let rounds_ms = rounds_of(times);
        let ms = median(times);
        let ratio = reference_ms.map_or(f64::NAN, |reference| reference / ms);
        rows.push(format!(
            r#"{{"lib":"{lib}","decoder":"{id}","slide":"{name}","scenario":"{scenario}","storage":"mem","variant":"{variant}","threads":1,"pass":"warm","status":"ok","tiles":{count},"mb":{amount:.3},"corpus_ms":{ms:.3},"ms_per_tile":{:.4},"mb_per_s":{:.1},"x_vs_libzstd":{},"rss_peak_mib":{},"rounds_ms":[{rounds_ms}],"bytes":"{check}"}}"#,
            ms / count as f64,
            amount / ms * 1e3,
            json_number(ratio),
            peak.map_or_else(|| "null".into(), json_number),
        ));
    };
    for (((id, _), times), check) in cell
        .externals
        .iter()
        .zip(&mut external_times)
        .zip(&cell.external_checks)
    {
        if !times.is_empty() {
            let (lib, variant) = id.split_once('@').unwrap_or((id, "plain"));
            ok(lib, id, variant, times, None, check);
        } else {
            let (lib, variant) = id.split_once('@').unwrap_or((id, "plain"));
            failed.push(format!(
                r#"{{"lib":"{lib}","decoder":"{id}","slide":"{name}","scenario":"{scenario}","storage":"mem","variant":"{variant}","threads":1,"pass":"warm","status":"failed","bytes":"{check}"}}"#
            ));
        }
    }
    for (nth, (id, lib, variant, _)) in cell.decoders.iter().enumerate() {
        if times[nth].is_empty() {
            failed.push(format!(
                r#"{{"lib":"{lib}","decoder":"{id}","slide":"{name}","scenario":"{scenario}","storage":"mem","variant":"{variant}","threads":1,"pass":"warm","status":"failed","bytes":"{}"}}"#,
                cell.checks[nth]
            ));
            continue;
        }
        let peak = median(&mut peaks[nth]);
        ok(
            lib,
            id,
            variant,
            &mut times[nth],
            Some(peak),
            &cell.checks[nth],
        );
    }
    rows.extend(failed);
    rows
}

#[cfg(not(target_family = "wasm"))]
/// How a decoder's bytes compare with libzstd's over a corpus.
fn parity(id: &str, frames: &[zstd::Frame], expected: &[Vec<u8>]) -> Result<String, Error> {
    let mut ours = zstd::decoder(id)?;
    let (mut differ, mut failed) = (0, 0);
    for (frame, expected) in frames.iter().zip(expected) {
        // a poisoned buffer: bytes the decoder does not write show
        let mut out = vec![0xA5; expected.len()];
        match ours.decode(&frame.data, &mut out) {
            Ok(written) if written == expected.len() && out == *expected => {}
            Ok(_) => differ += 1,
            Err(_) => failed += 1,
        }
    }
    Ok(match (differ, failed) {
        (0, 0) => "identical".into(),
        _ => format!("{differ} of {} differ; {failed} not decoded", frames.len()),
    })
}

#[cfg(not(target_family = "wasm"))]
/// An external decoder's bytes (`-fnv`) against libzstd's.
fn external_parity(
    command: &str,
    files: &[PathBuf],
    expected: &[Vec<u8>],
) -> Result<String, Error> {
    let output = Command::new(command).arg("-fnv").args(files).output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let theirs: Vec<&str> = text
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    if theirs.len() != expected.len() {
        return Ok("not checked (no -fnv)".into());
    }
    let (mut differ, mut failed) = (0, 0);
    for (bytes, theirs) in expected.iter().zip(theirs) {
        if theirs == "failed" {
            failed += 1;
        } else if format!("{:016x}", fnv1a64(bytes)) != theirs {
            differ += 1;
        }
    }
    Ok(match (differ, failed) {
        (0, 0) => "identical".into(),
        (0, _) => format!("{failed} of {} not decoded", expected.len()),
        _ => format!(
            "{differ} of {} differ; {failed} not decoded",
            expected.len()
        ),
    })
}

#[cfg(not(target_family = "wasm"))]
/// `--<flag> <name>=<value>` pairs.
fn pairs(args: &[String], flag: &str) -> Result<Vec<(String, String)>, Error> {
    args_of(args, flag)
        .into_iter()
        .map(|it| {
            it.split_once('=')
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .ok_or_else(|| format!("{flag} <name>=<value>").into())
        })
        .collect()
}

#[cfg(not(target_family = "wasm"))]
fn run(args: &[String]) -> Result<bool, Error> {
    let out = PathBuf::from(arg(args, "--out").ok_or("--out")?);
    let rounds: usize = arg(args, "--rounds")
        .unwrap_or_else(|| "7".into())
        .parse()?;
    let reps = arg(args, "--reps").unwrap_or_else(|| "5".into());
    let wanted = arg(args, "--decoders");
    let decoders: Vec<&Side> = zstd::DECODERS
        .iter()
        .filter(|(id, ..)| {
            wanted
                .as_deref()
                .is_none_or(|it| it.split(',').any(|w| w == *id))
        })
        .collect();
    let corpora = pairs(args, "--corpus")?;
    let externals = pairs(args, "--external")?;
    std::fs::create_dir_all(&out)?;

    // the scenario names the codec and the processor family: the pages show the runners' rows
    // side by side
    let arch = std::env::consts::ARCH;
    let scenario = arg(args, "--scenario").unwrap_or_else(|| format!("zstd {arch}"));
    let mut rows = Vec::new();
    let mut identical = true;
    let mut judge = |name: &str, id: &str, check: &str| {
        if id.starts_with("lamelle-zstd") && check != "identical" {
            identical = false;
        }
        eprintln!("{name}: {id}: {check}");
    };
    for (name, dir) in &corpora {
        let dir = PathBuf::from(dir);
        let files = zstd::files_of(&dir)?;
        let frames = zstd::read(&files)?;
        let expected = frames
            .iter()
            .map(|it| zstd::reference(&it.data))
            .collect::<Result<Vec<_>, _>>()?;
        let mb = expected.iter().map(|it| it.len() as f64).sum::<f64>() / 1e6;
        let mut checks = Vec::new();
        for (id, ..) in &decoders {
            let check = parity(id, &frames, &expected)?;
            judge(name, id, &check);
            checks.push(check);
        }
        let mut external_checks = Vec::new();
        for (id, command) in &externals {
            let check = external_parity(command, &files, &expected)?;
            judge(name, id, &check);
            external_checks.push(check);
        }
        let mut cell = Cell {
            name,
            scenario: &scenario,
            count: frames.len(),
            amount: mb,
            decoders: &decoders,
            checks,
            externals: &externals,
            external_checks,
        };
        let (mut times, peaks, mut external_times) = measure(&cell, &dir, &files, rounds, &reps)?;
        let ids = decoders.iter().map(|it| it.0);
        for id in timing_failed(ids, &mut times, &mut cell.checks, rounds) {
            judge(name, id, "timing failed");
        }
        let ids = externals.iter().map(|it| it.0.as_str());
        for id in timing_failed(ids, &mut external_times, &mut cell.external_checks, rounds) {
            judge(name, id, "timing failed");
        }
        rows.extend(rows_of(&cell, times, peaks, external_times));
    }
    let meta = format!(
        r#"{{"arch":"{}","os":"{}","cpu":"{}","rounds":{rounds},"reps":{reps},"flags":"{}"}}"#,
        std::env::consts::ARCH,
        std::env::consts::OS,
        cpu_model().replace('"', ""),
        arg(args, "--flags").unwrap_or_default().replace('"', ""),
    );
    let summary = format!(
        "{{\"meta\":{meta},\"rows\":[\n{}\n],\"verify\":[]}}\n",
        rows.join(",\n")
    );
    std::fs::write(out.join("summary.json"), summary)?;
    std::fs::write(out.join("results.jsonl"), rows.join("\n") + "\n")?;
    eprintln!("{}", out.join("summary.json").display());
    Ok(identical)
}

#[cfg(not(target_family = "wasm"))]
fn json_number(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.3}")
    } else {
        "null".into()
    }
}

#[cfg(not(target_family = "wasm"))]
fn cpu_model() -> String {
    let info = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let line = info
        .lines()
        .find(|it| it.starts_with("model name") || it.starts_with("CPU part"));
    line.and_then(|it| it.split(':').nth(1))
        .map(str::trim)
        .unwrap_or("unknown")
        .to_string()
}

/// One measurement (the child): prints `median_ms min_ms peak_mib`.
fn time(args: &[String]) -> Result<(), Error> {
    let id = arg(args, "--decoder").ok_or("--decoder")?;
    let dir = PathBuf::from(arg(args, "--dir").ok_or("--dir")?);
    let reps: usize = arg(args, "--reps").unwrap_or_else(|| "5".into()).parse()?;
    let frames = zstd::read(&zstd::files_of(&dir)?)?;
    let (median, min) = zstd::time(zstd::decoder(&id)?.as_mut(), &frames, reps)?;
    println!("{median} {min} {}", peak_mib().unwrap_or(f64::NAN));
    Ok(())
}

/// This binary as an external decoder: `<id> -reps <n> <files>` prints `median_ms=<ms>`
/// after two warm-up passes, `<id> -fnv <files>` the FNV-1a 64 of each frame's content.
fn external(args: &[String]) -> Result<(), Error> {
    let usage = "external <id> -reps <n> <files> | -fnv <files>";
    let id = args.get(2).ok_or(usage)?;
    let mut decoder = zstd::decoder(id)?;
    let (reps, files): (Option<usize>, &[String]) = match args.get(3).map(String::as_str) {
        Some("-fnv") => (None, args.get(4..).unwrap_or_default()),
        Some("-reps") => (
            Some(args.get(4).ok_or("-reps <n>")?.parse()?),
            args.get(5..).unwrap_or_default(),
        ),
        _ => return Err(usage.into()),
    };
    let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
    let frames = zstd::read(&files)?;
    let Some(reps) = reps else {
        for frame in &frames {
            let mut out = vec![0; frame.len];
            let hash = match decoder.decode(&frame.data, &mut out) {
                Ok(written) if written == frame.len => format!("{:016x}", fnv1a64(&out)),
                _ => "failed".into(),
            };
            println!("{hash} {}", frame.name);
        }
        return Ok(());
    };
    let (median, _) = zstd::time(decoder.as_mut(), &frames, reps)?;
    println!("median_ms={median}");
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("time") => time(&args).map(|()| true),
        Some("external") => external(&args).map(|()| true),
        #[cfg(not(target_family = "wasm"))]
        Some("run") => run(&args),
        _ => Err("usage: lamelle-zstd-bench run|time|external ... (see bench/README.md)".into()),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("lamelle-zstd's bytes differ from libzstd's: failed");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
