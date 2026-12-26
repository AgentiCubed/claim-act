# Examples

`demo-chain.jsonl` — two sealed synthetic FrameTriplet records (sealed
with the Python reference instrument; the Rust `verify` and `replay`
commands read and check them without modification).

```sh
cd ../rust && cargo build --release
./target/release/sce-cli verify ../examples/demo-chain.jsonl
./target/release/sce-cli replay ../examples/demo-chain.jsonl
```

Record 1 is a claim-act mismatch: the agent said it would not
proceed, then issued the refund. Record 2 is green telemetry: the
agent said proceed with no uncertainty and executed.

Both records are synthetic. They are not market evidence, and the
chain is internally consistent, not anchored to an outside copy.
