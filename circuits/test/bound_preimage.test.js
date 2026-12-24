/**
 * Tests for circuits/bound_preimage/circuit.circom: the commitment check, and
 * that a proof can't be moved to another caller or expiry.
 */

const path = require("path");
const assert = require("assert");
const wasm_tester = require("circom_tester").wasm;
const { buildPoseidon } = require("circomlibjs");
const snarkjs = require("snarkjs");

const REPO_ROOT = path.join(__dirname, "..", "..");
const CIRCUIT_DIR = path.join(REPO_ROOT, "circuits", "bound_preimage");

describe("bound_preimage circuit", function () {
  this.timeout(120000);

  let circuit;
  let commitment;

  before(async function () {
    circuit = await wasm_tester(path.join(CIRCUIT_DIR, "circuit.circom"), {
      include: [path.join(REPO_ROOT, "node_modules")],
    });
    const poseidon = await buildPoseidon();
    commitment = poseidon.F.toString(poseidon([12345n]));
  });

  it("accepts the committed example input", async () => {
    const input = require(path.join(CIRCUIT_DIR, "input_example.json"));
    const w = await circuit.calculateWitness(input, true);
    await circuit.checkConstraints(w);
  });

  it("rejects a wrong secret", async () => {
    const input = { secret: "12346", commitment, caller: "1", expiry_ledger: "1000" };
    await assert.rejects(circuit.calculateWitness(input, true), /Assert Failed/);
  });

  describe("proof fixture", () => {
    const vk = require(path.join(CIRCUIT_DIR, "setup", "verification_key.json"));
    const proof = require(path.join(CIRCUIT_DIR, "fixtures", "proof.json"));
    const signals = require(path.join(CIRCUIT_DIR, "fixtures", "public.json"));

    after(async () => {
      if (globalThis.curve_bn128) await globalThis.curve_bn128.terminate();
    });

    it("verifies", async () => {
      assert.strictEqual(await snarkjs.groth16.verify(vk, signals, proof), true);
    });

    for (const [index, name] of ["commitment", "caller", "expiry_ledger"].entries()) {
      it(`does not verify with a different ${name}`, async () => {
        const changed = [...signals];
        changed[index] = (BigInt(changed[index]) + 1n).toString();
        assert.strictEqual(await snarkjs.groth16.verify(vk, changed, proof), false);
      });
    }
  });
});
