//! CI regression guard for `verify_proof`'s instruction cost — see
//! zksoroban#74 and `docs/performance.md`'s "CI Cost Regression Check"
//! section for the full write-up of why this measures things the way it
//! does.
//!
//! This registers the *compiled* `contracts/verifier` wasm (not the
//! native Rust contract type `contracts/verifier/src/tests.rs` uses) via
//! `Env::register(wasm_bytes, ..)`, so the reported cost includes real
//! wasm-interpretation overhead, not just the host-function costs a
//! native-Rust test registration would measure. Requires the wasm to
//! already be built:
//!
//! ```sh
//! stellar contract build --manifest-path contracts/verifier/Cargo.toml
//! cargo test --manifest-path contracts/verifier/Cargo.toml --test cost_regression
//! ```
//!
//! `make verifier-cost-check` runs both steps together;
//! `make update-verifier-cost-baseline` does the same but rewrites
//! `baseline-cost.json` with the freshly-measured count instead of
//! comparing against it.

use soroban_sdk::testutils::{Address as _, Ledger as _};
use soroban_sdk::{vec, Address, Bytes, BytesN, Env};
use zksoroban_verifier::{VerifierContractClient, VerifyingKey};

#[path = "../testdata/proofs.rs"]
#[allow(dead_code)]
mod proofs;
use proofs::*;

const WASM_PATH_HINT: &str =
    "contracts/verifier/target/wasm32v1-none/release/zksoroban_verifier.wasm";

/// __constructor's vk_update_delay argument (zksoroban#46) — this test
/// never proposes or executes a VK update, so the value doesn't affect
/// what's being measured here; any valid u32 works.
const VK_UPDATE_DELAY: u32 = 50;

/// The 32-byte, all-`0xff`-suffixed public input `read_expiry_ledger`
/// decodes as `expiry_ledger = u32::MAX` — i.e. "never expires" for any
/// ledger sequence this test could plausibly set. See
/// `contracts/verifier/src/lib.rs`'s `read_expiry_ledger`.
fn never_expires(env: &Env) -> BytesN<32> {
    let mut arr = [0u8; 32];
    arr[28..].copy_from_slice(&u32::MAX.to_be_bytes());
    BytesN::from_array(env, &arr)
}

fn fixture_vk(env: &Env) -> VerifyingKey {
    VerifyingKey {
        alpha: BytesN::from_array(env, &VK_ALPHA_G1),
        beta: BytesN::from_array(env, &VK_BETA_G2),
        gamma: BytesN::from_array(env, &VK_GAMMA_G2),
        delta: BytesN::from_array(env, &VK_DELTA_G2),
        ic: vec![
            env,
            BytesN::from_array(env, &VK_IC_G1[0]),
            BytesN::from_array(env, &VK_IC_G1[1]),
            BytesN::from_array(env, &VK_IC_G1[2]),
            BytesN::from_array(env, &VK_IC_G1[3]),
        ],
    }
}

fn built_wasm() -> std::vec::Vec<u8> {
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    let repo_root = std::path::Path::new(manifest_dir)
        .parent()
        .and_then(std::path::Path::parent)
        .expect("contracts/verifier is two directories below the repo root");
    let wasm_path = repo_root.join(WASM_PATH_HINT);

    std::fs::read(&wasm_path).unwrap_or_else(|err| {
        panic!(
            "could not read {} ({err}) -- build it first:\n  \
             stellar contract build --manifest-path contracts/verifier/Cargo.toml",
            wasm_path.display()
        )
    })
}

struct Baseline {
    instructions: u64,
}

fn baseline_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("baseline-cost.json")
}

fn read_baseline() -> Baseline {
    let path = baseline_path();
    let contents = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("could not read {} ({err})", path.display()));
    let json: serde_json::Value = serde_json::from_str(&contents)
        .unwrap_or_else(|err| panic!("{} is not valid JSON ({err})", path.display()));
    let instructions = json
        .get("instructions")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or_else(|| {
            panic!(
                "{} is missing an integer \"instructions\" field",
                path.display()
            )
        });
    Baseline { instructions }
}

fn write_baseline(instructions: u64) {
    let path = baseline_path();
    let json = serde_json::json!({
        "instructions": instructions,
        "description": "CPU instructions verify_proof costs against the bound_preimage fixture in contracts/verifier/tests/cost_regression.rs, run through the real compiled wasm. Update via `make update-verifier-cost-baseline` -- see docs/performance.md.",
    });
    std::fs::write(&path, serde_json::to_string_pretty(&json).unwrap() + "\n")
        .unwrap_or_else(|err| panic!("could not write {} ({err})", path.display()));
}

/// Ten percent over baseline is a regression per zksoroban#74's
/// acceptance criteria. Anything at or under that is fine, including a
/// genuine improvement -- this test only ever fails upward.
const MAX_REGRESSION_FRACTION: f64 = 0.10;

#[test]
fn verify_proof_instruction_cost_within_baseline() {
    let wasm = built_wasm();

    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.sequence_number = 100);

    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        wasm.as_slice(),
        (admin, 1_000_000u32, 100u32, vk, VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);
    let caller = Address::from_str(&env, CALLER_A);

    let public_inputs = vec![
        &env,
        BytesN::from_array(&env, &VALID_PUBLIC_INPUT),
        never_expires(&env),
    ];

    env.cost_estimate().budget().reset_unlimited();
    let verified = client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs,
    );
    assert!(
        verified,
        "the fixture proof must actually verify, or this measures a rejection path instead of the real one"
    );

    let actual = env.cost_estimate().budget().cpu_instruction_cost();

    if std::env::var_os("UPDATE_COST_BASELINE").is_some() {
        write_baseline(actual);
        std::println!(
            "wrote {} instructions to {}",
            actual,
            baseline_path().display()
        );
        return;
    }

    let baseline = read_baseline();
    let max_allowed = (baseline.instructions as f64 * (1.0 + MAX_REGRESSION_FRACTION)) as u64;
    let delta = actual as i64 - baseline.instructions as i64;
    let delta_pct = delta as f64 / baseline.instructions as f64 * 100.0;

    assert!(
        actual <= max_allowed,
        "verify_proof instruction cost regressed by more than {:.0}%:\n  \
         baseline:    {} instructions\n  \
         actual:      {} instructions\n  \
         delta:       {:+} instructions ({:+.1}%)\n  \
         max allowed: {} instructions (baseline + {:.0}%)\n\n\
         If this regression is expected (e.g. a deliberate tradeoff), update the \
         baseline with `make update-verifier-cost-baseline` and explain why in the PR.",
        MAX_REGRESSION_FRACTION * 100.0,
        baseline.instructions,
        actual,
        delta,
        delta_pct,
        max_allowed,
        MAX_REGRESSION_FRACTION * 100.0,
    );
}
