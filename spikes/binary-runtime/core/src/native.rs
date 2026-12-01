//! The same workloads natively, for comparison with wasm: evaluation, JSON and the differ.

use nx_binary_runtime_spike::*;
use std::time::Instant;

fn time(label: &str, runs: u32, mut f: impl FnMut()) {
    f();
    let start = Instant::now();
    for _ in 0..runs {
        f();
    }
    println!(
        "{label:44} {:8.3} ms",
        start.elapsed().as_secs_f64() * 1000.0 / runs as f64
    );
}

fn main() {
    let path = std::env::args().nth(1).expect("an image path");
    let bytes = std::fs::read(path).unwrap();
    let ptr = nx_alloc(bytes.len());
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        assert_eq!(nx_load(ptr, bytes.len()), 1);
    }
    if std::env::var("SAMPLE").is_ok() {
        nx_data_create(2);
        nx_eval();
        let len = nx_json() as usize;
        let json = unsafe { std::slice::from_raw_parts(nx_json_ptr(), len) };
        println!("{}", String::from_utf8_lossy(json));
        return;
    }
    for count in [1_000u32, 10_000] {
        nx_data_create(count);
        time(&format!("eval page, {count} rows"), 10, || {
            assert_eq!(nx_eval(), 1);
        });
        time(&format!("to JSON, {count} rows"), 10, || {
            nx_json();
        });
        nx_reset_mirror();
        time(
            &format!("diff into ops (first build), {count} rows"),
            1,
            || {
                nx_reset_mirror();
                nx_diff_ops();
            },
        );
        time(
            &format!("diff into ops (no change), {count} rows"),
            10,
            || {
                nx_diff_ops();
            },
        );
        println!("JSON bytes {}", nx_json());
    }
}
