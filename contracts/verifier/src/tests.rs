extern crate std;

use super::*;
use soroban_sdk::testutils::storage::Instance as _;
use soroban_sdk::testutils::storage::Persistent as _;
use soroban_sdk::testutils::storage::Temporary as _;
use soroban_sdk::testutils::{Address as _, Events as _, Ledger as _, MockAuth, MockAuthInvoke};
use soroban_sdk::{vec, Address, Bytes, BytesN, Env, Event as _, IntoVal, String, Vec};
use zksoroban_verifier_interface::VerifierClient;

#[path = "../testdata/proofs.rs"]
mod proofs;
use proofs::*;

/// Proofs only work for the caller they were made for, so tests that need a
/// passing proof use these fixed addresses.
fn caller_a(env: &Env) -> Address {
    Address::from_str(env, CALLER_A)
}

fn caller_b(env: &Env) -> Address {
    Address::from_str(env, CALLER_B)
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

/// Used by every test below that doesn't care about the exact
/// `vk_update_delay` value — the propose/execute-timing tests further
/// down set their own delay explicitly instead of using `setup`.
const DEFAULT_VK_UPDATE_DELAY: u32 = 50;

fn setup(max_calls: u32, window_size: u32) -> (Env, Address, VerifierContractClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        VerifierContract,
        (admin.clone(), max_calls, window_size, vk, DEFAULT_VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);
    (env, admin, client)
}

fn expiry_bytes(env: &Env, expiry_ledger: u32) -> BytesN<32> {
    let mut arr = [0u8; 32];
    let be = expiry_ledger.to_be_bytes();
    arr[28] = be[0];
    arr[29] = be[1];
    arr[30] = be[2];
    arr[31] = be[3];
    BytesN::from_array(env, &arr)
}

fn public_inputs_with_expiry(env: &Env, expiry_ledger: u32) -> Vec<BytesN<32>> {
    vec![
        env,
        BytesN::from_array(env, &VALID_PUBLIC_INPUT),
        expiry_bytes(env, expiry_ledger),
    ]
}

fn call_with_expiry(
    env: &Env,
    client: &VerifierContractClient,
    caller: &Address,
    expiry_ledger: u32,
) -> bool {
    let (a, b, c) = match expiry_ledger {
        100 => (VALID_PROOF_A_EXP_100, VALID_PROOF_B_EXP_100, VALID_PROOF_C_EXP_100),
        1000 => (VALID_PROOF_A_EXP_1000, VALID_PROOF_B_EXP_1000, VALID_PROOF_C_EXP_1000),
        u32::MAX => (VALID_PROOF_A, VALID_PROOF_B, VALID_PROOF_C),
        other => panic!("no proof fixture for expiry ledger {other}"),
    };
    client.verify_proof(
        caller,
        &Bytes::from_array(env, &a),
        &Bytes::from_array(env, &b),
        &Bytes::from_array(env, &c),
        &public_inputs_with_expiry(env, expiry_ledger),
    )
}

fn call_valid(env: &Env, client: &VerifierContractClient, caller: &Address) -> bool {
    call_with_expiry(env, client, caller, u32::MAX)
}

/// Same commitment and caller as `call_valid`, but proven for a different
/// expiry (VALID_PROOF_*_1B), so it isn't rejected as a replay.
fn call_valid_1b(env: &Env, client: &VerifierContractClient, caller: &Address) -> bool {
    client.verify_proof(
        caller,
        &Bytes::from_array(env, &VALID_PROOF_A_1B),
        &Bytes::from_array(env, &VALID_PROOF_B_1B),
        &Bytes::from_array(env, &VALID_PROOF_C_1B),
        &public_inputs_with_expiry(env, u32::MAX - 1),
    )
}

/// Same commitment and expiry as `call_valid`, but proven for `caller_b`.
fn call_valid_caller_b(env: &Env, client: &VerifierContractClient, caller: &Address) -> bool {
    client.verify_proof(
        caller,
        &Bytes::from_array(env, &VALID_PROOF_A_CALLER_B),
        &Bytes::from_array(env, &VALID_PROOF_B_CALLER_B),
        &Bytes::from_array(env, &VALID_PROOF_C_CALLER_B),
        &public_inputs_with_expiry(env, u32::MAX),
    )
}

/// A different statement/commitment entirely (VALID_PROOF_*_2, secret =
/// 2) from `call_valid`'s.
fn call_valid_2(env: &Env, client: &VerifierContractClient, caller: &Address) -> bool {
    client.verify_proof(
        caller,
        &Bytes::from_array(env, &VALID_PROOF_A_2),
        &Bytes::from_array(env, &VALID_PROOF_B_2),
        &Bytes::from_array(env, &VALID_PROOF_C_2),
        &vec![
            env,
            BytesN::from_array(env, &VALID_PUBLIC_INPUT_2),
            expiry_bytes(env, u32::MAX),
        ],
    )
}

#[test]
fn version_returns_the_crate_version() {
    let (env, _admin, client) = setup(10, 100);
    assert_eq!(client.version(), String::from_str(&env, env!("CARGO_PKG_VERSION")));
}

#[test]
fn verify_proof_returns_true_for_valid_unexpired_proof() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    assert!(call_with_expiry(&env, &client, &caller, 1000));
}

/// Proves `zksoroban-verifier-interface`'s published `VerifierClient` — the
/// cross-contract interface published for zksoroban#64, generated from
/// `VerifierInterface` rather than from `VerifierContractClient`'s own
/// `#[contractimpl]`-generated client above — actually interoperates with
/// this real, deployed-shape contract and a real proof, not just a
/// structurally-matching stand-in. This is the same setup and fixture
/// `verify_proof_returns_true_for_valid_unexpired_proof` above uses, just
/// invoked through the published interface's client instead.
#[test]
fn published_verifier_client_interoperates_with_the_real_contract() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    let interface_client = VerifierClient::new(&env, &client.address);
    let verified = interface_client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A_EXP_1000),
        &Bytes::from_array(&env, &VALID_PROOF_B_EXP_1000),
        &Bytes::from_array(&env, &VALID_PROOF_C_EXP_1000),
        &public_inputs_with_expiry(&env, 1000),
    );

    assert!(verified);
}

#[test]
fn verify_proof_rejects_expired_proof() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    let result = client.try_verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, 50),
    );

    assert_eq!(result, Err(Ok(Error::ProofExpired)));
}

#[test]
fn verify_proof_accepts_expiry_at_exactly_current_ledger() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    assert!(call_with_expiry(&env, &client, &caller, 100));
}

#[test]
fn verify_proof_returns_false_for_tampered_proof_a() {
    let (env, _admin, client) = setup(10, 100);
    let caller = caller_a(&env);
    let tampered = (-Bn254G1Affine::from_array(&env, &VALID_PROOF_A)).to_array();

    let result = client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &tampered),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );

    assert!(!result);
}

#[test]
fn verify_proof_returns_false_for_wrong_public_input_count() {
    let (env, _admin, client) = setup(10, 100);
    let caller = caller_a(&env);
    let only_commitment = vec![&env, BytesN::from_array(&env, &VALID_PUBLIC_INPUT)];

    let result = client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &only_commitment,
    );

    assert!(!result);
}

#[test]
#[should_panic(expected = "proof_a must be 64 bytes")]
fn verify_proof_panics_on_wrong_proof_a_length() {
    let (env, _admin, client) = setup(10, 100);
    let caller = caller_a(&env);

    client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &[0; 63]),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );
}

#[test]
fn first_call_succeeds() {
    let (env, _admin, client) = setup(1, 100);
    let caller = caller_a(&env);
    assert!(call_valid(&env, &client, &caller));
}

#[test]
fn limit_hit_returns_error() {
    let (env, _admin, client) = setup(2, 100);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));
    assert!(call_valid_1b(&env, &client, &caller));

    // The over-limit call is rejected on the rate limit before the
    // nullifier check runs, so reusing an already-used proof here is
    // fine -- it never reaches AlreadyUsed.
    let third = client.try_verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );

    assert_eq!(third, Err(Ok(Error::RateLimitExceeded)));
}

#[test]
fn window_expiry_resets_counter() {
    let (env, _admin, client) = setup(1, 10);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));

    // Rejected on the rate limit before the nullifier check, so reusing
    // the already-used proof here doesn't matter.
    let exceeded = client.try_verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );
    assert_eq!(exceeded, Err(Ok(Error::RateLimitExceeded)));

    env.ledger().with_mut(|li| {
        li.sequence_number += 11;
    });

    // A fresh proof, not the now-used VALID_PROOF_A -- this call needs to
    // actually succeed to prove the window reset the rate limit.
    assert!(call_valid_1b(&env, &client, &caller));
}

#[test]
fn verification_count_starts_at_zero_for_an_unseen_commitment() {
    let (env, _admin, client) = setup(10, 100);
    let commitment = compute_inputs_hash(&env, &public_inputs_with_expiry(&env, u32::MAX));

    assert_eq!(client.verification_count(&commitment), 0u64);
}

#[test]
fn verify_proof_increments_the_verification_count_for_its_commitment() {
    let (env, _admin, client) = setup(10, 100);
    let caller = caller_a(&env);
    let commitment = compute_inputs_hash(&env, &public_inputs_with_expiry(&env, u32::MAX));

    assert!(call_valid(&env, &client, &caller));
    assert_eq!(client.verification_count(&commitment), 1u64);

    // The same public inputs from another caller are a different statement,
    // not a replay, and increment the same counter.
    assert!(call_valid_caller_b(&env, &client, &caller_b(&env)));
    assert_eq!(client.verification_count(&commitment), 2u64);
}

#[test]
fn verification_count_is_shared_across_different_callers_submitting_the_same_commitment() {
    let (env, _admin, client) = setup(10, 100);
    let caller_a = caller_a(&env);
    let caller_b = caller_b(&env);
    let commitment = compute_inputs_hash(&env, &public_inputs_with_expiry(&env, u32::MAX));

    // Two distinct proofs of the same statement, one per caller -- not
    // the same caller/proof pair replayed.
    assert!(call_valid(&env, &client, &caller_a));
    assert!(call_valid_caller_b(&env, &client, &caller_b));

    assert_eq!(client.verification_count(&commitment), 2u64);
}

#[test]
fn verification_count_does_not_leak_across_distinct_commitments() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    // Two proofs for two different commitments.
    let public_inputs_1 = vec![
        &env,
        BytesN::from_array(&env, &VALID_PUBLIC_INPUT),
        expiry_bytes(&env, 1000),
    ];
    let public_inputs_2 = vec![
        &env,
        BytesN::from_array(&env, &VALID_PUBLIC_INPUT_2),
        expiry_bytes(&env, u32::MAX),
    ];

    assert!(client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A_EXP_1000),
        &Bytes::from_array(&env, &VALID_PROOF_B_EXP_1000),
        &Bytes::from_array(&env, &VALID_PROOF_C_EXP_1000),
        &public_inputs_1,
    ));
    assert!(client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A_2),
        &Bytes::from_array(&env, &VALID_PROOF_B_2),
        &Bytes::from_array(&env, &VALID_PROOF_C_2),
        &public_inputs_2,
    ));

    let commitment_1 = compute_inputs_hash(&env, &public_inputs_1);
    let commitment_2 = compute_inputs_hash(&env, &public_inputs_2);

    assert_eq!(client.verification_count(&commitment_1), 1u64);
    assert_eq!(client.verification_count(&commitment_2), 1u64);
}

#[test]
fn verification_count_does_not_increment_on_a_failed_verification() {
    let (env, _admin, client) = setup(10, 100);
    let caller = caller_a(&env);
    let tampered = (-Bn254G1Affine::from_array(&env, &VALID_PROOF_A)).to_array();

    let result = client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &tampered),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );
    assert!(!result);

    let commitment = compute_inputs_hash(&env, &public_inputs_with_expiry(&env, u32::MAX));
    assert_eq!(client.verification_count(&commitment), 0u64);
}

#[test]
fn verify_batch_increments_the_verification_count_for_each_item() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let item = valid_batch_item(&env);
    let item_1b = valid_batch_item_1b(&env);

    client.verify_batch(&caller_a(&env), &vec![&env, item.clone(), item_1b.clone()]);

    for item in [item, item_1b] {
        let commitment = compute_inputs_hash(&env, &item.public_inputs);
        assert_eq!(client.verification_count(&commitment), 1u64);
    }
}

#[test]
fn verification_count_lives_in_persistent_storage() {
    let (env, _admin, client) = setup(10, 50);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));

    let commitment = compute_inputs_hash(&env, &public_inputs_with_expiry(&env, u32::MAX));
    let count_key = DataKey::VerificationCount(commitment);

    env.as_contract(&client.address, || {
        assert!(env.storage().persistent().has(&count_key));
        assert!(!env.storage().instance().has(&count_key));
        assert!(!env.storage().temporary().has(&count_key));
    });
}

#[test]
fn verifying_proofs_does_not_grow_instance_storage() {
    // Instance storage is one size-limited entry that every call loads.
    let (env, _admin, client) = setup(10, 100);
    let caller = caller_a(&env);
    let instance_entries =
        || env.as_contract(&client.address, || env.storage().instance().all().len());
    let before = instance_entries();

    assert!(call_valid(&env, &client, &caller));
    assert!(call_valid_1b(&env, &client, &caller));
    assert!(call_valid_2(&env, &client, &caller));

    assert_eq!(instance_entries(), before);
}

#[test]
fn verification_count_persists_across_ledger_advances() {
    let (env, _admin, client) = setup(10, 50);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));

    let commitment = compute_inputs_hash(&env, &public_inputs_with_expiry(&env, u32::MAX));

    env.ledger().with_mut(|li| {
        li.sequence_number += 100;
    });

    assert_eq!(client.verification_count(&commitment), 1u64);
}

#[test]
fn verification_count_is_not_refreshed_by_a_second_call() {
    let (env, _admin, client) = setup(10, 50);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));

    let commitment = compute_inputs_hash(&env, &public_inputs_with_expiry(&env, u32::MAX));

    env.ledger().with_mut(|li| {
        li.sequence_number += 10;
    });
    // The same public inputs from another caller, not a replay --
    // the counter keeps accumulating across ledger advances rather than
    // resetting, which is what this test actually checks.
    assert!(call_valid_caller_b(&env, &client, &caller_b(&env)));

    assert_eq!(client.verification_count(&commitment), 2u64);
}

fn call_count_key(env: &Env, caller: &Address, window_size: u32) -> DataKey {
    let ledger = env.ledger().sequence();
    let window_start = ledger - (ledger % window_size);
    DataKey::CallCount(caller.clone(), window_start)
}

#[test]
fn call_count_lives_in_temporary_storage_with_window_ttl() {
    let (env, _admin, client) = setup(10, 50);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));

    let count_key = call_count_key(&env, &caller, 50);

    env.as_contract(&client.address, || {
        assert!(!env.storage().instance().has(&count_key));
        assert!(env.storage().temporary().has(&count_key));
        assert!(env.storage().temporary().get_ttl(&count_key) >= 50u32);
    });
}

#[test]
fn call_count_entry_is_evicted_once_its_ttl_expires() {
    let (env, _admin, client) = setup(10, 50);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));

    let count_key = call_count_key(&env, &caller, 50);

    env.as_contract(&client.address, || {
        assert!(env.storage().temporary().has(&count_key));
    });

    // This is the actual DoS-prevention property #178 fixes: once an
    // entry's window is well behind the current ledger, the ledger
    // evicts it on its own — nothing keeps it around, unlike the old
    // instance-storage behavior this replaced.
    env.ledger().with_mut(|li| {
        li.sequence_number += 51;
    });

    env.as_contract(&client.address, || {
        assert!(!env.storage().temporary().has(&count_key));
    });
}

#[test]
fn call_count_entry_survives_exactly_through_its_own_window() {
    let (env, _admin, client) = setup(10, 50);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));

    let count_key = call_count_key(&env, &caller, 50);

    // The acceptance criterion is a TTL covering "at least" the
    // rate-limit window — so at ledger +50 (still inside the window
    // the entry was extended to cover) the entry must not have been
    // evicted early. Only +51, tested above, actually crosses it.
    env.ledger().with_mut(|li| {
        li.sequence_number += 50;
    });

    env.as_contract(&client.address, || {
        assert!(
            env.storage().temporary().has(&count_key),
            "TTL must cover at least the full rate-limit window"
        );
    });
}

#[test]
fn call_count_ttl_is_refreshed_by_a_second_call_in_the_same_window() {
    let (env, _admin, client) = setup(10, 50);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));

    let count_key = call_count_key(&env, &caller, 50);
    let ttl_after_first_call = env.as_contract(&client.address, || {
        env.storage().temporary().get_ttl(&count_key)
    });

    // Burn a few ledgers within the same window, then call again — the
    // second call's extend_ttl should push the TTL back out from the
    // new, later ledger, not leave it decaying from the first call.
    env.ledger().with_mut(|li| {
        li.sequence_number += 10;
    });
    // A distinct proof, not a replay of the first call's.
    assert!(call_valid_1b(&env, &client, &caller));

    let ttl_after_second_call = env.as_contract(&client.address, || {
        env.storage().temporary().get_ttl(&count_key)
    });

    assert!(
        ttl_after_second_call >= ttl_after_first_call,
        "a second call in the same window must not shorten the entry's remaining TTL"
    );
}

#[test]
fn stale_instance_storage_call_count_entries_are_ignored() {
    // Simulates exactly the scenario docs/architecture.md's migration note
    // describes: a contract instance deployed before #178's fix has old
    // CallCount(caller, window) entries sitting in instance() storage.
    // Upgrading to this code doesn't rewrite existing storage, so that
    // stale entry is still there — the migration note's claim is that the
    // new code simply never reads or writes it again. This test is that
    // claim, made concrete: a stale instance-storage entry already at the
    // rate limit must not block a call the (correct) temporary-storage
    // counter would otherwise allow.
    let (env, _admin, client) = setup(1, 50);
    let caller = caller_a(&env);
    let count_key = call_count_key(&env, &caller, 50);

    env.as_contract(&client.address, || {
        // max_calls is 1, so a stale count of 1 here would incorrectly
        // block the caller's very next call if the contract still read
        // this location.
        env.storage().instance().set(&count_key, &1u32);
    });

    assert!(
        call_valid(&env, &client, &caller),
        "a stale instance-storage CallCount entry must not affect rate limiting"
    );

    env.as_contract(&client.address, || {
        // The stale entry is untouched, not migrated or cleaned up —
        // exactly as the migration note describes.
        let stale: u32 = env.storage().instance().get(&count_key).unwrap();
        assert_eq!(stale, 1);

        let live: u32 = env.storage().temporary().get(&count_key).unwrap();
        assert_eq!(live, 1);
    });
}

#[test]
fn call_count_storage_does_not_grow_unbounded_across_many_callers_and_windows() {
    // This is #178's actual scenario, at scale: under the old code, every
    // one of these (caller, window) pairs would be a permanent instance-
    // storage entry, making every future call to the contract — from
    // anyone — a little more expensive forever. Under the fix, none of
    // them ever touch instance storage at all.
    const CALLERS: u32 = 20;
    const WINDOWS: u32 = 5;
    const WINDOW_SIZE: u32 = 10;

    let (env, _admin, client) = setup(1000, WINDOW_SIZE);
    let mut keys = std::vec::Vec::new();

    for w in 0..WINDOWS {
        env.ledger().with_mut(|li| {
            li.sequence_number = w * WINDOW_SIZE;
        });

        for _ in 0..CALLERS {
            let caller = Address::generate(&env);
            // This test is purely about CallCount storage, not about
            // verification succeeding -- rate-limit accounting happens
            // before the nullifier check regardless of outcome, so
            // reusing the same proof across all 100 calls (which the
            // nullifier check rejects after the first) doesn't affect
            // what's being asserted below.
            let _ = client.try_verify_proof(
                &caller,
                &Bytes::from_array(&env, &VALID_PROOF_A),
                &Bytes::from_array(&env, &VALID_PROOF_B),
                &Bytes::from_array(&env, &VALID_PROOF_C),
                &public_inputs_with_expiry(&env, u32::MAX),
            );
            keys.push(call_count_key(&env, &caller, WINDOW_SIZE));
        }
    }

    assert_eq!(keys.len(), (CALLERS * WINDOWS) as usize);
    env.as_contract(&client.address, || {
        for key in &keys {
            assert!(
                !env.storage().instance().has(key),
                "a CallCount entry leaked into instance storage"
            );
        }
    });
}

#[test]
fn separate_callers_have_independent_counters() {
    let (env, _admin, client) = setup(1, 100);
    let alice = caller_a(&env);
    let bob = caller_b(&env);

    // Two distinct proofs -- each caller's own call must succeed
    // independently, not just avoid a rate-limit collision.
    assert!(call_valid(&env, &client, &alice));
    assert!(call_valid_caller_b(&env, &client, &bob));
}

#[test]
fn admin_can_update_limits() {
    let (env, _admin, client) = setup(1, 100);

    client.set_limits(&5, &50);

    let limits = client.limits();
    assert_eq!(limits.max_calls, 5);
    assert_eq!(limits.window_size, 50);

    let caller = caller_a(&env);
    assert!(call_valid(&env, &client, &caller));
    assert!(call_valid_1b(&env, &client, &caller));
}

#[test]
fn get_config_returns_initialized_values() {
    let (env, admin, client) = setup(7, 42);

    let config = client.get_config();

    // Admin matches what was passed to __constructor.
    assert_eq!(config.admin, admin);
    // Rate-limit fields reflect the constructor arguments.
    assert_eq!(config.rate_limit_max, 7);
    assert_eq!(config.rate_limit_window, 42);
    // Reflects the constructor's vk_update_delay argument.
    assert_eq!(config.timelock_delay, Some(DEFAULT_VK_UPDATE_DELAY));
    // Not paused by default; still-unimplemented features are zero-valued / absent.
    assert!(!config.paused);
    assert!(config.fee_amount.is_none());
    assert!(config.fee_token.is_none());
    // Allowlisting is implemented but off by default until enabled.
    assert!(!config.allowlist_enabled);
}

#[test]
fn get_config_reflects_updated_limits() {
    let (_env, _admin, client) = setup(1, 10);

    client.set_limits(&20, &200);

    let config = client.get_config();
    assert_eq!(config.rate_limit_max, 20);
    assert_eq!(config.rate_limit_window, 200);
}

#[test]
fn get_config_reflects_allowlist_mode() {
    let (_env, _admin, client) = setup(1, 10);

    assert!(!client.get_config().allowlist_enabled);

    client.set_allowlist_mode(&true);
    assert!(client.get_config().allowlist_enabled);

    client.set_allowlist_mode(&false);
    assert!(!client.get_config().allowlist_enabled);
}

// The tests above all use setup(), which calls env.mock_all_auths() —
// meaning require_auth() succeeds for every address unconditionally,
// including these two negative cases if run through that helper. These
// use a bare Env with no auth mocked at all, so require_auth() genuinely
// has nothing to authorize against and traps.

#[test]
#[should_panic]
fn verify_proof_rejects_call_with_no_authorization() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        VerifierContract,
        (admin, 10u32, 100u32, vk, DEFAULT_VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);
    let caller = caller_a(&env);

    call_valid(&env, &client, &caller);
}

#[test]
#[should_panic]
fn set_limits_rejects_call_with_no_authorization() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        VerifierContract,
        (admin, 10u32, 100u32, vk, DEFAULT_VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);

    client.set_limits(&5, &50);
}

#[test]
fn disabled_mode_allows_anyone() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    assert!(!client.allowlist_enabled());
    assert!(call_valid(&env, &client, &caller));
}

#[test]
fn enabled_mode_blocks_unlisted_caller() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    client.set_allowlist_mode(&true);
    assert!(client.allowlist_enabled());
    assert!(!client.is_allowlisted(&caller));

    let result = client.try_verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );

    assert_eq!(result, Err(Ok(Error::CallerNotAllowed)));
}

#[test]
fn listed_caller_succeeds_when_allowlist_enabled() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    client.set_allowlist_mode(&true);
    client.add_to_allowlist(&caller);
    assert!(client.is_allowlisted(&caller));

    assert!(call_valid(&env, &client, &caller));

    client.remove_from_allowlist(&caller);
    assert!(!client.is_allowlisted(&caller));

    let result = client.try_verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );

    assert_eq!(result, Err(Ok(Error::CallerNotAllowed)));
}

#[test]
#[should_panic]
fn set_allowlist_mode_rejects_call_with_no_authorization() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        VerifierContract,
        (admin, 10u32, 100u32, vk, DEFAULT_VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);

    client.set_allowlist_mode(&true);
}

#[test]
#[should_panic]
fn add_to_allowlist_rejects_call_with_no_authorization() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        VerifierContract,
        (admin, 10u32, 100u32, vk, DEFAULT_VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);
    let user = Address::generate(&env);

    client.add_to_allowlist(&user);
}

#[test]
#[should_panic]
fn remove_from_allowlist_rejects_call_with_no_authorization() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        VerifierContract,
        (admin, 10u32, 100u32, vk, DEFAULT_VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);
    let user = Address::generate(&env);

    client.remove_from_allowlist(&user);
}

#[test]
fn is_paused_defaults_to_false() {
    let (_env, _admin, client) = setup(10, 100);

    assert!(!client.is_paused());
}

#[test]
fn verify_proof_blocked_when_paused() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    client.pause();
    assert!(client.is_paused());

    let result = client.try_verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );

    assert_eq!(result, Err(Ok(Error::ContractPaused)));
}

#[test]
fn verify_batch_blocked_when_paused() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);
    let item = ProofItem {
        proof_a: Bytes::from_array(&env, &VALID_PROOF_A),
        proof_b: Bytes::from_array(&env, &VALID_PROOF_B),
        proof_c: Bytes::from_array(&env, &VALID_PROOF_C),
        public_inputs: public_inputs_with_expiry(&env, u32::MAX),
    };

    client.pause();

    let result = client.try_verify_batch(&caller, &vec![&env, item]);

    assert_eq!(result, Err(Ok(Error::ContractPaused)));
}

#[test]
fn verify_proof_works_after_unpause() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    client.pause();
    client.unpause();
    assert!(!client.is_paused());

    assert!(call_with_expiry(&env, &client, &caller, 1000));
}

#[test]
fn get_config_reflects_paused_state() {
    let (_env, _admin, client) = setup(10, 100);

    assert!(!client.get_config().paused);

    client.pause();
    assert!(client.get_config().paused);

    client.unpause();
    assert!(!client.get_config().paused);
}

#[test]
#[should_panic]
fn pause_rejects_call_with_no_authorization() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        VerifierContract,
        (admin, 10u32, 100u32, vk, DEFAULT_VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);

    client.pause();
}

#[test]
#[should_panic]
fn unpause_rejects_call_with_no_authorization() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        VerifierContract,
        (admin, 10u32, 100u32, vk, DEFAULT_VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);

    client.unpause();
}

// The verify_proof tests above already exercise the storage-backed VK
// path implicitly (there are no more compile-time VK constants to fall
// back to). The tests below exercise the propose_vk_update/
// execute_vk_update timelock directly (zksoroban#46): that a proposal
// is stored with the right effective ledger, that execution is rejected
// before that ledger and permitted at/after it, and that only the admin
// can propose while execution itself is permissionless.

#[test]
fn propose_vk_update_stores_pending_update_with_effective_ledger() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);

    assert!(client.get_pending_vk_update().is_none());

    client.propose_vk_update(&fixture_vk(&env));

    let (_vk, effective_ledger) = client.get_pending_vk_update().unwrap();
    assert_eq!(effective_ledger, 100 + DEFAULT_VK_UPDATE_DELAY);
}

#[test]
fn execute_vk_update_rejects_before_the_effective_ledger() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    client.propose_vk_update(&fixture_vk(&env));

    env.ledger()
        .with_mut(|li| li.sequence_number = 100 + DEFAULT_VK_UPDATE_DELAY - 1);
    let result = client.try_execute_vk_update();

    assert_eq!(result, Err(Ok(Error::TimelockNotElapsed)));
    // Rejected execution leaves the proposal in place, still pending.
    assert!(client.get_pending_vk_update().is_some());
}

#[test]
fn execute_vk_update_succeeds_at_exactly_the_effective_ledger() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    client.propose_vk_update(&fixture_vk(&env));

    env.ledger()
        .with_mut(|li| li.sequence_number = 100 + DEFAULT_VK_UPDATE_DELAY);
    client.execute_vk_update();

    assert!(client.get_pending_vk_update().is_none());
    let caller = caller_a(&env);
    assert!(call_with_expiry(&env, &client, &caller, u32::MAX));
}

#[test]
fn execute_vk_update_succeeds_after_the_effective_ledger() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    client.propose_vk_update(&fixture_vk(&env));

    env.ledger()
        .with_mut(|li| li.sequence_number = 100 + DEFAULT_VK_UPDATE_DELAY + 10);
    client.execute_vk_update();

    assert!(client.get_pending_vk_update().is_none());
    let caller = caller_a(&env);
    assert!(call_with_expiry(&env, &client, &caller, u32::MAX));
}

#[test]
fn execute_vk_update_rejects_when_nothing_is_pending() {
    let (_env, _admin, client) = setup(10, 100);

    let result = client.try_execute_vk_update();

    assert_eq!(result, Err(Ok(Error::NoPendingVkUpdate)));
}

#[test]
fn execute_vk_update_is_permissionless() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    client.propose_vk_update(&fixture_vk(&env));
    env.ledger()
        .with_mut(|li| li.sequence_number = 100 + DEFAULT_VK_UPDATE_DELAY);

    // .mock_auths(&[]) scopes to just this one call, declaring *zero*
    // authorized addresses for it -- overriding setup()'s blanket
    // mock_all_auths() for this invocation only. If execute_vk_update
    // called require_auth() on anything, this call would fail the same
    // way the *_rejects_call_with_no_authorization tests elsewhere do.
    // It doesn't, because execute_vk_update takes no caller argument and
    // never calls require_auth at all.
    client.mock_auths(&[]).execute_vk_update();

    assert!(client.get_pending_vk_update().is_none());
}

#[test]
fn propose_vk_update_rejects_wrong_ic_length() {
    let (env, _admin, client) = setup(10, 100);

    let bad_vk = VerifyingKey {
        alpha: BytesN::from_array(&env, &VK_ALPHA_G1),
        beta: BytesN::from_array(&env, &VK_BETA_G2),
        gamma: BytesN::from_array(&env, &VK_GAMMA_G2),
        delta: BytesN::from_array(&env, &VK_DELTA_G2),
        ic: vec![&env, BytesN::from_array(&env, &VK_IC_G1[0])],
    };

    let result = client.try_propose_vk_update(&bad_vk);
    assert_eq!(result, Err(Ok(Error::InvalidVerifyingKey)));
    assert!(client.get_pending_vk_update().is_none());
}

#[test]
#[should_panic]
fn propose_vk_update_rejects_call_with_no_authorization() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        VerifierContract,
        (admin, 10u32, 100u32, vk, DEFAULT_VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);

    client.propose_vk_update(&fixture_vk(&env));
}

// Replay-protection tests. A nullifier covers what a proof proves (commitment,
// caller and expiry), not the proof's own bytes.

/// Sends a proof after `call_valid` already used the same statement. First
/// checks that it verifies on a fresh contract, so the rejection can only come
/// from the nullifier.
fn assert_already_used(proof_a: &[u8; 64], proof_b: &[u8; 128], commitment: &[u8; 32]) {
    for already_used in [false, true] {
        let (env, _admin, client) = setup(10, 100);
        let caller = caller_a(&env);
        if already_used {
            assert!(call_valid(&env, &client, &caller));
        }

        let result = client.try_verify_proof(
            &caller,
            &Bytes::from_array(&env, proof_a),
            &Bytes::from_array(&env, proof_b),
            &Bytes::from_array(&env, &VALID_PROOF_C),
            &vec![
                &env,
                BytesN::from_array(&env, commitment),
                expiry_bytes(&env, u32::MAX),
            ],
        );
        let expected = if already_used {
            Err(Ok(Error::AlreadyUsed))
        } else {
            Ok(Ok(true))
        };
        assert_eq!(result, expected);
    }
}

#[test]
fn altered_copy_of_a_used_proof_is_rejected() {
    // Made without knowing the secret, see scripts/gen-verifier-fixtures.cjs.
    assert_ne!(ALTERED_PROOF_A, VALID_PROOF_A);
    assert_already_used(&ALTERED_PROOF_A, &ALTERED_PROOF_B, &VALID_PUBLIC_INPUT);
}

#[test]
fn same_commitment_written_differently_is_rejected() {
    // commitment + r is the same field element as commitment.
    const FIELD_MODULUS: [u8; 32] = [
        0x30, 0x64, 0x4e, 0x72, 0xe1, 0x31, 0xa0, 0x29, 0xb8, 0x50, 0x45, 0xb6, 0x81, 0x81, 0x58,
        0x5d, 0x28, 0x33, 0xe8, 0x48, 0x79, 0xb9, 0x70, 0x91, 0x43, 0xe1, 0xf5, 0x93, 0xf0, 0x00,
        0x00, 0x01,
    ];
    let mut aliased = [0u8; 32];
    let mut carry = 0u16;
    for i in (0..32).rev() {
        let sum = VALID_PUBLIC_INPUT[i] as u16 + FIELD_MODULUS[i] as u16 + carry;
        aliased[i] = sum as u8;
        carry = sum >> 8;
    }
    assert_eq!(carry, 0);

    assert_already_used(&VALID_PROOF_A, &VALID_PROOF_B, &aliased);
}

#[test]
fn proof_does_not_work_for_another_caller() {
    let (env, _admin, client) = setup(10, 100);

    // Someone copying the proof can't use it, before or after its owner does,
    // and trying doesn't use it up.
    assert!(!call_valid(&env, &client, &caller_b(&env)));
    assert!(call_valid(&env, &client, &caller_a(&env)));
    assert!(!call_valid(&env, &client, &caller_b(&env)));
}

#[test]
fn proof_does_not_work_with_another_expiry() {
    let (env, _admin, client) = setup(10, 100);

    assert!(!client.verify_proof(
        &caller_a(&env),
        &Bytes::from_array(&env, &VALID_PROOF_A_EXP_1000),
        &Bytes::from_array(&env, &VALID_PROOF_B_EXP_1000),
        &Bytes::from_array(&env, &VALID_PROOF_C_EXP_1000),
        &public_inputs_with_expiry(&env, 5000),
    ));
}

#[test]
fn fresh_proof_is_accepted_and_replay_is_rejected() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));

    let result = client.try_verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );

    assert_eq!(result, Err(Ok(Error::AlreadyUsed)));
}

#[test]
fn two_different_valid_proofs_both_succeed_independently() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    // Two proofs of two entirely different statements (different
    // secrets, different commitments), not just different randomness
    // over the same one.
    assert!(call_valid(&env, &client, &caller));
    assert!(call_valid_2(&env, &client, &caller));
}

#[test]
fn nullifier_check_runs_before_the_pairing_check_so_a_replay_does_not_re_verify() {
    // Same intent as fresh_proof_is_accepted_and_replay_is_rejected, but
    // makes the *ordering* explicit: replaying a real, otherwise-valid
    // proof is rejected as AlreadyUsed, not silently re-accepted as
    // Ok(true) a second time.
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    let first = client.try_verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );
    let second = client.try_verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );

    assert_eq!(first, Ok(Ok(true)));
    assert_eq!(second, Err(Ok(Error::AlreadyUsed)));
}

#[test]
fn replay_via_verify_batch_is_also_rejected() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));

    let item = ProofItem {
        proof_a: Bytes::from_array(&env, &VALID_PROOF_A),
        proof_b: Bytes::from_array(&env, &VALID_PROOF_B),
        proof_c: Bytes::from_array(&env, &VALID_PROOF_C),
        public_inputs: public_inputs_with_expiry(&env, u32::MAX),
    };
    let results = client.verify_batch(&caller, &vec![&env, item]);

    // Unlike verify_proof, verify_batch never fails the whole call for a
    // per-proof rejection (see its doc comment) -- AlreadyUsed collapses
    // to false in the returned vec, same as any other per-proof Err.
    assert_eq!(results, vec![&env, false]);
}

// verification_result event coverage: one test per outcome path that
// actually returns via Ok(...) — wrong input count, malformed expiry
// encoding (folded into the tampered/wrong-input tests below since there's
// no dedicated helper to construct that byte pattern), and the pairing
// check result itself. The allowlist/rate-limit/expiry rejections return
// Err(...) and are deliberately NOT covered here: Soroban rolls back any
// event published during a call that returns Err from a #[contracterror]
// Result, so publishing on those paths would be dead code. See
// verify_proof_emits_no_event_on_err_rejection below for the negative case,
// and docs/architecture.md for the full writeup.

fn expected_inputs_hash(env: &Env, public_inputs: &Vec<BytesN<32>>) -> BytesN<32> {
    let mut bytes = Bytes::new(env);
    for input in public_inputs.iter() {
        bytes.append(&Bytes::from(&input));
    }
    env.crypto().sha256(&bytes).to_bytes()
}

fn assert_single_verification_event(
    env: &Env,
    contract_id: &Address,
    caller: &Address,
    success: bool,
    public_inputs: &Vec<BytesN<32>>,
) {
    let expected = VerificationResult {
        success,
        caller: caller.clone(),
        inputs_hash: expected_inputs_hash(env, public_inputs),
    };
    assert_eq!(
        env.events().all(),
        vec![
            env,
            (contract_id.clone(), expected.topics(env), expected.data(env)),
        ]
    );
}

#[test]
fn verify_proof_emits_event_on_pairing_success() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);
    let public_inputs = public_inputs_with_expiry(&env, 1000);

    let result = client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A_EXP_1000),
        &Bytes::from_array(&env, &VALID_PROOF_B_EXP_1000),
        &Bytes::from_array(&env, &VALID_PROOF_C_EXP_1000),
        &public_inputs,
    );
    assert!(result);

    assert_single_verification_event(&env, &client.address, &caller, true, &public_inputs);
}

#[test]
fn verify_proof_emits_event_on_pairing_failure() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);
    let tampered = (-Bn254G1Affine::from_array(&env, &VALID_PROOF_A_EXP_1000)).to_array();
    let public_inputs = public_inputs_with_expiry(&env, 1000);

    let result = client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &tampered),
        &Bytes::from_array(&env, &VALID_PROOF_B_EXP_1000),
        &Bytes::from_array(&env, &VALID_PROOF_C_EXP_1000),
        &public_inputs,
    );
    assert!(!result);

    assert_single_verification_event(&env, &client.address, &caller, false, &public_inputs);
}

#[test]
fn verify_proof_emits_event_on_wrong_public_input_count() {
    let (env, _admin, client) = setup(10, 100);
    let caller = caller_a(&env);
    let only_commitment = vec![&env, BytesN::from_array(&env, &VALID_PUBLIC_INPUT)];

    let result = client.verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &only_commitment,
    );
    assert!(!result);

    assert_single_verification_event(&env, &client.address, &caller, false, &only_commitment);
}

#[test]
fn verify_proof_emits_no_event_on_err_rejection() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);

    client.set_allowlist_mode(&true);

    let result = client.try_verify_proof(
        &caller,
        &Bytes::from_array(&env, &VALID_PROOF_A),
        &Bytes::from_array(&env, &VALID_PROOF_B),
        &Bytes::from_array(&env, &VALID_PROOF_C),
        &public_inputs_with_expiry(&env, u32::MAX),
    );
    assert_eq!(result, Err(Ok(Error::CallerNotAllowed)));

    assert!(env.events().all().events().is_empty());
}

// Two-step admin transfer and upgrade (#12).

#[test]
fn admin_ownership_handoff_succeeds() {
    let (env, _admin, client) = setup(10, 100);
    let new_admin = Address::generate(&env);

    client.propose_admin(&new_admin);
    assert_eq!(client.pending_admin(), Some(new_admin.clone()));

    client.accept_admin();
    assert_eq!(client.pending_admin(), None);
    assert_eq!(client.get_config().admin, new_admin);
}

#[test]
fn propose_admin_rejects_non_admin_caller() {
    let (env, _admin, client) = setup(10, 100);
    let attacker = Address::generate(&env);
    let new_admin = Address::generate(&env);

    let result = client
        .mock_auths(&[MockAuth {
            address: &attacker,
            invoke: &MockAuthInvoke {
                contract: &client.address,
                fn_name: "propose_admin",
                args: (&new_admin,).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_propose_admin(&new_admin);

    assert!(result.is_err());
    assert_eq!(client.pending_admin(), None);
}

#[test]
fn accept_admin_rejects_non_pending_admin_caller() {
    let (env, _admin, client) = setup(10, 100);
    let new_admin = Address::generate(&env);
    let attacker = Address::generate(&env);

    client.propose_admin(&new_admin);

    let result = client
        .mock_auths(&[MockAuth {
            address: &attacker,
            invoke: &MockAuthInvoke {
                contract: &client.address,
                fn_name: "accept_admin",
                args: ().into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_accept_admin();

    assert!(result.is_err());
    assert_eq!(client.pending_admin(), Some(new_admin));
}

#[test]
fn accept_admin_fails_without_pending_admin() {
    let (_env, _admin, client) = setup(10, 100);

    let result = client.try_accept_admin();
    assert_eq!(result, Err(Ok(Error::NoPendingAdmin)));
}

/// The smallest Wasm module the host accepts: a header plus the metadata
/// section naming the protocol it was built for. Enough to upload and upgrade
/// to without needing a compiled contract.
const MINIMAL_WASM: &[u8] = b"\0asm\x01\0\0\0\
    \x00\x1e\x11contractenvmetav0\
    \0\0\0\0\0\0\0\x1b\0\0\0\0";

#[test]
fn upgrade_succeeds_for_admin() {
    let (env, _admin, client) = setup(10, 100);
    let wasm_hash = env.deployer().upload_contract_wasm(Bytes::from_slice(&env, MINIMAL_WASM));

    client.upgrade(&wasm_hash);
}

#[test]
fn upgrade_rejects_non_admin_caller() {
    let (env, _admin, client) = setup(10, 100);
    let attacker = Address::generate(&env);
    let wasm_hash = env.deployer().upload_contract_wasm(Bytes::from_slice(&env, MINIMAL_WASM));

    let result = client
        .mock_auths(&[MockAuth {
            address: &attacker,
            invoke: &MockAuthInvoke {
                contract: &client.address,
                fn_name: "upgrade",
                args: (&wasm_hash,).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .try_upgrade(&wasm_hash);

    assert!(result.is_err());
}

// Batch verification (#13).

fn valid_batch_item(env: &Env) -> ProofItem {
    ProofItem {
        proof_a: Bytes::from_array(env, &VALID_PROOF_A),
        proof_b: Bytes::from_array(env, &VALID_PROOF_B),
        proof_c: Bytes::from_array(env, &VALID_PROOF_C),
        public_inputs: public_inputs_with_expiry(env, u32::MAX),
    }
}

/// Same commitment as `valid_batch_item`, but proven for a different expiry,
/// so it isn't a replay.
fn valid_batch_item_1b(env: &Env) -> ProofItem {
    ProofItem {
        proof_a: Bytes::from_array(env, &VALID_PROOF_A_1B),
        proof_b: Bytes::from_array(env, &VALID_PROOF_B_1B),
        proof_c: Bytes::from_array(env, &VALID_PROOF_C_1B),
        public_inputs: public_inputs_with_expiry(env, u32::MAX - 1),
    }
}

#[test]
fn verify_batch_returns_results_in_order() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);
    let tampered = (-Bn254G1Affine::from_array(&env, &VALID_PROOF_A)).to_array();

    let valid = valid_batch_item(&env);
    let tampered_item = ProofItem {
        proof_a: Bytes::from_array(&env, &tampered),
        ..valid.clone()
    };
    // A distinct proof, not a replay of `valid` -- the third slot needs
    // its own nullifier to succeed rather than being rejected as reuse.
    let valid_1b = valid_batch_item_1b(&env);

    let results = client.verify_batch(&caller, &vec![&env, valid, tampered_item, valid_1b]);

    assert_eq!(results, vec![&env, true, false, true]);
}

#[test]
fn verify_batch_applies_rate_limit_within_batch() {
    let (env, _admin, client) = setup(2, 100);
    let caller = caller_a(&env);
    let item = valid_batch_item(&env);
    let item_1b = valid_batch_item_1b(&env);

    // Two distinct proofs succeed (consuming the max_calls=2 budget),
    // then a third call -- reusing the first proof is fine here, since
    // it's rejected on the rate limit before the nullifier check ever
    // runs -- hits RateLimitExceeded, which collapses to false.
    let results = client.verify_batch(&caller, &vec![&env, item.clone(), item_1b, item]);

    assert_eq!(results, vec![&env, true, true, false]);
}

#[test]
fn verify_batch_applies_allowlist_per_proof() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);
    client.set_allowlist_mode(&true);
    let item = valid_batch_item(&env);

    let results = client.verify_batch(&caller, &vec![&env, item.clone(), item]);

    assert_eq!(results, vec![&env, false, false]);
}

#[test]
fn verify_batch_emits_one_event_per_item_in_order() {
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);
    let tampered = (-Bn254G1Affine::from_array(&env, &VALID_PROOF_A)).to_array();

    let valid = valid_batch_item(&env);
    let tampered_item = ProofItem {
        proof_a: Bytes::from_array(&env, &tampered),
        ..valid.clone()
    };

    let results = client.verify_batch(&caller, &vec![&env, valid.clone(), tampered_item]);
    assert_eq!(results, vec![&env, true, false]);

    let expected_success = VerificationResult {
        success: true,
        caller: caller.clone(),
        inputs_hash: expected_inputs_hash(&env, &valid.public_inputs),
    };
    let expected_failure = VerificationResult {
        success: false,
        caller: caller.clone(),
        inputs_hash: expected_inputs_hash(&env, &valid.public_inputs),
    };
    assert_eq!(
        env.events().all(),
        vec![
            &env,
            (
                client.address.clone(),
                expected_success.topics(&env),
                expected_success.data(&env),
            ),
            (
                client.address.clone(),
                expected_failure.topics(&env),
                expected_failure.data(&env),
            ),
        ]
    );
}

#[test]
fn verify_batch_emits_event_even_on_err_rejection() {
    // Unlike a single verify_proof call, a per-item Err(...) rejection
    // inside a batch does NOT roll back the batch call itself — verify_batch
    // never returns Err for a per-item reason — so its event survives here,
    // unlike verify_proof_emits_no_event_on_err_rejection above.
    let (env, _admin, client) = setup(10, 100);
    env.ledger().with_mut(|li| li.sequence_number = 100);
    let caller = caller_a(&env);
    client.set_allowlist_mode(&true);
    let item = valid_batch_item(&env);

    let results = client.verify_batch(&caller, &vec![&env, item.clone()]);
    assert_eq!(results, vec![&env, false]);

    assert_single_verification_event(&env, &client.address, &caller, false, &item.public_inputs);
}

#[test]
fn verify_batch_empty_returns_empty() {
    let (env, _admin, client) = setup(10, 100);
    let caller = caller_a(&env);

    let results = client.verify_batch(&caller, &Vec::new(&env));
    assert!(results.is_empty());
}

#[test]
#[should_panic]
fn verify_batch_rejects_call_with_no_authorization() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let vk = fixture_vk(&env);
    let contract_id = env.register(
        VerifierContract,
        (admin, 10u32, 100u32, vk, DEFAULT_VK_UPDATE_DELAY),
    );
    let client = VerifierContractClient::new(&env, &contract_id);
    let caller = caller_a(&env);

    client.verify_batch(&caller, &Vec::new(&env));
}

// Storage entry baseline.

#[derive(Debug, PartialEq)]
struct StorageCounts {
    instance: u32,
    persistent: u32,
    temporary: u32,
}

impl StorageCounts {
    fn total(&self) -> u32 {
        self.instance + self.persistent + self.temporary
    }
}

fn storage_baseline_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("storage-baseline.json")
}

fn read_storage_baseline() -> StorageCounts {
    let contents = std::fs::read_to_string(storage_baseline_path())
        .expect("could not read storage-baseline.json");
    let json: serde_json::Value =
        serde_json::from_str(&contents).expect("storage-baseline.json is not valid JSON");
    let field = |name: &str| -> u32 {
        json[name]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or_else(|| panic!("storage-baseline.json needs an integer \"{name}\" field"))
    };
    StorageCounts {
        instance: field("instance"),
        persistent: field("persistent"),
        temporary: field("temporary"),
    }
}

fn write_storage_baseline(counts: &StorageCounts) {
    let json = serde_json::json!({
        "description": "Storage entries contracts/verifier holds after the standard usage sequence in src/tests.rs (construction, 5 verifications, 2 admin calls). Update via `make update-verifier-storage-baseline` -- see docs/architecture.md.",
        "instance": counts.instance,
        "persistent": counts.persistent,
        "temporary": counts.temporary,
    });
    std::fs::write(
        storage_baseline_path(),
        serde_json::to_string_pretty(&json).unwrap() + "\n",
    )
    .expect("could not write storage-baseline.json");
}

fn verify_fixture(
    env: &Env,
    client: &VerifierContractClient,
    caller: &Address,
    proof: (&[u8; PROOF_A_LEN], &[u8; PROOF_B_LEN], &[u8; PROOF_A_LEN]),
    public_input: &[u8; 32],
) -> bool {
    client.verify_proof(
        caller,
        &Bytes::from_array(env, proof.0),
        &Bytes::from_array(env, proof.1),
        &Bytes::from_array(env, proof.2),
        &vec![
            env,
            BytesN::from_array(env, public_input),
            expiry_bytes(env, u32::MAX),
        ],
    )
}

/// Runs a fixed usage sequence and caps how many storage entries it leaves
/// behind, so a change that stores more has to raise the committed baseline
/// on purpose. Each storage type is checked separately because they cost
/// differently: instance entries are loaded on every call, persistent ones
/// are kept indefinitely, temporary ones expire.
#[test]
fn storage_entry_count_within_baseline() {
    let (env, _admin, client) = setup(10, 100);
    let caller = caller_a(&env);

    assert!(call_valid(&env, &client, &caller));
    assert!(call_valid_1b(&env, &client, &caller));
    assert!(call_valid_2(&env, &client, &caller));
    assert!(verify_fixture(
        &env,
        &client,
        &caller,
        (&VALID_PROOF_A_3, &VALID_PROOF_B_3, &VALID_PROOF_C_3),
        &VALID_PUBLIC_INPUT_3,
    ));
    assert!(verify_fixture(
        &env,
        &client,
        &caller,
        (&VALID_PROOF_A_4, &VALID_PROOF_B_4, &VALID_PROOF_C_4),
        &VALID_PUBLIC_INPUT_4,
    ));

    client.set_limits(&20, &100);
    client.add_to_allowlist(&caller);

    let actual = env.as_contract(&client.address, || StorageCounts {
        instance: env.storage().instance().all().len(),
        persistent: env.storage().persistent().all().len(),
        temporary: env.storage().temporary().all().len(),
    });

    if std::env::var_os("UPDATE_STORAGE_BASELINE").is_some() {
        write_storage_baseline(&actual);
        return;
    }

    let baseline = read_storage_baseline();
    assert!(
        actual.instance <= baseline.instance
            && actual.persistent <= baseline.persistent
            && actual.temporary <= baseline.temporary,
        "storage entries grew past the baseline:\n  \
         baseline: {baseline:?} (total {})\n  \
         actual:   {actual:?} (total {})\n\n\
         If the new storage is justified, run `make update-verifier-storage-baseline` \
         and explain it in the PR's Storage Impact section.",
        baseline.total(),
        actual.total(),
    );
}
