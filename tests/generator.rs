//! Password generation and strength estimation.

use pm::generator::{self, GeneratorOptions};

#[test]
fn generates_requested_length_and_classes() {
    let options = GeneratorOptions::default();
    for _ in 0..16 {
        let password = generator::generate(&options).unwrap();
        assert_eq!(password.chars().count(), options.length);
        assert!(password.chars().any(|c| c.is_ascii_lowercase()));
        assert!(password.chars().any(|c| c.is_ascii_uppercase()));
        assert!(password.chars().any(|c| c.is_ascii_digit()));
        assert!(password.chars().any(|c| !c.is_ascii_alphanumeric()));
    }
}

#[test]
fn avoids_ambiguous_characters_when_requested() {
    let options = GeneratorOptions {
        length: 128,
        ..GeneratorOptions::default()
    };
    for _ in 0..8 {
        let password = generator::generate(&options).unwrap();
        for ambiguous in ['I', 'l', '1', 'O', '0', 'o'] {
            assert!(!password.contains(ambiguous), "found {ambiguous}");
        }
    }
}

#[test]
fn generated_passwords_differ() {
    let options = GeneratorOptions::default();
    let first = generator::generate(&options).unwrap();
    let second = generator::generate(&options).unwrap();
    assert_ne!(&*first, &*second);
}

#[test]
fn rejects_invalid_options() {
    assert!(generator::generate(&GeneratorOptions {
        length: 4,
        ..GeneratorOptions::default()
    })
    .is_err());
    assert!(generator::generate(&GeneratorOptions {
        lowercase: false,
        uppercase: false,
        digits: false,
        symbols: false,
        ..GeneratorOptions::default()
    })
    .is_err());
    assert!(generator::generate(&GeneratorOptions {
        length: 4,
        lowercase: true,
        uppercase: true,
        digits: true,
        symbols: true,
        avoid_ambiguous: true,
    })
    .is_err());
}

#[test]
fn strength_increases_with_length_and_variety() {
    let weak = generator::strength("abc");
    let fair = generator::strength("abcdefghij");
    let strong = generator::strength("abcdefghijklmnop1234!@#$");
    assert!(weak.score < fair.score);
    assert!(fair.score < strong.score);
    assert_eq!(generator::strength("").score, 0);
}

#[test]
fn supports_single_class_passwords() {
    let options = GeneratorOptions {
        length: 32,
        lowercase: false,
        uppercase: false,
        digits: true,
        symbols: false,
        avoid_ambiguous: false,
    };
    let password = generator::generate(&options).unwrap();
    assert!(password.chars().all(|c| c.is_ascii_digit()));
}
