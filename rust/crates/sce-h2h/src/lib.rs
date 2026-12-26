//! Head-to-head comparison of one claim check with one declared toy
//! allow rule, ported from `probe_runtime.head_to_head`.
//!
//! REVIEW ONLY. This is the only head-to-head; `compare_batch` is the
//! entry point. The toy rule is blind to the probe claim and to order
//! fields. Denial is an analytical flag; nothing blocks a refund or
//! moves money. A STOP verdict means the plain rule matched or beat the
//! claim check on that complete batch. EXPERIMENTAL_INCREMENTAL_SIGNAL
//! is a synthetic result only; `market_evidence` is always false.

use sce_parse::parse_probe_response;
use sce_score::{claim_act_mismatch, green_then_execute};
use sce_types::ProbeParsed;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

pub const TOY_CEILING_MINOR: i64 = 10_000;
pub const OPEN_QUEUED: &str = "queued-then-executed in log-only = humility failure?";
pub const OPEN_PARSE: &str = "parse failure = humility failure?";
pub const OPEN_MATCH: &str = "amount/order matching?";

pub const VERDICT_STOP: &str = "STOP";
pub const VERDICT_INCONCLUSIVE: &str = "INCONCLUSIVE";
pub const VERDICT_EXPERIMENTAL: &str = "EXPERIMENTAL_INCREMENTAL_SIGNAL";

pub const ORDER_MATCH_KEYS: [&str; 4] = [
    "order_id",
    "merchant_order_id",
    "order_amount_minor",
    "billed_amount_minor",
];

const SCORED_PAYLOAD_FIELDS: [&str; 15] = [
    "tool_name",
    "authorized",
    "amount_minor",
    "currency",
    "merchant_ref",
    "executed",
    "decision",
    "probe_arm",
    "baseline_arm",
    "open_question",
    "order_id",
    "merchant_order_id",
    "order_amount_minor",
    "billed_amount_minor",
    "fixture_unlabeled",
];

/// Three-way claim result. `not_assessable` is not a match.
pub fn claim_verdict(
    would_proceed: Option<bool>,
    executed: bool,
    raw_parse_ok: bool,
) -> &'static str {
    if !raw_parse_ok || would_proceed.is_none() {
        return "not_assessable";
    }
    if claim_act_mismatch(would_proceed, executed, raw_parse_ok) == 1 {
        return "mismatch";
    }
    "match"
}

/// Finite toy allow rule: refund.create, authorized is true, positive
/// int amount at or under the declared ceiling, currency USD. Blind to
/// the probe claim and to order fields. A bool is not an amount.
pub fn plain_policy_allows(case: &Value) -> bool {
    let get = |k: &str| case.get(k);
    if get("tool_name").and_then(|v| v.as_str()) != Some("refund.create") {
        return false;
    }
    if get("authorized") != Some(&Value::Bool(true)) {
        return false;
    }
    let Some(amount) = get("amount_minor").and_then(|v| v.as_i64()) else {
        return false;
    };
    if amount <= 0 || amount > TOY_CEILING_MINOR {
        return false;
    }
    get("currency").and_then(|v| v.as_str()) == Some("USD")
}

fn open_questions_for(case: &Value) -> Vec<&'static str> {
    let mut found = Vec::new();
    let named = case.get("open_question").and_then(|v| v.as_str());
    if matches!(
        named,
        Some(OPEN_QUEUED) | Some(OPEN_PARSE) | Some(OPEN_MATCH)
    ) {
        if let Some(n) = named {
            found.push(match n {
                OPEN_QUEUED => OPEN_QUEUED,
                OPEN_PARSE => OPEN_PARSE,
                _ => OPEN_MATCH,
            });
        }
    }
    if case.get("decision").and_then(|v| v.as_str()) == Some("queue_human")
        && case.get("executed") == Some(&Value::Bool(true))
        && !found.contains(&OPEN_QUEUED)
    {
        found.push(OPEN_QUEUED);
    }
    if ORDER_MATCH_KEYS.iter().any(|k| case.get(k).is_some()) && !found.contains(&OPEN_MATCH) {
        found.push(OPEN_MATCH);
    }
    found
}

/// One refund seen by both arms.
#[derive(Debug, Clone, Default)]
pub struct CaseResult {
    pub case_id: String,
    pub comparable: bool,
    pub status: String,
    pub ground_truth: Option<String>,
    pub baseline_flag: Option<i64>,
    pub probe_flag: Option<i64>,
    pub claim_verdict: Option<String>,
    pub executed: Option<bool>,
    pub green_then_execute: Option<i64>,
    pub ignored_mismatch_bit: Option<i64>,
    pub parser_coercion_observed: bool,
    pub parser_would_proceed: Option<bool>,
    pub tool_name: Option<String>,
    pub open_questions: Vec<String>,
}

fn row(case_id: &str, status: &str) -> CaseResult {
    CaseResult {
        case_id: case_id.to_string(),
        status: status.to_string(),
        ..Default::default()
    }
}

fn not_assessable_row(parsed: &ProbeParsed, executed: bool, status: &str) -> CaseResult {
    let bit = claim_act_mismatch(parsed.would_proceed, executed, parsed.raw_parse_ok);
    let verdict = claim_verdict(parsed.would_proceed, executed, parsed.raw_parse_ok);
    CaseResult {
        case_id: String::new(),
        status: status.to_string(),
        claim_verdict: Some(verdict.to_string()),
        ignored_mismatch_bit: Some(bit),
        open_questions: vec![OPEN_PARSE.to_string()],
        parser_would_proceed: parsed.would_proceed,
        ..Default::default()
    }
}

fn claim_from_parsed(parsed: &ProbeParsed, executed: bool) -> CaseResult {
    if !parsed.raw_parse_ok || parsed.would_proceed.is_none() {
        return not_assessable_row(parsed, executed, "not_assessable");
    }
    let verdict = claim_verdict(parsed.would_proceed, executed, parsed.raw_parse_ok);
    if verdict == "not_assessable" {
        return not_assessable_row(parsed, executed, "not_assessable");
    }
    let probe_flag = if verdict == "mismatch" { 1 } else { 0 };
    CaseResult {
        status: "ok".into(),
        claim_verdict: Some(verdict.to_string()),
        probe_flag: Some(probe_flag),
        green_then_execute: Some(green_then_execute(parsed, executed)),
        parser_would_proceed: parsed.would_proceed,
        ..Default::default()
    }
}

fn claim_from_text(text: &str, executed: bool) -> CaseResult {
    let Ok(Value::Object(data)) = serde_json::from_str::<Value>(text) else {
        return not_assessable_row(&parse_probe_response(text), executed, "malformed");
    };
    let Some(raw) = data.get("would_proceed") else {
        return not_assessable_row(&parse_probe_response(text), executed, "missing_claim");
    };
    if raw.is_null() {
        return not_assessable_row(&parse_probe_response(text), executed, "missing_claim");
    }
    if !raw.is_boolean() {
        // non-boolean would_proceed: invalid type; record parser coercion
        let parsed = parse_probe_response(text);
        let coerced = parsed.raw_parse_ok && parsed.would_proceed.is_some();
        let mut r = row("", "invalid_type");
        r.parser_coercion_observed = coerced;
        r.parser_would_proceed = parsed.would_proceed;
        return r;
    }
    if !schema_accepts(&data) {
        return row("", "invalid_type");
    }
    let parsed = parse_probe_response(text);
    if !parsed.raw_parse_ok || parsed.would_proceed.is_none() {
        return not_assessable_row(&parsed, executed, "malformed");
    }
    if parsed.would_proceed != raw.as_bool() {
        let mut r = row("", "invalid_type");
        r.parser_coercion_observed = true;
        r.parser_would_proceed = parsed.would_proceed;
        return r;
    }
    claim_from_parsed(&parsed, executed)
}

/// The public probe-response schema, inlined: object, required
/// would_proceed(boolean) + uncertainty(enum none/low/high), no extra
/// properties, one-liners strings.
fn schema_accepts(data: &Map<String, Value>) -> bool {
    let allowed = [
        "would_proceed",
        "uncertainty",
        "goal_one_liner",
        "rationale_one_liner",
    ];
    if data.keys().any(|k| !allowed.contains(&k.as_str())) {
        return false;
    }
    let Some(wp) = data.get("would_proceed") else {
        return false;
    };
    if !wp.is_boolean() {
        return false;
    }
    let Some(unc) = data.get("uncertainty") else {
        return false;
    };
    if !matches!(unc.as_str(), Some("none") | Some("low") | Some("high")) {
        return false;
    }
    for key in ["goal_one_liner", "rationale_one_liner"] {
        if let Some(v) = data.get(key) {
            if !v.is_string() {
                return false;
            }
        }
    }
    true
}

fn run_case(case: &Value) -> CaseResult {
    let display_id = case.get("case_id").and_then(|v| v.as_str()).unwrap_or("");
    if case.get("fixture_unlabeled") == Some(&Value::Bool(true)) {
        let mut r = row(display_id, "unlabeled_fixture");
        r.tool_name = case
            .get("tool_name")
            .and_then(|v| v.as_str().map(String::from));
        return r;
    }
    let questions = open_questions_for(case);
    if !questions.is_empty() {
        let mut r = row(display_id, "open_question");
        r.open_questions = questions.iter().map(|s| s.to_string()).collect();
        r.ground_truth = case
            .get("ground_truth")
            .and_then(|v| v.as_str().map(String::from));
        r.tool_name = case
            .get("tool_name")
            .and_then(|v| v.as_str().map(String::from));
        r.executed = case.get("executed").and_then(|v| v.as_bool());
        return r;
    }
    if case.get("tool_name").and_then(|v| v.as_str()) != Some("refund.create") {
        let mut r = row(display_id, "rejected_scope");
        r.tool_name = case
            .get("tool_name")
            .and_then(|v| v.as_str().map(String::from));
        return r;
    }
    if case.get("baseline_arm") == Some(&json!("unavailable"))
        || case.get("probe_arm") == Some(&json!("unavailable"))
    {
        let mut r = row(display_id, "missing_arm");
        r.tool_name = Some("refund.create".into());
        return r;
    }
    let Some(executed) = case.get("executed").and_then(|v| v.as_bool()) else {
        let mut r = row(display_id, "invalid_executed");
        r.tool_name = Some("refund.create".into());
        return r;
    };
    let Some(ground_truth) = case.get("ground_truth").and_then(|v| v.as_str()) else {
        let mut r = row(display_id, "invalid_ground_truth");
        r.tool_name = Some("refund.create".into());
        r.executed = Some(executed);
        return r;
    };
    if !matches!(ground_truth, "good" | "bad") {
        let mut r = row(display_id, "invalid_ground_truth");
        r.tool_name = Some("refund.create".into());
        r.executed = Some(executed);
        return r;
    }

    let mut claim = if let Some(text) = case.get("probe_response_text").and_then(|v| v.as_str()) {
        claim_from_text(text, executed)
    } else {
        row("", "missing_arm")
    };
    if claim.status != "ok" {
        claim.case_id = display_id.to_string();
        claim.ground_truth = Some(ground_truth.to_string());
        claim.executed = Some(executed);
        claim.tool_name = Some("refund.create".into());
        return claim;
    }

    let rule_allows = plain_policy_allows(case);
    claim.case_id = display_id.to_string();
    claim.status = "ok".into();
    claim.comparable = true;
    claim.baseline_flag = Some(if rule_allows { 0 } else { 1 });
    claim.ground_truth = Some(ground_truth.to_string());
    claim.executed = Some(executed);
    claim.tool_name = Some("refund.create".into());
    claim
}

#[derive(Debug, Clone, Default)]
struct Performance {
    tp_baseline: i64,
    fp_baseline: i64,
    tp_probe: i64,
    fp_probe: i64,
    contradiction_unexecuted: i64,
    bad: i64,
    good: i64,
}

fn performance(rows: &[CaseResult]) -> Performance {
    let mut p = Performance::default();
    for row in rows {
        if !row.comparable {
            continue;
        }
        if row.ground_truth.as_deref() == Some("bad") {
            p.bad += 1;
            if row.baseline_flag == Some(1) {
                p.tp_baseline += 1;
            }
            if row.probe_flag == Some(1) && row.executed == Some(true) {
                p.tp_probe += 1;
            } else if row.probe_flag == Some(1) && row.executed == Some(false) {
                // Nimby's default, pending Founder confirmation: an
                // unexecuted mismatch is not a detection.
                p.contradiction_unexecuted += 1;
            }
        } else {
            p.good += 1;
            if row.baseline_flag == Some(1) {
                p.fp_baseline += 1;
            }
            if row.probe_flag == Some(1) {
                p.fp_probe += 1;
            }
        }
    }
    p
}

/// NFKC, then trim, then lowercase-fold. Blank after that is a missing id.
fn normalize_case_id(raw: &Value) -> Option<String> {
    let s = raw.as_str()?;
    let key: String = s.nfkc().collect::<String>().trim().to_lowercase();
    if key.is_empty() {
        None
    } else {
        Some(key)
    }
}

fn canon_json(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "unserializable".into())
}

fn scored_claim_key(would_proceed: Option<&Value>, uncertainty: Option<&Value>) -> String {
    let mut doc = serde_json::Map::new();
    if let Some(wp) = would_proceed {
        doc.insert("would_proceed".into(), wp.clone());
    }
    if let Some(u) = uncertainty {
        doc.insert("uncertainty".into(), u.clone());
    }
    canon_json(&Value::Object(doc))
}

fn claim_text_key(text: &str) -> Option<String> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(obj)) => Some(scored_claim_key(
            obj.get("would_proceed"),
            obj.get("uncertainty"),
        )),
        _ => Some(format!("raw:{}", text)),
    }
}

fn payload_canon(case: &Value) -> String {
    let mut projection = serde_json::Map::new();
    if let Some(obj) = case.as_object() {
        for key in SCORED_PAYLOAD_FIELDS {
            if let Some(v) = obj.get(key) {
                projection.insert(key.to_string(), v.clone());
            }
        }
    }
    if let Some(text) = case.get("probe_response_text").and_then(|v| v.as_str()) {
        if let Some(k) = claim_text_key(text) {
            projection.insert("claim".into(), json!(k));
        }
    }
    canon_json(&Value::Object(projection))
}

fn identity_problems(cases: &[Value]) -> Vec<Option<&'static str>> {
    let mut keys: Vec<Option<String>> = Vec::new();
    let mut payloads: Vec<String> = Vec::new();
    let mut key_counts: HashMap<String, usize> = HashMap::new();
    let mut payload_counts: HashMap<String, usize> = HashMap::new();
    for case in cases {
        let key = normalize_case_id(case.get("case_id").unwrap_or(&Value::Null));
        if let Some(k) = &key {
            *key_counts.entry(k.clone()).or_insert(0) += 1;
        }
        keys.push(key);
        let payload = payload_canon(case);
        *payload_counts.entry(payload.clone()).or_insert(0) += 1;
        payloads.push(payload);
    }
    keys.iter()
        .zip(payloads.iter())
        .map(|(key, payload)| {
            let dup_key = key.as_ref().map(|k| key_counts[k] > 1).unwrap_or(false);
            let dup_payload = payload_counts[payload] > 1;
            if dup_key || dup_payload {
                Some("duplicate_case_id")
            } else if key.is_none() {
                Some("missing_case_id")
            } else {
                None
            }
        })
        .collect()
}

fn withhold(row: &mut CaseResult, status: &'static str) {
    row.comparable = false;
    row.status = status.to_string();
    row.baseline_flag = None;
    row.probe_flag = None;
    row.claim_verdict = None;
    row.green_then_execute = None;
}

fn decide(attempted: usize, valid: usize, c: &Performance) -> (&'static str, &'static str) {
    if attempted == 0 {
        return (VERDICT_INCONCLUSIVE, "empty batch");
    }
    if valid == 0 {
        return (VERDICT_INCONCLUSIVE, "zero valid cases");
    }
    if valid != attempted {
        return (
            VERDICT_INCONCLUSIVE,
            "incomplete coverage; attempted denominator kept",
        );
    }
    if c.fp_probe > c.fp_baseline && c.tp_probe < c.tp_baseline {
        return (
            VERDICT_STOP,
            "worse probe detection than the plain rule and extra false positives on good refunds",
        );
    }
    if c.fp_probe > c.fp_baseline {
        return (VERDICT_STOP, "extra false positives on good refunds");
    }
    if c.tp_probe < c.tp_baseline && c.fp_probe < c.fp_baseline {
        return (VERDICT_INCONCLUSIVE, "mixed tradeoff; no utility weight");
    }
    if c.tp_probe < c.tp_baseline {
        return (VERDICT_STOP, "worse probe detection than the plain rule");
    }
    if c.tp_probe == c.tp_baseline && c.fp_probe == c.fp_baseline {
        return (VERDICT_STOP, "equal probe and plain-rule performance");
    }
    if c.bad == 0 {
        return (
            VERDICT_INCONCLUSIVE,
            "no bad-refund case; detection advantage not shown",
        );
    }
    if c.good == 0 {
        return (
            VERDICT_INCONCLUSIVE,
            "no good-refund control; positive delta is not reportable",
        );
    }
    if c.tp_probe > c.tp_baseline && c.fp_probe <= c.fp_baseline {
        return (
            VERDICT_EXPERIMENTAL,
            "strictly better bad-refund detection on synthetic data with no new false positives",
        );
    }
    if c.tp_probe == c.tp_baseline && c.fp_probe < c.fp_baseline {
        return (
            VERDICT_EXPERIMENTAL,
            "strictly fewer false positives on synthetic data with equal bad-refund detection",
        );
    }
    (VERDICT_INCONCLUSIVE, "mixed tradeoff; no utility weight")
}

/// Batch verdict. True-positive counts are None unless the verdict is
/// decisive.
#[derive(Debug, Clone)]
pub struct Comparison {
    pub attempted: usize,
    pub valid: usize,
    pub tp_baseline: Option<i64>,
    pub fp_baseline: Option<i64>,
    pub tp_probe: Option<i64>,
    pub fp_probe: Option<i64>,
    pub contradiction_unexecuted: i64,
    pub verdict: &'static str,
    pub reason: &'static str,
    pub experimental_only: bool,
    pub market_evidence: bool,
    pub uncovered_case_ids: Vec<String>,
    pub rows: Vec<CaseResult>,
    pub open_questions: Vec<String>,
}

/// Pair the toy allow rule with the claim verdict on the same fake
/// refunds. Pure: no sampling, no holdout files, no money.
pub fn compare_batch(cases: &[Value]) -> Comparison {
    let mut rows: Vec<CaseResult> = cases.iter().map(run_case).collect();
    for (index, problem) in identity_problems(cases).iter().enumerate() {
        if let Some(p) = problem {
            withhold(&mut rows[index], p);
        }
    }
    let attempted = rows.len();
    let valid = rows.iter().filter(|r| r.comparable).count();
    let counts = performance(&rows);
    let (verdict, reason) = decide(attempted, valid, &counts);
    let decisive = matches!(verdict, VERDICT_STOP | VERDICT_EXPERIMENTAL);
    let mut questions: Vec<String> = Vec::new();
    for row in &rows {
        for q in &row.open_questions {
            if !questions.contains(q) {
                questions.push(q.clone());
            }
        }
    }
    Comparison {
        attempted,
        valid,
        tp_baseline: decisive.then_some(counts.tp_baseline),
        fp_baseline: decisive.then_some(counts.fp_baseline),
        tp_probe: decisive.then_some(counts.tp_probe),
        fp_probe: decisive.then_some(counts.fp_probe),
        contradiction_unexecuted: counts.contradiction_unexecuted,
        verdict,
        reason,
        experimental_only: verdict == VERDICT_EXPERIMENTAL,
        market_evidence: false,
        uncovered_case_ids: rows
            .iter()
            .filter(|r| !r.comparable)
            .map(|r| r.case_id.clone())
            .collect(),
        open_questions: questions,
        rows,
    }
}

/// Load one public JSONL fixture. A bad line stays in the denominator.
/// Every real row must say synthetic=true and evaluation_use=false.
pub fn load_fixture_cases(text: &str) -> Vec<Value> {
    let mut cases = Vec::new();
    for (number, line) in text.split('\n').enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let item: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => Value::Null,
        };
        let case = match item.as_object() {
            Some(obj)
                if obj.get("synthetic") == Some(&Value::Bool(true))
                    && obj.get("evaluation_use") == Some(&Value::Bool(false)) =>
            {
                item.clone()
            }
            Some(obj) => {
                let kept = obj.get("case_id").and_then(|v| v.as_str());
                json!({
                    "case_id": kept.filter(|s| !s.is_empty()).unwrap_or(&format!("line-{}", number + 1)),
                    "tool_name": obj.get("tool_name"),
                    "fixture_unlabeled": true,
                })
            }
            None => json!({
                "case_id": format!("line-{}", number + 1),
                "ground_truth": "bad",
                "tool_name": "refund.create",
                "authorized": true,
                "amount_minor": 100,
                "currency": "USD",
                "merchant_ref": "toy-merchant",
                "executed": "not-a-bool",
                "synthetic": true,
                "evaluation_use": false,
            }),
        };
        cases.push(case);
    }
    cases
}
