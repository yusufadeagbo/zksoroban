pragma circom 2.1.6;

include "../../node_modules/circomlib/circuits/poseidon.circom";

/*
 * Hash Chain Circuit (N = 10)
 *
 * Proves that chain_output is the result of applying Poseidon 10 times
 * starting from a private secret seed, without revealing intermediate hash values.
 */
template HashChain(N) {
    signal input seed;
    signal input chain_output;

    signal hashes[N + 1];
    hashes[0] <== seed;

    component hashers[N];
    for (var i = 0; i < N; i++) {
        hashers[i] = Poseidon(1);
        hashers[i].inputs[0] <== hashes[i];
        hashes[i + 1] <== hashers[i].out;
    }

    chain_output === hashes[N];
}

component main {public [chain_output]} = HashChain(10);
