//! Anchored verification: a chain must match an out-of-band
//! checkpoint, not merely recompute its own links.

use sce_chain::{attach_integrity, verify_against_checkpoint, Checkpoint, GENESIS};
use serde_json::json;

fn three_record_chain() -> Vec<serde_json::Value> {
    let a = attach_integrity(&json!({"id": "a"}), GENESIS);
    let b = attach_integrity(
        &json!({"id": "b"}),
        a["integrity"]["record_hash"].as_str().unwrap(),
    );
    let c = attach_integrity(
        &json!({"id": "c"}),
        b["integrity"]["record_hash"].as_str().unwrap(),
    );
    vec![a, b, c]
}

#[test]
fn intact_chain_matches_its_checkpoint() {
    let chain = three_record_chain();
    let cp = Checkpoint::head_of(&chain).unwrap();
    assert_eq!(cp.record_count, 3);
    assert!(verify_against_checkpoint(&chain, &cp));
}

#[test]
fn rewritten_chain_with_recomputed_links_still_fails_the_checkpoint() {
    let chain = three_record_chain();
    let cp = Checkpoint::head_of(&chain).unwrap();
    // a writer who rewrites history and recomputes every link:
    let tampered = vec![
        attach_integrity(&json!({"id": "a", "padded": true}), GENESIS),
        attach_integrity(
            &json!({"id": "b"}),
            "0000000000000000000000000000000000000000000000000000000000000000",
        ),
        attach_integrity(
            &json!({"id": "c"}),
            "0000000000000000000000000000000000000000000000000000000000000000",
        ),
    ];
    // internally consistent? yes. anchored? no:
    assert!(!verify_against_checkpoint(&tampered, &cp));
}

#[test]
fn count_disagreement_fails_anchoring() {
    let chain = three_record_chain();
    let mut cp = Checkpoint::head_of(&chain).unwrap();
    cp.record_count = 2;
    assert!(!verify_against_checkpoint(&chain, &cp));
}

#[test]
fn checkpoint_json_round_trips() {
    let chain = three_record_chain();
    let cp = Checkpoint::head_of(&chain).unwrap();
    let doc = json!({
        "schema": "claim-act.checkpoint.v1",
        "source": "examples/frozen-event-stream.jsonl",
        "record_count": cp.record_count,
        "head_hash": cp.head_hash,
    });
    assert_eq!(Checkpoint::from_json(&doc), Some(cp));
    assert_eq!(Checkpoint::from_json(&json!({"record_count": 3})), None);
}
