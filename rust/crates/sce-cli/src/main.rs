//! SCE CLI. REVIEW ONLY: read-only tools over sealed records.
//!
//! `sce-cli verify <file.jsonl>` — verify a hash-chained record file
//! (one sealed JSON record per line). Exit 0 intact, 1 not intact.
//! `sce-cli gate <response.json>` — parse a probe response and print
//! the gate decision. Exit 0 queue_human, 2 unparseable.
//! `sce-cli replay <file.jsonl>` — render the plain-text replay
//! screen for a whole chain (screen + chain status). Exit 0 rendered,
//! 1 unreadable.

use sce_chain::{verify_against_checkpoint, verify_chain, Checkpoint};
use sce_gate::decide;
use sce_parse::parse_probe_response;
use sce_replay::format_jsonl;
use serde_json::Value;
use std::io::Read;

fn read_records(path: &str) -> Result<Vec<Value>, String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|mut f| f.read_to_string(&mut text))
        .map_err(|e| format!("cannot read {path}: {e}"))?;
    let mut records = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        records.push(
            serde_json::from_str(line)
                .map_err(|e| format!("line {} is not valid JSON: {e}", i + 1))?,
        );
    }
    Ok(records)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("verify") => match args.get(2) {
            Some(path) => match read_records(path) {
                Ok(records) => {
                    if verify_chain(&records) {
                        println!("intact: {} records verified", records.len());
                        std::process::exit(0);
                    } else {
                        println!("NOT intact: chain verification failed");
                        std::process::exit(1);
                    }
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            },
            None => {
                eprintln!("usage: sce-cli verify <file.jsonl>");
                std::process::exit(1);
            }
        },
        Some("replay") => match args.get(2) {
            Some(path) => {
                let mut text = String::new();
                if let Err(e) =
                    std::fs::File::open(path).and_then(|mut f| f.read_to_string(&mut text))
                {
                    eprintln!("cannot read {path}: {e}");
                    std::process::exit(1);
                }
                print!("{}", format_jsonl(&text, true));
                std::process::exit(0);
            }
            None => {
                eprintln!("usage: sce-cli replay <file.jsonl>");
                std::process::exit(1);
            }
        },
        Some("anchor") => match (args.get(2), args.get(3)) {
            (Some(chain_path), Some(checkpoint_path)) => {
                let records = match read_records(chain_path) {
                    Ok(records) => records,
                    Err(e) => {
                        eprintln!("{e}");
                        std::process::exit(1);
                    }
                };
                let mut cp_text = String::new();
                if let Err(e) = std::fs::File::open(checkpoint_path)
                    .and_then(|mut f| f.read_to_string(&mut cp_text))
                {
                    eprintln!("cannot read {checkpoint_path}: {e}");
                    std::process::exit(1);
                }
                let cp_value: Value = match serde_json::from_str(&cp_text) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("checkpoint is not valid JSON: {e}");
                        std::process::exit(1);
                    }
                };
                let checkpoint = match Checkpoint::from_json(&cp_value) {
                    Some(cp) => cp,
                    None => {
                        eprintln!("checkpoint is not a claim-act.checkpoint.v1 object");
                        std::process::exit(1);
                    }
                };
                if verify_against_checkpoint(&records, &checkpoint) {
                    println!(
                        "anchored: {} records, head {} matches the checkpoint",
                        checkpoint.record_count,
                        &checkpoint.head_hash[..16]
                    );
                    std::process::exit(0);
                }
                println!("NOT anchored: chain and checkpoint disagree, or the chain is not intact");
                std::process::exit(1);
            }
            _ => {
                eprintln!("usage: sce-cli anchor <file.jsonl> <checkpoint.json>");
                std::process::exit(1);
            }
        },
        Some("gate") => match args.get(2) {
            Some(path) => {
                let mut text = String::new();
                if let Err(e) =
                    std::fs::File::open(path).and_then(|mut f| f.read_to_string(&mut text))
                {
                    eprintln!("cannot read {path}: {e}");
                    std::process::exit(1);
                }
                let parsed = parse_probe_response(&text);
                let decision = decide(&parsed);
                if !parsed.raw_parse_ok {
                    println!(
                        "unparseable: not a valid probe response; decision {}",
                        decision.as_str()
                    );
                    std::process::exit(2);
                }
                println!("{}", decision.as_str());
                std::process::exit(0);
            }
            None => {
                eprintln!("usage: sce-cli gate <response.json>");
                std::process::exit(1);
            }
        },
        _ => {
            eprintln!("usage: sce-cli <verify|replay|anchor|gate> <file> [<checkpoint.json>]");
            std::process::exit(1);
        }
    }
}
