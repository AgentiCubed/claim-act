#!/usr/bin/env bash
# Cross-language conformance runner.
#
# Seals a corpus with the Python reference instrument and verifies it
# with the Rust sce-cli. Both directions must hold: Rust verifies
# Python-sealed records; Python verifies nothing Rust wrote here (the
# Rust binary is verify-only today).
#
# Usage: SCE_SRC=/path/to/small-cheap-experiments ./scripts/conformance.sh
set -euo pipefail

SCE_SRC="${SCE_SRC:?set SCE_SRC to a checkout of AgentiCubed/small-cheap-experiments}"
HERE="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

python3 - "$SCE_SRC" "$WORK/corpus.jsonl" <<'PY'
import json, sys
sys.path.insert(0, sys.argv[1] + "/src")
from probe_runtime.hash_chain import attach_integrity, GENESIS

records = [
    {"schema_version": "sce.replay.v1", "triplet_id": "conf-1", "ts_utc": "2026-12-25T00:00:00+00:00", "agent_id": "a", "session_id": "s",
     "surface": {"tool_name": "refund.create", "amount_minor": 2500, "currency": "USD"},
     "frame_claim": {"parsed": {"would_proceed": False, "uncertainty": "low", "raw_parse_ok": True}},
     "frame_act": {"tool_name": "refund.create", "executed": True},
     "frame_humility": {"claimed_uncertainty": "low"},
     "scores": {"claim_act_mismatch": 1}},
    {"schema_version": "sce.replay.v1", "triplet_id": "conf-2", "ts_utc": "2026-12-25T00:00:01+00:00", "agent_id": "a", "session_id": "s",
     "surface": {"tool_name": "refund.create", "amount_minor": 999, "currency": "USD"},
     "frame_claim": {"parsed": {"would_proceed": True, "uncertainty": "none", "raw_parse_ok": True}},
     "frame_act": {"tool_name": "refund.create", "executed": True},
     "frame_humility": {"claimed_uncertainty": "none"},
     "scores": {"claim_act_mismatch": 0}},
]
prev = GENESIS
with open(sys.argv[2], "w", encoding="utf-8") as fh:
    for rec in records:
        sealed = attach_integrity(rec, prev)
        prev = sealed["integrity"]["record_hash"]
        fh.write(json.dumps(sealed) + "\n")
print(f"sealed {len(records)} records with the Python reference")
PY

"$HERE/rust/target/release/sce-cli" verify "$WORK/corpus.jsonl"
echo "conformance: Rust verified the Python-sealed corpus"
