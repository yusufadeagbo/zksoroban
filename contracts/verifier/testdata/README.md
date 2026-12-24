# Contract Test Data

- `proofs.rs`: the verifying key and proofs used by the verifier's tests, made from `circuits/bound_preimage`
- `valid_public_inputs.json`: an older sample input, not used by the tests

Each proof only works for the caller and expiry ledger it was made for, so the tests use two fixed addresses, `CALLER_A` and `CALLER_B`.

`proofs.rs` is generated. If the circuit or its setup changes, rebuild it with [`scripts/gen-verifier-fixtures.cjs`](../../../scripts/gen-verifier-fixtures.cjs), which has the commands at the top.
