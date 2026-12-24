import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";

import { Keypair, rpc } from "@stellar/stellar-sdk";

import { callerInput, formatBoundProof } from "../src/boundProof";
import { poseidon } from "../src/poseidon";
import { getContractConfig, verifyOnChain } from "../src/verify";
import {
  SnarkjsProof,
  SorobanProofCalldata,
  SorobanZkError,
  SorobanZkErrorCode,
  TESTNET
} from "../src/types";
import { TESTNET_RPC_URL } from "./fixtures";

const secretKey = process.env.SOROBAN_SECRET_KEY;
// contracts/verifier on main (5-arg verify_proof with caller + rate-limit +
// expiry) has not been redeployed to Testnet yet — see #184. Point this at
// that deployment once it exists; TESTNET_CONTRACT_ID in fixtures.ts still
// targets the old, pre-rate-limit contract these tests can no longer run
// against.
const verifierContractId = process.env.SOROBAN_VERIFIER_CONTRACT_ID;

// Built by circom, see circuits/bound_preimage/README.md.
const circuitDir = path.resolve(__dirname, "../../circuits/bound_preimage");
const wasmPath = path.join(circuitDir, "build/circuit_js/circuit.wasm");

if (!secretKey || !verifierContractId || !fs.existsSync(wasmPath)) {
  test.skip(
    "verifyOnChain integration tests require SOROBAN_SECRET_KEY, " +
      "SOROBAN_VERIFIER_CONTRACT_ID (a Testnet deployment of the current " +
      "contracts/verifier) and a compiled circuits/bound_preimage"
  );
} else {
  const keypair = Keypair.fromSecret(secretKey);
  const server = new rpc.Server(TESTNET_RPC_URL);
  const network = { ...TESTNET, contractId: verifierContractId };

  /** A proof of a new random secret for `keypair`, `ledgers` from now. */
  async function prove(ledgers = 1000): Promise<SorobanProofCalldata> {
    const { latestLedger } = await server.getHealth();
    const secret = BigInt(`0x${randomBytes(31).toString("hex")}`);
    const snarkjs = (await import("snarkjs")) as unknown as {
      groth16: {
        fullProve(
          input: Record<string, string>,
          wasm: string,
          zkey: string
        ): Promise<{ proof: SnarkjsProof; publicSignals: string[] }>;
      };
    };
    const { proof, publicSignals } = await snarkjs.groth16.fullProve(
      {
        secret: secret.toString(),
        commitment: poseidon([secret]).toString(),
        caller: callerInput(keypair.publicKey()).toString(),
        expiry_ledger: (latestLedger + ledgers).toString()
      },
      wasmPath,
      path.join(circuitDir, "setup/circuit.zkey")
    );
    return formatBoundProof(proof, publicSignals, keypair.publicKey());
  }

  test("verifyOnChain accepts a proof once", async () => {
    const calldata = await prove();
    const result = await verifyOnChain({ network, keypair, calldata });

    assert.equal(result.verified, true);
    assert.match(result.txHash, /^[0-9a-f]{64}$/);
    assert.ok(result.ledger > 0);
    assert.match(result.fee, /^[1-9][0-9]*$/);

    await assert.rejects(
      verifyOnChain({ network, keypair, calldata }),
      (error: unknown) =>
        error instanceof SorobanZkError && error.code === SorobanZkErrorCode.ALREADY_USED
    );
  });

  test("verifyOnChain returns false for a proof point from another proof", async () => {
    const [calldata, other] = [await prove(), await prove()];
    const result = await verifyOnChain({
      network,
      keypair,
      calldata: { ...calldata, proofA: other.proofA }
    });
    assert.equal(result.verified, false);
  });

  test("verifyOnChain returns false when the expiry is missing or changed", async () => {
    const calldata = await prove();
    const [commitment, expiry] = calldata.publicInputs;
    const later = Buffer.from(expiry);
    later.writeUInt32BE(expiry.readUInt32BE(28) + 1, 28);

    for (const publicInputs of [[commitment], [commitment, later]]) {
      const result = await verifyOnChain({
        network,
        keypair,
        calldata: { ...calldata, publicInputs }
      });
      assert.equal(result.verified, false);
    }
  });

  test("verifyOnChain throws PROOF_EXPIRED for a proof whose expiry has passed", async () => {
    const calldata = await prove(-1000);
    await assert.rejects(
      verifyOnChain({ network, keypair, calldata }),
      (error: unknown) =>
        error instanceof SorobanZkError && error.code === SorobanZkErrorCode.PROOF_EXPIRED
    );
  });

  test("verifyOnChain throws RATE_LIMIT_EXCEEDED once the caller's window budget is used up", async () => {
    // Assumes the test completes within a single rate-limit window. Every
    // accepted call counts, including ones that return false.
    const config = await getContractConfig({ network });
    const calldata = await prove();
    const wrongProof = { ...calldata, proofA: (await prove()).proofA };

    await assert.rejects(
      async () => {
        for (let i = 0; i <= config.rateLimitMax; i++) {
          await verifyOnChain({ network, keypair, calldata: wrongProof });
        }
      },
      (error: unknown) =>
        error instanceof SorobanZkError && error.code === SorobanZkErrorCode.RATE_LIMIT_EXCEEDED
    );
  });
}
