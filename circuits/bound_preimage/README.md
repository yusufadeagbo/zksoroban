# Bound Preimage Circuit

This circuit proves knowledge of a secret behind a commitment, for one caller and until one ledger. `contracts/verifier` accepts proofs from this circuit.

```text
Poseidon(secret) == commitment
```

## Inputs

Private:

- `secret`

Public, in this order:

- `commitment`: `Poseidon(secret)`
- `caller`: the account or contract that will submit the proof, as a number. Use the SDK's `callerInput(address)`
- `expiry_ledger`: the last ledger the proof is accepted on

## Why the Caller and Expiry Are Included

[`poseidon_preimage`](../poseidon_preimage/README.md) proves only the first part. Submitted proofs are public, so anyone could copy one and send it as their own, or give it a later expiry.

Here both values are part of what is proven. Changing either one makes the proof invalid. The contract works out `caller` from the address that authorized the call, so nobody can claim to be someone else.

The circuit doesn't check anything about `caller` or `expiry_ledger`. It only squares them, so that the compiler keeps them as part of the proof. Checking that the expiry hasn't passed is the contract's job.

## Limits

- **Use a large random secret.** `Poseidon(secret)` has no salt, so a PIN or a date can be guessed.
- **The owner can prove again.** With the same secret they can make a new proof with another expiry or account. If something must only happen once per secret, track the commitment in your own contract.
- **The contract address isn't included.** The owner can use one proof on each deployment that shares the verifying key.

## Constraint Count

From `circom`:

```text
non-linear constraints: 218
linear constraints:     199
public inputs:          3
private inputs:         1
wires:                  421
```

Two of them are the squares. The rest is `Poseidon(1)`.

## Files

- `circuit.circom`: the Circom circuit
- `input_example.json`: sample input for a throwaway account
- `setup/circuit.zkey`: testnet-only proving key
- `setup/verification_key.json`: verifying key exported from the same setup
- `fixtures/proof.json`, `fixtures/public.json`: a passing proof for that input

## Compiling

From the repository root:

```bash
npm install
circom circuits/bound_preimage/circuit.circom --r1cs --wasm --sym \
  -o circuits/bound_preimage/build -l node_modules
```

## Trusted Setup

A power-10 powers-of-tau file is large enough. [docs/trusted-setup.md](../../docs/trusted-setup.md) has the steps. After a new setup, regenerate the contract's test proofs with `scripts/gen-verifier-fixtures.cjs`.

## Generating and Verifying a Proof

```bash
cd circuits/bound_preimage
SNARKJS=../../node_modules/.bin/snarkjs

$SNARKJS groth16 fullprove input_example.json build/circuit_js/circuit.wasm setup/circuit.zkey fixtures/proof.json fixtures/public.json
$SNARKJS groth16 verify setup/verification_key.json fixtures/public.json fixtures/proof.json
```

[docs/deployment.md](../../docs/deployment.md#smoke-test) shows how to make one for your own account and submit it.

## Important Note

The files in `setup/` are testnet-only reference artifacts produced by a single-contributor ceremony. They must not be used to back an application handling real value.
