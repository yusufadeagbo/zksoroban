# Hash Chain Circuit

This circuit proves that a final value is the result of applying Poseidon $N$ times ($N=10$ by default) to an initial secret seed, without revealing the intermediate hashes or the seed.

## Use Cases

- **Verifiable Delay Functions (VDFs) / Time-Locked Commitments**: Prove that a long sequential computation was faithfully performed.
- **Sequential Proofs**: Prove knowledge of an initial state in a chain of state transitions.

## Inputs

- **Private input**: `seed` (the starting secret)
- **Public input**: `chain_output` (the final hash after 10 applications of Poseidon)

## How to Change N

To change the chain length $N$:
1. Edit `circuits/hash_chain/circuit.circom` and change the template instantiation at the bottom:
   ```circom
   component main {public [chain_output]} = HashChain(NEW_N);
   ```
2. Update your test scripts and input examples to match the new chain length.

## Constraint Count Implications

Each Poseidon(1) application in Circom requires roughly 40 to 60 non-linear constraints (depending on S-box optimization). For $N = 10$, the total constraint count scales linearly:
- Non-linear constraints: $\approx 500 - 600$
- Linear constraints: $\approx 600 - 700$
- Total constraints scale as $\mathcal{O}(N)$.
