/**
 * Tests for bound_preimage proofs, the kind contracts/verifier accepts.
 */
import assert from "node:assert/strict";
import test from "node:test";

import { Keypair, rpc, scValToNative, xdr } from "@stellar/stellar-sdk";
import * as stellarSdk from "@stellar/stellar-sdk";

import { callerInput, formatBoundProof } from "../src/boundProof";
import {
  ProofBundle,
  SorobanZkError,
  SorobanZkErrorCode,
  TESTNET,
  ZkInputError
} from "../src/types";
import { estimateVerifyFee, verifyOnChain } from "../src/verify";
import {
  InvokeTransaction,
  StubbableRpc,
  VALID_PUBLIC_SIGNALS,
  VALID_SNARKJS_PROOF
} from "./fixtures";

const KEYPAIR = Keypair.fromRawEd25519Seed(Buffer.alloc(32, 7));
const OTHER = Keypair.fromRawEd25519Seed(Buffer.alloc(32, 8));
const EXPIRY = 5000;
const SIGNALS = [
  ...VALID_PUBLIC_SIGNALS,
  callerInput(KEYPAIR.publicKey()).toString(),
  EXPIRY.toString()
];
const BUNDLE: ProofBundle = {
  proof: VALID_SNARKJS_PROOF,
  publicSignals: SIGNALS,
  circuit: "bound_preimage",
  generatedAt: "2026-12-25T00:00:00.000Z",
  networkPassphrase: TESTNET.networkPassphrase
};

/** Runs `fn` against a stub that records the contract arguments. */
async function captureArgs(fn: () => Promise<unknown>): Promise<xdr.ScVal[]> {
  let args: xdr.ScVal[] = [];
  const capture = (tx: InvokeTransaction): void => {
    args = tx.operations[0].func.invokeContract.args;
  };
  const target = stellarSdk.rpc as StubbableRpc;
  const original = target.Server;
  target.Server = function () {
    return {
      getNetwork: async () => ({ passphrase: TESTNET.networkPassphrase }),
      getAccount: async (id: string) => new stellarSdk.Account(id, "0"),
      simulateTransaction: async (tx: InvokeTransaction) => {
        capture(tx);
        return { minResourceFee: "100", transactionData: "", events: [], latestLedger: 1 };
      },
      prepareTransaction: async (tx: InvokeTransaction) => {
        capture(tx);
        return tx;
      },
      sendTransaction: async () => ({ status: "PENDING", hash: "a".repeat(64) }),
      getTransaction: async () => ({
        status: rpc.Api.GetTransactionStatus.SUCCESS,
        txHash: "a".repeat(64),
        ledger: 1,
        returnValue: xdr.ScVal.scvBool(true),
        resultXdr: new xdr.TransactionResult({
          feeCharged: xdr.Int64.fromString("100"),
          result: xdr.TransactionResultResult.txSuccess([]),
          ext: xdr.TransactionResultExt.v0()
        })
      })
    };
  };
  try {
    await fn();
  } finally {
    target.Server = original;
  }
  return args;
}

test("callerInput matches the caller value in the contract's test proofs", () => {
  // CALLER_A in contracts/verifier/testdata/proofs.rs.
  assert.equal(
    callerInput("CAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQC526"),
    8985599241231410297899692325827576722507820941911768857094786836382071285170n
  );
});

test("formatBoundProof sends the commitment and expiry but not the caller", () => {
  const calldata = formatBoundProof(VALID_SNARKJS_PROOF, SIGNALS, KEYPAIR.publicKey());
  assert.equal(calldata.publicInputs.length, 2);
  assert.equal(
    BigInt(`0x${calldata.publicInputs[0].toString("hex")}`).toString(),
    VALID_PUBLIC_SIGNALS[0]
  );
  assert.equal(calldata.publicInputs[1].readUInt32BE(28), EXPIRY);
});

test("formatBoundProof rejects a proof made for another caller", () => {
  assert.throws(
    () => formatBoundProof(VALID_SNARKJS_PROOF, SIGNALS, OTHER.publicKey()),
    (err: unknown) => err instanceof ZkInputError && err.field === "publicSignals[1]"
  );
});

test("formatBoundProof rejects proofs from an unbound circuit", () => {
  assert.throws(
    () => formatBoundProof(VALID_SNARKJS_PROOF, VALID_PUBLIC_SIGNALS),
    (err: unknown) =>
      err instanceof SorobanZkError && err.code === SorobanZkErrorCode.INVALID_PUBLIC_INPUT
  );
});

test("formatBoundProof rejects an expiry that isn't a u32", () => {
  assert.throws(
    () => formatBoundProof(VALID_SNARKJS_PROOF, [SIGNALS[0], SIGNALS[1], "4294967296"]),
    (err: unknown) => err instanceof ZkInputError && err.field === "publicSignals[2]"
  );
});

for (const [name, call] of [
  ["verifyOnChain", verifyOnChain],
  ["estimateVerifyFee", estimateVerifyFee]
] as const) {
  test(`${name} sends a bundle's commitment and expiry`, async () => {
    const args = await captureArgs(() =>
      call({ network: TESTNET, keypair: KEYPAIR, bundle: BUNDLE })
    );
    const inputs = scValToNative(args[4]) as Uint8Array[];
    assert.equal(inputs.length, 2);
    assert.equal(Buffer.from(inputs[1]).readUInt32BE(28), EXPIRY);
  });

  test(`${name} rejects a bundle made for another account`, async () => {
    await assert.rejects(
      call({ network: TESTNET, keypair: OTHER, bundle: BUNDLE }),
      (err: unknown) => err instanceof ZkInputError
    );
  });
}
