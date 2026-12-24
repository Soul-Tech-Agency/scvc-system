# Origin of this copy

- Package: `fiscal-crypto` 0.5.0 from crates.io, MIT (`LICENSE`, taken from the source repository, since the package does not carry it).
- SHA-256 of `fiscal-crypto-0.5.0.crate`: `b2611787ebf6704e3203abc32009d183250bf857bc1fbfd0e104d1dad3109865`.
- Source commit: `847463c76ab70ce22e27ee9d6f0d82495fe747ea`, folder `crates/fiscal-crypto`.

Changes from the published package:

- `Cargo.toml`: `rsa` goes from `0.9` to `0.10`, with the feature `pkcs1v15`.
- `src/certificate/sign.rs`: in three places, `pkcs8::DecodePrivateKey` becomes `rsa::pkcs8::DecodePrivateKey` and `rsa::RsaPrivateKey` becomes `rsa::PrivateKey`.
- `src/certificate/tests.rs`: removed, with its `mod tests` in `src/certificate/mod.rs`.
- `src/certificate/pkcs12_parser.rs`: the `mod tests` block at the end removed.
- `.cargo_vcs_info.json`, `Cargo.lock` and `Cargo.toml.orig`: left out.
- `LICENSE` and this file: added.

The removed tests need files that the package does not carry. `backend/crates/fiscal/src/infra/gateways/a1_round_trip_tests.rs` and the tests of `pfx.rs` cover reading, signing and verifying.

Advisories and new versions of `fiscal-crypto` have to be checked by hand, because this copy has no registry source.

To compare: download the package, check the SHA-256, extract it, and run `diff -r` against this folder.
