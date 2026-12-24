#!/usr/bin/env node
/**
 * Testnet proof verification benchmark.
 *
 * Submits N proofs via the SDK's verifyOnChain, collects fee/latency per call,
 * and writes a CSV file plus prints a summary table (min, median, p95, max).
 *
 * Required env vars:
 *   SOROBAN_SECRET_KEY            - funded Testnet secret key
 *   SOROBAN_VERIFIER_CONTRACT_ID  - deployed contracts/verifier instance
 *
 * Optional env vars:
 *   BENCH_N                       - number of calls (default 20)
 *   BENCH_OUTPUT_CSV              - output CSV path (default ./bench-results.csv)
 *   BENCH_RPC_URL                 - RPC endpoint (default Testnet)
 */

import { Keypair, rpc } from "@stellar/stellar-sdk";
import {
  callerInput,
  formatBoundProof,
  poseidon,
  verifyOnChain,
  TESTNET
} from "../sdk/dist/index.mjs";
import * as snarkjs from "snarkjs";
import * as fs from "node:fs";
import { fileURLToPath } from "node:url";

const secretKey = process.env.SOROBAN_SECRET_KEY;
const contractId = process.env.SOROBAN_VERIFIER_CONTRACT_ID;
const n = parseInt(process.env.BENCH_N || "20", 10);
const rpcUrl = process.env.BENCH_RPC_URL || TESTNET.rpcUrl;
const outputCsvPath = process.env.BENCH_OUTPUT_CSV || "./bench-results.csv";
const network = { ...TESTNET, rpcUrl, contractId };

if (!secretKey) {
  console.error("SOROBAN_SECRET_KEY is required");
  process.exit(1);
}
if (!contractId) {
  console.error("SOROBAN_VERIFIER_CONTRACT_ID is required");
  process.exit(1);
}

const keypair = Keypair.fromSecret(secretKey);
const server = new rpc.Server(rpcUrl);

// Each proof works once, for one account, so every call needs its own.
const circuitDir = fileURLToPath(new URL("../circuits/bound_preimage", import.meta.url));
const wasmPath = `${circuitDir}/build/circuit_js/circuit.wasm`;
if (!fs.existsSync(wasmPath)) {
  console.error("Compile circuits/bound_preimage first, see its README");
  process.exit(1);
}

async function proveFresh(secret, expiryLedger) {
  const { proof, publicSignals } = await snarkjs.groth16.fullProve(
    {
      secret: secret.toString(),
      commitment: poseidon([secret]).toString(),
      caller: callerInput(keypair.publicKey()).toString(),
      expiry_ledger: expiryLedger.toString()
    },
    wasmPath,
    `${circuitDir}/setup/circuit.zkey`
  );
  return formatBoundProof(proof, publicSignals);
}

const results = [];
for (let i = 0; i < n; i++) {
  // Fetch a fresh expiry ledger each iteration so proofs don't expire mid-benchmark.
  const { latestLedger } = await server.getHealth();
  const expiryLedger = latestLedger + 10000;

  const calldata = await proveFresh(BigInt(i + 1), expiryLedger);

  const start = Date.now();
  const result = await verifyOnChain({
    network,
    keypair,
    calldata
  });
  const latencyMs = Date.now() - start;

  results.push({
    txHash: result.txHash,
    ledger: result.ledger,
    fee: result.fee,
    latencyMs
  });

  console.log(
    `[${i + 1}/${n}] tx=${result.txHash.slice(0, 12)}... ` +
    `ledger=${result.ledger} fee=${result.fee} stroops latency=${latencyMs}ms`
  );
}

// Write CSV
const csvBody = results
  .map((r) => `${r.txHash},${r.ledger},${r.fee},${r.latencyMs}`)
  .join("\n") + "\n";
fs.writeFileSync(outputCsvPath, "tx_hash,ledger,fee,latency_ms\n" + csvBody);

// Summary
const latencies = results.map((r) => r.latencyMs).sort((a, b) => a - b);
const fees = results.map((r) => parseInt(r.fee, 10)).sort((a, b) => a - b);

function percentile(arr, p) {
  const idx = Math.ceil(arr.length * p) - 1;
  return arr[Math.max(0, idx)];
}

console.log("\n=== Benchmark Summary ===");
console.log(`Total calls:        ${results.length}`);
console.log(`Latency (ms):`);
console.log(`  min:              ${latencies[0]}`);
console.log(`  median (p50):     ${percentile(latencies, 0.5)}`);
console.log(`  p95:              ${percentile(latencies, 0.95)}`);
console.log(`  max:              ${latencies[latencies.length - 1]}`);
console.log(`Fee (stroops):`);
console.log(`  min:              ${fees[0]}`);
console.log(`  median (p50):     ${percentile(fees, 0.5)}`);
console.log(`  p95:              ${percentile(fees, 0.95)}`);
console.log(`  max:              ${fees[fees.length - 1]}`);
console.log(`\nResults written to ${outputCsvPath}`);
process.exit(0); // snarkjs keeps its worker threads open
