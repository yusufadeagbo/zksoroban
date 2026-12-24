# Auditing Circom Circuits

How to review a circuit for soundness bugs: cases where a false statement can still be proven. Use it when you write a circuit or review a PR that touches one. There's a [checklist](#checklist) at the end to paste into the PR.

The example commands were run with circom 2.2.3 and snarkjs 0.7.6.

## What You Are Looking For

A circuit does two separate jobs:

- **Computing.** The generated WebAssembly program fills in every signal. `<--` only does this.
- **Constraining.** The R1CS equations say which values are acceptable. `===` only does this. `<==` does both.

The verifier only knows about the constraints. A dishonest prover doesn't have to run your WebAssembly at all. They can fill in the signals with any values they like, and if the equations hold, the proof is valid.

A signal is **under-constrained** when the equations allow a value the author didn't intend. Normal tests won't show it, because they use the honest program, which always picks the intended value.

So for every signal, ask: *if I wanted to cheat, what else could I put here?*

## How to Review a Circuit

1. **Write down the statement in one sentence.** "I know a `secret` whose Poseidon hash is `commitment`." You are checking the constraints against this, not against the code's comments.
2. **List the inputs and who picks them.** The prover picks every private input. Public inputs are only safe if the contract or application checks them.
3. **Compile with `--inspect`** and explain every warning:

   ```bash
   circom circuit.circom --r1cs --wasm --sym --inspect -l ../../node_modules
   ```

4. **Look at every `<--` and `-->`.** Each one needs constraints nearby that leave only one possible value.

   ```bash
   grep -nE -- '<--|-->' circuit.circom
   ```

5. **Read the constraints themselves.** On a small circuit you can go through all of them:

   ```bash
   snarkjs r1cs print circuit.r1cs circuit.sym
   ```

   For a large one, do this to each small template separately.

6. **Read the templates you include**, especially the assumptions they make about their inputs.
7. **Try to cheat.** Change a witness by hand and see if it still passes, as in the [worked example](#worked-example).

`--inspect` is useful but limited. It notices signals that appear in *no* constraint. It can't tell you that the constraints you have are too weak, and it says nothing about the worked example below.

## Common Bug Patterns

### 1. Assigning without constraining

```circom
template Square() {
    signal input a;
    signal output b;
    b <-- a * a;    // computed, but nothing enforces it
}
```

The prover can set `b` to anything. This one `--inspect` does catch:

```text
warning[T3002]: Consider using <== instead of <-- to add the corresponding constraint.
warning[CA01]: In template "Square()": Local signal b does not appear in any constraint
```

**Fix:** `b <== a * a;`. Keep `<--` for things that can't be written as a constraint, like division, and add a `===` that checks the result.

### 2. Forgetting one of the constraints

A value may need two equations, and with only one of them the circuit still works for honest provers. The classic case is a zero check that proves "if it's zero, output 1" but not "if it's not zero, output 0". The [worked example](#worked-example) goes through it.

**Fix:** for each output, check both directions. Can it be 1 when it should be 0? Can it be 0 when it should be 1?

### 3. Ignoring a component's output

```circom
component lt = LessThan(8);
lt.in[0] <== x;
lt.in[1] <== 100;
// lt.out is never used, so x can be 100 or more
```

`LessThan` doesn't reject anything. It reports the answer in `out`, and you have to act on it. `--inspect` says:

```text
warning[CA02]: In template "InRange()": Subcomponent input/output signal lt.out does not appear in any constraint of the father component
```

**Fix:** `lt.out === 1;`. If you really don't need an output, say why in a comment.

### 4. Missing range checks before a comparison

```circom
component lt = LessThan(8);
lt.in[0] <== x;      // nothing says x fits in 8 bits
lt.in[1] <== 100;
lt.out === 1;
```

Field elements have no natural "less than", so circomlib's `LessThan(n)` works by splitting a difference into bits. Its answer only means something if both inputs already fit in `n` bits. A value just below the field modulus acts like a small negative number, and passes as "less than 100".

**Fix:** limit the input first, then compare:

```circom
component bits = Num2Bits(8);
bits.in <== x;
```

`circuits/range_proof` does this for `secret` by checking its 64 bits before comparing.

### 5. Bits and selectors that aren't forced to be 0 or 1

```circom
signal input selector;          // meant to be 0 or 1
out <== a + selector * (b - a); // selector = 7 gives something else entirely
```

A signal called `selector` or `bit` is still a full field element. The prover can use any value to mix `a` and `b` into whatever they need.

**Fix:** `selector * (selector - 1) === 0;`. See `DualMux` in `circuits/merkle_inclusion` and `active[i]` in `circuits/threshold_2of3`.

### 6. Bit decompositions with more than one answer

```circom
component bits = Num2Bits(254);
bits.in <== x;
```

254 bits can hold numbers larger than the field modulus. For a small `x`, the bits of `x` and the bits of `x + modulus` both add up to the same field element, so the prover can choose between them. That matters if you hash the bits, compare them or use them as a path.

**Fix:** use `Num2Bits_strict()` for a full field element, or fewer bits when the value is known to be small.

### 7. Public inputs that aren't tied to anything

```circom
signal input recipient;   // public, but never used in the circuit
```

If a public input isn't in any constraint, the proof doesn't commit to it, and someone could take a valid proof and swap in another value.

**Fix:** use it in at least one constraint. `circuits/threshold_2of3` squares `messageHash` for this reason:

```circom
signal mhSquared;
mhSquared <== messageHash * messageHash;
```

## Worked Example

This circuit should output 1 when `in` is zero and 0 otherwise. It has a deliberate bug. Save it as `iszero.circom`:

```circom
pragma circom 2.1.9;

template IsZero() {
    signal input in;
    signal output out;
    signal inv;

    inv <-- in != 0 ? 1 / in : 0;
    out <== 1 - in * inv;
}

component main {public [in]} = IsZero();
```

### It looks fine

```bash
circom iszero.circom --r1cs --wasm --sym --inspect
echo '{"in": "5"}' > input.json
node iszero_js/generate_witness.js iszero_js/iszero.wasm input.json honest.wtns
snarkjs wtns export json honest.wtns honest.json
```

There are no warnings, and `honest.json` contains the right answer, `out` = 0:

```text
["1", "0", "5", "8755297148735710088898562298102910035419345760166413737479281674630323398247"]
```

The order comes from `iszero.sym`: index 0 is always 1, then `out`, `in` and `inv`.

### Finding it

There is a `<--`, so step 4 says to look for the constraints around it:

```bash
snarkjs r1cs print iszero.r1cs iszero.sym
```

```text
[INFO]  snarkJS: [ main.in ] * [ main.inv ] - [ 1 +21888242871839275222246405745257275088548364400416034343698204186575808495616main.out ] = 0
```

The large number is just -1 in this field, so this reads `in * inv = 1 - out`. That's the only rule, and nothing says `inv` really is the inverse of `in`. With `in` = 5, a prover can choose `inv` = 0, and then `out` has to be 1.

### Proving it's real

Save this as `forge.js`. It overwrites chosen values in a witness file:

```js
// node forge.js in.wtns out.wtns index=value [index=value ...]
const fs = require("fs");
const [src, dst, ...edits] = process.argv.slice(2);
const buf = fs.readFileSync(src);
// The witness values are the last thing in the file, 32 bytes each, little-endian.
const count = buf.readUInt32LE(24 + 4 + 32);
const start = buf.length - count * 32;
for (const edit of edits) {
  const [index, value] = edit.split("=");
  const hex = BigInt(value).toString(16).padStart(64, "0");
  Buffer.from(hex, "hex").reverse().copy(buf, start + Number(index) * 32);
}
fs.writeFileSync(dst, buf);
```

Set `out` to 1 and `inv` to 0, leaving `in` at 5:

```bash
node forge.js honest.wtns forged.wtns 1=1 3=0
snarkjs wtns check iszero.r1cs forged.wtns
```

```text
[INFO]  snarkJS: WITNESS IS CORRECT
```

The circuit has accepted "5 is zero". Anything relying on this check could be bypassed.

### Fixing it

Add the missing rule, that `in` and `out` can't both be non-zero:

```circom
    out <== 1 - in * inv;
    in * out === 0;
```

Compile again, make the honest witness again, and repeat the forgery. The honest one still passes and the forged one doesn't:

```text
[WARN]  snarkJS: ··· aborting checking process at constraint 1
[WARN]  snarkJS: WITNESS IS NOT CORRECT
```

This is how circomlib's own `IsZero` is written. Use it instead of writing your own.

## Audit of `poseidon_preimage`

The circuit, in full:

```circom
template PoseidonPreimage() {
    signal input secret;
    signal input commitment;

    component hash = Poseidon(1);
    hash.inputs[0] <== secret;

    commitment === hash.out;
}

component main {public [commitment]} = PoseidonPreimage();
```

**Statement:** I know a `secret` such that `Poseidon(secret) == commitment`.

| Check | Finding | Verdict |
|---|---|---|
| `--inspect` warnings | None. | **OK** |
| `<--` or `-->` | None in the circuit, and none in circomlib's `poseidon.circom`. | **OK** |
| Private inputs | `secret` goes into the hash with `<==`. Any field element is a valid secret, so it needs no range check. | **OK** |
| Public inputs | `commitment` is tied to the hash output by `===`, so changing it breaks the proof. | **OK** |
| Component outputs | `hash.out` is the only output and it is used. | **OK** |
| Selectors, bits, comparisons | None used. | **N/A** |
| Tests for false statements | `circuits/test/poseidon_preimage.test.js` checks that wrong commitments are rejected. | **OK** |

**No under-constrained signals found.** The circuit has 415 constraints (216 non-linear, 199 linear).

These points are outside the circuit, but matter if you build on it:

- **Easy secrets can be guessed.** `Poseidon(secret)` has no random salt, so if the secret is a PIN or a date, anyone can hash every option and compare. Use a large random secret.
- **A proof doesn't say who made it.** Neither the submitter nor the expiry ledger is part of the circuit. If someone gets a copy of a proof before it is used, the proof itself doesn't stop them from submitting it. [`bound_preimage`](../circuits/bound_preimage/README.md) adds both. See [security-model.md](security-model.md).
- **The same commitment can be written two ways.** `soroban-sdk` reduces public inputs into the field, so `commitment` and `commitment + modulus` are different bytes that mean the same value to the pairing check. An application that uses the raw bytes to recognise a commitment should require the reduced form. The SDK already refuses values above the modulus.
- **The setup files are for Testnet only.** A sound circuit doesn't help if the setup behind it can't be trusted.

This was a manual review following the steps above, not a formal verification or a professional audit. Redo it if the circuit or the circomlib version changes.

## Checklist

Copy this into any PR that adds or changes a circuit, in the same style as [security.md](security.md):

```markdown
### Circuit audit

Statement proven, in one sentence:

| # | Check | Finding | Verdict |
|---|---|---|---|
| 1 | Every `--inspect` warning is fixed or explained | | |
| 2 | Every `<--` / `-->` has constraints that allow only one value | | |
| 3 | Every output is constrained in both directions | | |
| 4 | Every component output is used, or a comment says why not | | |
| 5 | Inputs to comparisons are range-checked first | | |
| 6 | Bits and selectors are forced to be 0 or 1 | | |
| 7 | Full-size bit decompositions use the strict version | | |
| 8 | Every public input is in at least one constraint | | |
| 9 | Assumptions of included templates are met | | |
| 10 | Tests include false statements that must be rejected | | |
| 11 | A hand-edited witness was tried and rejected | | |
| 12 | Setup files were regenerated if the circuit changed | | |
```
