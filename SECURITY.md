# Security Policy

## Scope

claim-act is a REVIEW-ONLY, log-only recording instrument. It makes no
operational claim, and it does not block, authorize, or move money. A
security report about this project concerns the correctness of
recording and verification, not the safety of any production decision
built on it.

## Reporting a vulnerability

Email the maintainer at the security contact listed in the repository
settings. Include a minimal reproducible case. Do not open a public
issue for a vulnerability; wait for a fix before public disclosure, or
coordinate a disclosure date.

## What counts as a security issue here

- A way to make `verify` or `anchor` report **intact** or **anchored**
  for a record set that was modified after sealing
- A way to make `replay` render a state the sealed records do not
  support
- Any divergence between the Rust implementation and the Python
  canonical reference on the same input

## What does not

- "The hash chain cannot prove capture completeness" — that is a
  documented, intended limitation, not a vulnerability. Records are
  hash-chained, replayable audit records with integrity verification;
  chain consistency does not establish capture truth or completeness,
  and a checkpoint held out-of-band is what makes a chain anchored.

## Integrity of this repository

Tags resolve to reviewed revisions; every release build runs the full
test suite before artifacts attach. There is no deployed service
associated with this repository.
