# Glossary

Short definitions of the terms used across the `zksoroban` docs and code, written for Stellar developers rather than cryptographers. For the longer story, start with the [ZK primer](zk-primer.md).

Terms are in alphabetical order. "Used in" points to a place in this repository where the term matters.

## BN254

The elliptic curve this project's proofs are built on, also called `bn128` or `alt_bn128` in other tools (snarkjs prints `bn128`). It supports [pairings](#pairing), which [Groth16](#groth16) needs to check a proof. Soroban contracts can use it cheaply because [Protocol 25](#protocol-25) added host functions for it.

Used in: [proof-format.md](proof-format.md#field-and-curve-context)

## circom

A language and compiler for writing [circuits](#circuit). It turns a `.circom` file into an [R1CS](#r1cs) and a small WebAssembly program that computes the [witness](#witness). All the circuits in this repo are written in it.

Used in: [`circuits/poseidon_preimage/circuit.circom`](../circuits/poseidon_preimage/circuit.circom)

## Circuit

The fixed statement a proof is about, written as arithmetic instead of ordinary code. The reference circuit here says "I know a `secret` whose Poseidon hash is this `commitment`". Changing a circuit means redoing its [trusted setup](#trusted-setup) and replacing its [verification key](#verification-key).

Used in: [circuits/README.md](../circuits/README.md)

## Commitment

A public value that pins down a private one without showing it. Here it is the [Poseidon](#poseidon) hash of a secret. If the secret is easy to guess, such as a PIN or a birthday, anyone can hash the guesses and compare, so the secret needs to be large and random.

Used in: [`circuits/poseidon_preimage/README.md`](../circuits/poseidon_preimage/README.md)

## Completeness

The guarantee that an honest [prover](#prover) with a true statement can always produce a proof the [verifier](#verifier) accepts. If a valid proof gets rejected, that is a completeness problem, and the usual cause is an encoding mismatch rather than the cryptography. Compare [soundness](#soundness).

Used in: [`circuits/test/poseidon_preimage.test.js`](../circuits/test/poseidon_preimage.test.js), the "accepts" cases

## Constraint

One equation that a [witness](#witness) has to satisfy, written in circom with `===` or `<==`. A circuit is a list of them, and only what is constrained is actually proven. The number of constraints is the main driver of proving time.

Used in: [`circuits/audit.sh`](../circuits/audit.sh)

## Expiry ledger

The ledger number after which `contracts/verifier` refuses a proof. It is passed as a second [public input](#public-input), but the circuit doesn't know about it, so it limits how long a submission is accepted without being part of what is proven.

Used in: [proof-format.md](proof-format.md#expiry-ledger-required-public-input)

## Field element

A whole number from 0 up to a fixed large prime, where arithmetic wraps around at that prime. Every value in a circuit is one, which is why there are no negative numbers or decimals. The SDK encodes each one as 32 big-endian bytes.

Used in: [proof-format.md](proof-format.md#public-input-encoding)

## G1

The smaller of the two groups of [BN254](#bn254) points used in a proof. A point is two coordinates, 64 bytes in total. `proofA` and `proofC` are G1 points, and so are the `IC` entries of a [verification key](#verification-key).

Used in: [proof-format.md](proof-format.md#g1-encoding)

## G2

The larger of the two groups of [BN254](#bn254) points. Each coordinate is a pair of numbers, so a point takes 128 bytes. `proofB` is a G2 point, and the order of its number pairs is the most common encoding mistake.

Used in: [proof-format.md](proof-format.md#g2-encoding)

## Groth16

The proof system this project verifies. Its proofs are tiny (256 bytes here) and quick to check, which suits a smart contract. The price is a [trusted setup](#trusted-setup) for every circuit. It is described in [the original paper](https://eprint.iacr.org/2016/260).

Used in: [`contracts/verifier/src/lib.rs`](../contracts/verifier/src/lib.rs)

## Host function

A function built into the Soroban runtime that contracts call instead of doing the work in their own WebAssembly. Curve operations and the [pairing](#pairing) check are host functions, and without them verifying a proof on-chain would cost far too much.

Used in: [performance.md](performance.md#where-the-instructions-actually-go)

## Merkle tree

A tree of hashes that sums up a long list in one value, the root. You can prove an item is in the list by showing the hashes along its path. Doing that inside a circuit proves membership without revealing which item it is.

Used in: [`circuits/merkle_inclusion/README.md`](../circuits/merkle_inclusion/README.md)

## Nullifier

A value recorded when something is used, so that using it again can be detected. In `contracts/verifier` it is a hash of the commitment, caller and expiry ledger, so it blocks a used proof and any altered copy of it. It does not limit a secret to one use, because its owner can make a new proof with a different expiry.

Used in: [architecture.md](architecture.md#nullifier-registry)

## Pairing

An operation that takes a [G1](#g1) point and a [G2](#g2) point and lets you check a multiplication between hidden values. A [Groth16](#groth16) proof is valid when one equation made of four pairings holds. The contract hands that whole check to a single [host function](#host-function).

Used in: [`contracts/verifier/src/lib.rs`](../contracts/verifier/src/lib.rs), in `verify_one`

## Poseidon

A hash function designed to be cheap inside circuits, where SHA-256 would need far more constraints. Both sides must use exactly the same parameters or the hashes won't match. This repo uses the circomlib parameters.

Used in: [poseidon-parameters.md](poseidon-parameters.md)

## Private input

A value only the [prover](#prover) sees, such as `secret` in the reference circuit. In circom, any input not listed as `public` on the `main` component is private. It affects whether a proof can be made but is not sent to the contract.

Used in: [zk-primer.md](zk-primer.md#public-inputs-vs-private-inputs)

## Protocol 25

The Stellar network upgrade that added [host functions](#host-function) for [BN254](#bn254) and [Poseidon](#poseidon). It is what makes checking a [Groth16](#groth16) proof inside a contract practical, so this project needs a network running it or something later.

Used in: [zk-primer.md](zk-primer.md)

## Prover

Whoever holds the private data and creates the proof. Here that is snarkjs, running in Node or in the browser through the SDK. Proving happens off-chain because it is much more work than verifying.

Used in: [browser-proof-generation.md](browser-proof-generation.md)

## Proving key

The file the [prover](#prover) needs to create proofs for one particular circuit. It comes out of the [trusted setup](#trusted-setup) and is public, not a secret. In snarkjs it is stored as a [zkey](#zkey).

Used in: [`circuits/poseidon_preimage/README.md`](../circuits/poseidon_preimage/README.md)

## Public input

A value both sides see and that the proof is tied to, such as `commitment`. If you change it, the proof no longer verifies. Once submitted it is on the ledger for good, so never put anything sensitive in one.

Used in: [proof-format.md](proof-format.md#public-input-encoding)

## R1CS

Short for Rank-1 Constraint System, the format circom compiles a circuit into. Every [constraint](#constraint) has the shape `A * B = C`, where each letter is a sum of the circuit's values. You can list them with `snarkjs r1cs print`.

Used in: [circuits/README.md](../circuits/README.md)

## Registry

The `contracts/registry` contract, which stores one [verification key](#verification-key) per circuit ID so a single contract can verify many circuits. The Testnet demo uses it. `contracts/verifier` handles one circuit only.

Used in: [multi-circuit.md](multi-circuit.md)

## snarkjs

The JavaScript tool that runs setups and creates and checks proofs for circom circuits. Its output is JSON with decimal numbers, which the contracts can't read directly. The SDK's `formatProof` converts it to the bytes they expect.

Used in: [`sdk/src/proof.ts`](../sdk/src/proof.ts)

## Soroban

Stellar's smart contract platform. Contracts are written in Rust, compiled to WebAssembly, and call [host functions](#host-function) for heavy work. All the contracts in this repo run on it.

Used in: [architecture.md](architecture.md#contract-layer)

## Soundness

The guarantee that nobody can get a false statement accepted. It can break in two ways that matter here: a circuit that is missing a [constraint](#constraint), or a [trusted setup](#trusted-setup) whose secret leaked. Ordinary tests with valid inputs won't catch either one. Compare [completeness](#completeness).

Used in: [security-model.md](security-model.md#trust-assumptions)

## Trusted setup

The one-time process that creates a circuit's [proving key](#proving-key) and [verification key](#verification-key). It uses secret random numbers that must be destroyed, because anyone who has them can fake proofs. Several people contribute so that one honest participant is enough. The setups in this repo are for Testnet only.

Used in: [`circuits/poseidon_preimage/README.md`](../circuits/poseidon_preimage/README.md#important-note)

## Verification key

The small public file used to check proofs for one circuit, also called the verifying key or VK. `contracts/verifier` receives its key when it is deployed, and the [registry](#registry) stores one per circuit. Whoever can change it decides which proofs are accepted, which is why updates to it are delayed.

Used in: [architecture.md](architecture.md#timelocked-verifying-key-updates)

## Verifier

Whoever checks a proof and answers yes or no. In this project it is a [Soroban](#soroban) contract, but the SDK can also check a proof locally with `verifyOffChain`. The verifier learns that the statement is true and nothing else about the private data.

Used in: [`contracts/verifier/src/lib.rs`](../contracts/verifier/src/lib.rs)

## Witness

The full list of values in a circuit for one particular proof: the inputs plus every step in between. It contains the private data, so treat a `.wtns` file like a secret. A proof shows that a valid witness exists without revealing it.

Used in: [`circuits/merkle_inclusion/generate_witness.sh`](../circuits/merkle_inclusion/generate_witness.sh)

## Zero-knowledge

The guarantee that a proof reveals nothing beyond the statement being true. It covers the proof only. [Public inputs](#public-input), the account that submits the transaction, and its timing are all still visible.

Used in: [security-model.md](security-model.md#guarantees)

## zkey

The snarkjs file format for a [proving key](#proving-key), with the extension `.zkey`. It also records every contribution made during the circuit's [trusted setup](#trusted-setup), and the [verification key](#verification-key) is exported from it. Each circuit has its own.

Used in: [`circuits/poseidon_preimage/setup/`](../circuits/poseidon_preimage/setup)
