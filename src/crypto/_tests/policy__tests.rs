use super::*;

// ---- §3.4 mode-default matrix, asserted verbatim --------------

/// Compat allows every (alg, use_) — behaviour-preserving default.
#[test]
fn compat_allows_everything() {
    let p = SecurityPolicy::compat();
    for &a in &AlgorithmId::ALL {
        for u in [AlgorithmUse::Read, AlgorithmUse::Write] {
            assert_eq!(p.evaluate(a, u), Decision::Allow, "compat {a:?} {u:?}");
        }
    }
}

// ---- decision precedence --------------------------------------

#[test]
fn deny_override_is_terminal_even_over_compat_allow() {
    let p = SecurityPolicy::builder(PolicyMode::Compat)
        .deny(AlgorithmId::CipherRc4, AlgorithmUse::Write)
        .build();
    assert_eq!(p.evaluate(AlgorithmId::CipherRc4, AlgorithmUse::Write), Decision::Deny);
    // Read still allowed (override is per-(alg,use)).
    assert_eq!(p.evaluate(AlgorithmId::CipherRc4, AlgorithmUse::Read), Decision::Allow);
}

#[test]
fn allow_override_beats_strict_write_deny() {
    let p = SecurityPolicy::builder(PolicyMode::Strict)
        .allow(AlgorithmId::CipherRc4, AlgorithmUse::Write)
        .build();
    assert_eq!(p.evaluate(AlgorithmId::CipherRc4, AlgorithmUse::Write), Decision::Allow);
}

#[test]
fn fips_strict_ignores_allow_override_for_non_approved() {
    // The .NET AllowOnlyFipsAlgorithms precedent: you cannot
    // re-enable RC4 under FipsStrict with an allow override.
    let p = SecurityPolicy::builder(PolicyMode::FipsStrict)
        .allow(AlgorithmId::CipherRc4, AlgorithmUse::Read)
        .allow(AlgorithmId::CipherRc4, AlgorithmUse::Write)
        .build();
    assert_eq!(p.evaluate(AlgorithmId::CipherRc4, AlgorithmUse::Read), Decision::Deny);
    assert_eq!(p.evaluate(AlgorithmId::CipherRc4, AlgorithmUse::Write), Decision::Deny);
    // But an allow override of an approved alg is honoured.
    let p2 = SecurityPolicy::builder(PolicyMode::FipsStrict)
        .allow(AlgorithmId::CipherAes256Cbc, AlgorithmUse::Write)
        .build();
    assert_eq!(p2.evaluate(AlgorithmId::CipherAes256Cbc, AlgorithmUse::Write), Decision::Allow);
}

// ---- min_security_bits Write floor ----------------------------

// ---- grammar round-trip & fail-closed parsing -----------------

#[test]
fn parse_modes() {
    assert_eq!("compat".parse::<SecurityPolicy>().unwrap().mode(), PolicyMode::Compat);
    assert_eq!("strict".parse::<SecurityPolicy>().unwrap().mode(), PolicyMode::Strict);
    assert_eq!("fips-strict".parse::<SecurityPolicy>().unwrap().mode(), PolicyMode::FipsStrict);
}

#[test]
fn parse_with_overrides_and_roundtrip() {
    let spec = "compat;deny:rc4@write;deny:md5@write";
    let p: SecurityPolicy = spec.parse().unwrap();
    assert_eq!(p.evaluate(AlgorithmId::CipherRc4, AlgorithmUse::Write), Decision::Deny);
    assert_eq!(p.evaluate(AlgorithmId::HashMd5, AlgorithmUse::Write), Decision::Deny);
    assert_eq!(p.evaluate(AlgorithmId::CipherRc4, AlgorithmUse::Read), Decision::Allow);
    // Display round-trips (BTreeMap order is deterministic).
    let rendered = p.to_string();
    let reparsed: SecurityPolicy = rendered.parse().unwrap();
    assert_eq!(reparsed.to_string(), rendered);
}

#[test]
fn parse_tolerates_whitespace() {
    let p: SecurityPolicy = " strict ; deny: sha1 @ write ".parse().unwrap();
    assert_eq!(p.mode(), PolicyMode::Strict);
    assert_eq!(p.evaluate(AlgorithmId::HashSha1, AlgorithmUse::Write), Decision::Deny);
}

#[test]
fn parse_fails_closed_on_garbage() {
    for bad in [
        "",
        "garbage-mode",
        "compat;rc4@write",         // missing verb
        "compat;deny:rc4",          // missing @use
        "compat;deny:nope@write",   // unknown alg
        "compat;deny:rc4@sideways", // unknown use
        "compat;maybe:rc4@write",   // unknown verb
    ] {
        assert!(
            bad.parse::<SecurityPolicy>().is_err(),
            "spec {bad:?} must be a fail-closed parse error"
        );
    }
}

// ---- audit seam ------------------------------------------------

#[test]
fn token_roundtrips_for_every_algorithm() {
    for &a in &AlgorithmId::ALL {
        assert_eq!(AlgorithmId::from_token(a.token()), Some(a), "token roundtrip {a:?}");
    }
    assert_eq!(AlgorithmId::from_token("does-not-exist"), None);
}

#[test]
fn default_policy_is_compat() {
    assert_eq!(SecurityPolicy::default().mode(), PolicyMode::Compat);
}

#[test]
fn index_is_stable_and_unique() {
    for (i, &a) in AlgorithmId::ALL.iter().enumerate() {
        assert_eq!(a.index(), i, "index must match position in ALL for {a:?}");
    }
    // All indices distinct and < 64 (the inventory bitset width).
    let mut seen = [false; 64];
    for &a in &AlgorithmId::ALL {
        assert!(a.index() < 64);
        assert!(!seen[a.index()], "duplicate index for {a:?}");
        seen[a.index()] = true;
    }
}

// ── Phase E: PQC governance vocabulary ──────────────────────

// ── Phase D: RSA modulus-size governance ────────────────────
