// sdk/src/verifyOffChain.ts
import { SnarkjsProof, SorobanZkError, SorobanZkErrorCode, VerificationKey } from "./types.js";

interface SnarkjsModule {
  groth16: {
    verify(
      verificationKey: VerificationKey,
      publicSignals: string[],
      proof: SnarkjsProof
    ): Promise<boolean>;
  };
}

/**
 * Verify a Groth16 proof locally with snarkjs — no RPC endpoint, transaction,
 * or network access, so this works offline and in a browser bundle.
 *
 * This checks the same equation the contract checks, but it is not proof
 * that the contract accepted the proof: a `true` here means the proof is
 * valid for `verificationKey`, nothing about caller auth, rate limits, or
 * expiry. Use {@link verifyOnChain} or {@link verifyViaRegistry} when the
 * on-chain answer is what matters.
 *
 * snarkjs is loaded with a lazy dynamic `import()` so bundlers can drop this
 * module from code paths that never call it.
 *
 * Throws {@link SorobanZkError} with code `INVALID_PROOF_FORMAT` for a proof
 * or verifying key that is not Groth16, or `INVALID_PUBLIC_INPUT` when
 * `publicSignals` is not an array.
 *
 * @example
 * ```ts
 * const vk = JSON.parse(fs.readFileSync("circuit/verification_key.json", "utf8"));
 * const ok = await verifyOffChain(proof, publicSignals, vk);
 * ```
 */
export async function verifyOffChain(
  proof: SnarkjsProof,
  publicSignals: string[],
  verificationKey: VerificationKey
): Promise<boolean> {
  if (!proof || typeof proof !== "object" || proof.protocol !== "groth16") {
    throw new SorobanZkError(
      "proof must be a Groth16 snarkjs proof object",
      SorobanZkErrorCode.INVALID_PROOF_FORMAT
    );
  }

  if (
    !Array.isArray(proof.pi_a) ||
    !Array.isArray(proof.pi_b) ||
    !Array.isArray(proof.pi_c)
  ) {
    throw new SorobanZkError(
      "proof is missing required Groth16 coordinates (pi_a, pi_b, pi_c)",
      SorobanZkErrorCode.INVALID_PROOF_FORMAT
    );
  }

  if (!Array.isArray(publicSignals)) {
    throw new SorobanZkError(
      "publicSignals must be an array of field element strings",
      SorobanZkErrorCode.INVALID_PUBLIC_INPUT
    );
  }

  if (
    !verificationKey ||
    typeof verificationKey !== "object" ||
    verificationKey.protocol !== "groth16"
  ) {
    throw new SorobanZkError(
      "verificationKey must be a Groth16 verification key object",
      SorobanZkErrorCode.INVALID_PROOF_FORMAT
    );
  }

  // Loaded lazily (rather than at module scope) so that bundlers can
  // tree-shake this entire module — and its snarkjs/ffjavascript dependency
  // graph — out of consumers that never call verifyOffChain.
  const snarkjs: SnarkjsModule = await import("snarkjs");
  return Boolean(await snarkjs.groth16.verify(verificationKey, publicSignals, proof));
}
