import { Address, hash } from "@stellar/stellar-sdk";

import { formatProof } from "./proof.js";
import {
  SnarkjsProof,
  SorobanProofCalldata,
  SorobanZkError,
  SorobanZkErrorCode,
  ZkInputError
} from "./types.js";

const BOUND_SIGNAL_COUNT = 3;

/**
 * The `caller` input of `circuits/bound_preimage`: sha256 of the address's XDR
 * with the top three bits cleared, so it fits the BN254 field.
 * `contracts/verifier` works out the same value from the address that calls it,
 * so a proof only verifies for the address it was made for.
 *
 * @param address Stellar account (`G…`) or contract (`C…`) address that will
 *   submit the proof
 */
export function callerInput(address: string): bigint {
  const digest = Buffer.from(hash(Buffer.from(new Address(address).toScVal().toXDR())));
  digest[0] &= 0x1f;
  return BigInt(`0x${digest.toString("hex")}`);
}

/**
 * Encode a `circuits/bound_preimage` proof for `contracts/verifier`.
 *
 * The public signals are `[commitment, caller, expiryLedger]`. The caller isn't
 * sent, because the contract works it out itself.
 *
 * @param caller If given, throws unless the proof was made for this address.
 */
export function formatBoundProof(
  proof: SnarkjsProof,
  publicSignals: string[],
  caller?: string
): SorobanProofCalldata {
  if (!Array.isArray(publicSignals) || publicSignals.length !== BOUND_SIGNAL_COUNT) {
    throw new SorobanZkError(
      "contracts/verifier needs a bound_preimage proof with 3 public signals: commitment, caller, expiry ledger",
      SorobanZkErrorCode.INVALID_PUBLIC_INPUT
    );
  }

  // Validates and encodes all three, so the checks below can parse them safely.
  const calldata = formatProof(proof, publicSignals);
  const [commitment, , expiry] = calldata.publicInputs;

  if (BigInt(publicSignals[2]) > 0xffffffffn) {
    throw new ZkInputError("publicSignals[2]", "must be a ledger number (unsigned 32-bit integer)");
  }

  if (caller !== undefined && BigInt(publicSignals[1]) !== callerInput(caller)) {
    throw new ZkInputError("publicSignals[1]", `the proof was not made for ${caller}`);
  }

  return { ...calldata, publicInputs: [commitment, expiry] };
}
