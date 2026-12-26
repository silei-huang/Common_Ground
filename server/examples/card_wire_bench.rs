//! Offline CPU microbenchmark on captured real snapshots, not an end-to-end RTT test.
#[path = "../src/card_wire.rs"]
mod card_wire;
use flate2::{write::GzEncoder, Compression};
use serde_json::Value;
use std::{collections::BTreeMap, io::Write, time::Instant};
fn main() {
    let file = std::env::args()
        .nth(1)
        .expect("provide a captured snapshot JSON path; historical raw samples were removed");
    let raw = std::fs::read(&file).expect("sample");
    let source: Value = serde_json::from_slice(&raw).expect("JSON");
    let p = &source["private"];
    let base: BTreeMap<u64, f64> = p["hand"]
        .as_array()
        .unwrap()
        .iter()
        .chain([&p["preview"], &p["companion"]])
        .filter_map(|c| Some((c["id"].as_u64()?, c["cost"].as_f64()?)))
        .collect();
    let player = source["players"][0]["id"].as_u64().unwrap() as usize;
    let mut enc = card_wire::CardWire::new(BTreeMap::new(), 0.0);
    let mut first = source.clone();
    enc.encode(&mut first, 1, player, &base).unwrap();
    enc.acknowledge(1);
    let n = 10_000u64;
    let start = Instant::now();
    for i in 0..n {
        let mut value = source.clone();
        enc.encode(&mut value, i + 2, player, &base).unwrap();
        std::hint::black_box(value);
    }
    let encode = start.elapsed();
    let mut compact = source.clone();
    enc.encode(&mut compact, n + 2, player, &base).unwrap();
    for (name, v) in [("legacy", &source), ("compact", &compact)] {
        let start = Instant::now();
        for _ in 0..n {
            std::hint::black_box(serde_json::to_vec(v).unwrap());
        }
        let json_time = start.elapsed();
        let bytes = serde_json::to_vec(v).unwrap();
        let start = Instant::now();
        let mut last = 0;
        for _ in 0..n {
            let mut z = GzEncoder::new(Vec::new(), Compression::fast());
            z.write_all(&bytes).unwrap();
            last = z.finish().unwrap().len();
        }
        let gzip_time = start.elapsed();
        println!(
            "{name}: json={} gzip={} serialize_us={:.3} gzip_us={:.3}",
            bytes.len(),
            last,
            json_time.as_secs_f64() * 1e6 / n as f64,
            gzip_time.as_secs_f64() * 1e6 / n as f64
        );
    }
    println!(
        "compact_transform_us={:.3} iterations={n} source={file}",
        encode.as_secs_f64() * 1e6 / n as f64
    );
}
