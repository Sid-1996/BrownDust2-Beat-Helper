//! Pairs scene draw events with detector events and prints latency stats.

use std::fs;

struct Draw {
    stim: usize,
    qpc: i64,
}
struct Det {
    stim: usize,
    qf: i64,
    qs: i64,
}

fn parse_scene(path: &str) -> Vec<Draw> {
    let mut draws = vec![];
    for line in fs::read_to_string(path).unwrap().lines() {
        let f: Vec<&str> = line.split(',').collect();
        if f[0] == "draw" {
            draws.push(Draw {
                stim: f[1].parse().unwrap(),
                qpc: f[2].parse().unwrap(),
            });
        }
    }
    draws
}

fn parse_det(path: &str) -> (Vec<Det>, i64) {
    let mut dets = vec![];
    let mut freq = 0i64;
    for line in fs::read_to_string(path).unwrap().lines() {
        let f: Vec<&str> = line.split(',').collect();
        if f[0] == "#qpc_freq" {
            freq = f[1].parse().unwrap();
        } else if f.len() == 3 && f[0] != "#qpc_freq" {
            dets.push(Det {
                stim: f[0].parse().unwrap(),
                qf: f[1].parse().unwrap(),
                qs: f[2].parse().unwrap(),
            });
        }
    }
    (dets, freq)
}

fn stats(v: &[f64]) -> (f64, f64, f64, f64, f64) {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = s.len();
    let mean = s.iter().sum::<f64>() / n as f64;
    let p95 = s[((n as f64 - 1.0) * 0.95).round() as usize];
    (s[0], s[n / 2], mean, p95, s[n - 1])
}

pub fn run(args: &[String]) {
    let scene_path = args.get(0).cloned().unwrap_or_else(|| "out/scene.csv".into());
    let det_path = args.get(1).cloned().unwrap_or_else(|| "out/ahk.csv".into());

    let draws = parse_scene(&scene_path);
    let (dets, freq) = parse_det(&det_path);
    if freq == 0 {
        eprintln!("missing qpc_freq in detector log");
        return;
    }

    let mut found_ms = vec![];
    let mut sent_ms = vec![];
    let mut used = vec![false; dets.len()];
    for d in &draws {
        // First detector event of the same stimulus type at/after the draw moment,
        // within a 600ms pairing window.
        let window = d.qpc + freq * 6 / 10;
        for (i, e) in dets.iter().enumerate() {
            if used[i] || e.stim != d.stim {
                continue;
            }
            if e.qf >= d.qpc && e.qf <= window {
                used[i] = true;
                found_ms.push((e.qf - d.qpc) as f64 / freq as f64 * 1000.0);
                sent_ms.push((e.qs - d.qpc) as f64 / freq as f64 * 1000.0);
                break;
            }
        }
    }

    println!("detector log : {det_path}");
    println!("stimuli drawn: {}", draws.len());
    println!("paired       : {}", found_ms.len());
    if found_ms.is_empty() {
        return;
    }
    let (mn, p50, mean, p95, mx) = stats(&found_ms);
    println!("detect latency (frame visible -> match found):");
    println!("  min {mn:6.2}  p50 {p50:6.2}  mean {mean:6.2}  p95 {p95:6.2}  max {mx:6.2}  ms");
    let (mn, p50, mean, p95, mx) = stats(&sent_ms);
    println!("send latency (frame visible -> key delivered):");
    println!("  min {mn:6.2}  p50 {p50:6.2}  mean {mean:6.2}  p95 {p95:6.2}  max {mx:6.2}  ms");
}
