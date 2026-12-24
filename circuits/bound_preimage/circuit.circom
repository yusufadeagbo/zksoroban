pragma circom 2.1.9;

include "circomlib/circuits/poseidon.circom";

// Proves knowledge of the secret behind a commitment, for one caller and one
// expiry. Changing either public value makes the proof invalid.
template BoundPreimage() {
    signal input secret;
    signal input commitment;
    signal input caller;
    signal input expiry_ledger;

    component hash = Poseidon(1);
    hash.inputs[0] <== secret;
    commitment === hash.out;

    // The proof makes no statement about these two. The squares only keep the
    // compiler from dropping them, so they stay part of what is proven.
    signal caller_square;
    signal expiry_square;
    caller_square <== caller * caller;
    expiry_square <== expiry_ledger * expiry_ledger;
}

component main {public [commitment, caller, expiry_ledger]} = BoundPreimage();
