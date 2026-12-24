/**
 * Tests for circuits/hash_chain/circuit.circom: constraint checks with
 * circom_tester.
 */

const path = require("path");
const assert = require("assert");
const wasm_tester = require("circom_tester").wasm;
const { buildPoseidon } = require("circomlibjs");

const REPO_ROOT = path.join(__dirname, "..");
const CIRCUIT_DIR = path.join(REPO_ROOT, "hash_chain");

describe("hash_chain circuit", function () {
  this.timeout(120000);

  let circuit;
  let poseidon;
  let F;

  before(async function () {
    circuit = await wasm_tester(path.join(CIRCUIT_DIR, "circuit.circom"), {
      include: [path.join(REPO_ROOT, "..", "node_modules")]
    });
    poseidon = await buildPoseidon();
    F = poseidon.F;
  });

  function computeChain(seed, n = 10) {
    let current = seed;
    for (let i = 0; i < n; i++) {
      current = poseidon([current]);
    }
    return F.toString(current);
  }

  it("accepts the committed example input", async () => {
    const example = require(path.join(CIRCUIT_DIR, "input_example.json"));
    const w = await circuit.calculateWitness(example, true);
    await circuit.checkConstraints(w);
  });

  it("accepts a computed 10-step chain for a custom seed", async () => {
    const seed = 999n;
    const chainOutput = computeChain(seed, 10);
    const w = await circuit.calculateWitness(
      {
        seed: seed.toString(),
        chain_output: chainOutput
      },
      true
    );
    await circuit.checkConstraints(w);
  });

  it("rejects a wrong chain output for a given seed", async () => {
    const seed = 123456789n;
    await assert.rejects(
      circuit.calculateWitness(
        {
          seed: seed.toString(),
          chain_output: "999999999"
        },
        true
      ),
      /Assert Failed/
    );
  });
});
