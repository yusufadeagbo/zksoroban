/**
 * Makes a real Groth16 proof with the installed snarkjs and checks it against
 * the committed verification key. The other tests here only calculate
 * witnesses or verify saved proofs, so a snarkjs update that broke proving
 * would otherwise pass CI.
 */

const path = require("path");
const fs = require("fs");
const os = require("os");
const assert = require("assert");
const { execFileSync } = require("child_process");
const snarkjs = require("snarkjs");

const REPO_ROOT = path.join(__dirname, "..", "..");
const CIRCUIT_DIR = path.join(REPO_ROOT, "circuits", "poseidon_preimage");

describe("proving with snarkjs", function () {
  this.timeout(120000);

  let buildDir;
  let result;

  before(async function () {
    buildDir = fs.mkdtempSync(path.join(os.tmpdir(), "zksoroban-prove-"));
    execFileSync("circom", [
      path.join(CIRCUIT_DIR, "circuit.circom"),
      "--wasm",
      "-o",
      buildDir,
      "-l",
      path.join(REPO_ROOT, "node_modules"),
    ]);
    result = await snarkjs.groth16.fullProve(
      require(path.join(CIRCUIT_DIR, "input_example.json")),
      path.join(buildDir, "circuit_js", "circuit.wasm"),
      path.join(CIRCUIT_DIR, "setup", "circuit.zkey"),
    );
  });

  after(async () => {
    fs.rmSync(buildDir, { recursive: true, force: true });
    if (globalThis.curve_bn128) await globalThis.curve_bn128.terminate();
  });

  const vk = require(path.join(CIRCUIT_DIR, "setup", "verification_key.json"));

  it("makes a proof that verifies", async () => {
    const { proof, publicSignals } = result;
    assert.strictEqual(await snarkjs.groth16.verify(vk, publicSignals, proof), true);
  });

  it("makes a proof that fails with a different public signal", async () => {
    assert.strictEqual(await snarkjs.groth16.verify(vk, ["7"], result.proof), false);
  });
});
