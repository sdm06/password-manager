use anyhow::{bail, Result};
use rand::{rngs::OsRng, seq::SliceRandom};
use zeroize::Zeroizing;

pub const MIN_LENGTH: usize = 8;
pub const MAX_LENGTH: usize = 256;

const LOWERCASE: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPERCASE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
const SYMBOLS: &str = "!@#$%^&*()-_=+[]{};:,.?/";

const UNAMBIGUOUS_LOWERCASE: &str = "abcdefghijkmnpqrstuvwxyz";
const UNAMBIGUOUS_UPPERCASE: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ";
const UNAMBIGUOUS_DIGITS: &str = "23456789";
const UNAMBIGUOUS_SYMBOLS: &str = "!@#$%^&*()-_=+[]{};:,.?/";

#[derive(Clone, Debug)]
pub struct GeneratorOptions {
    pub length: usize,
    pub lowercase: bool,
    pub uppercase: bool,
    pub digits: bool,
    pub symbols: bool,
    pub avoid_ambiguous: bool,
}

impl Default for GeneratorOptions {
    fn default() -> Self {
        Self {
            length: 24,
            lowercase: true,
            uppercase: true,
            digits: true,
            symbols: true,
            avoid_ambiguous: true,
        }
    }
}

/// Generate a random password using the operating system's cryptographic RNG.
/// At least one character from every selected class is included.
pub fn generate(options: &GeneratorOptions) -> Result<Zeroizing<String>> {
    if !(MIN_LENGTH..=MAX_LENGTH).contains(&options.length) {
        bail!("password length must be between {MIN_LENGTH} and {MAX_LENGTH}");
    }

    let classes: Vec<&str> = [
        options.lowercase.then_some(if options.avoid_ambiguous {
            UNAMBIGUOUS_LOWERCASE
        } else {
            LOWERCASE
        }),
        options.uppercase.then_some(if options.avoid_ambiguous {
            UNAMBIGUOUS_UPPERCASE
        } else {
            UPPERCASE
        }),
        options.digits.then_some(if options.avoid_ambiguous {
            UNAMBIGUOUS_DIGITS
        } else {
            DIGITS
        }),
        options.symbols.then_some(if options.avoid_ambiguous {
            UNAMBIGUOUS_SYMBOLS
        } else {
            SYMBOLS
        }),
    ]
    .into_iter()
    .flatten()
    .collect();

    if classes.is_empty() {
        bail!("select at least one character class");
    }
    if options.length < classes.len() {
        bail!("password length is too short for the selected character classes");
    }

    let mut rng = OsRng;
    let all: String = classes.concat();
    let all_chars: Vec<char> = all.chars().collect();
    let mut password = Vec::with_capacity(options.length);

    // Seed one character from each class so every selected class is present.
    for class in &classes {
        let candidates: Vec<char> = class.chars().collect();
        password.push(*candidates.choose(&mut rng).expect("class is not empty"));
    }
    while password.len() < options.length {
        password.push(
            *all_chars
                .choose(&mut rng)
                .expect("class union is not empty"),
        );
    }
    password.shuffle(&mut rng);

    Ok(Zeroizing::new(password.into_iter().collect()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Strength {
    /// 0 (very weak) through 4 (strong).
    pub score: u8,
    pub label: &'static str,
    pub bits: u32,
}

/// A deliberately rough estimate for the UI. It is not a substitute for a
/// proper password-strength model and is only meant to guide users toward
/// longer, more varied passwords.
pub fn strength(password: &str) -> Strength {
    if password.is_empty() {
        return Strength {
            score: 0,
            label: "empty",
            bits: 0,
        };
    }

    let mut charset = 0u32;
    if password.chars().any(|c| c.is_ascii_lowercase()) {
        charset += 26;
    }
    if password.chars().any(|c| c.is_ascii_uppercase()) {
        charset += 26;
    }
    if password.chars().any(|c| c.is_ascii_digit()) {
        charset += 10;
    }
    if password.chars().any(|c| !c.is_ascii_alphanumeric()) {
        charset += 33;
    }
    // Characters outside the common ASCII sets are conservatively valued.
    if !password.is_ascii() {
        charset += 100;
    }
    let charset = charset.max(1);
    let bits = (password.chars().count() as f64 * f64::from(charset).log2()) as u32;

    let (score, label) = match bits {
        0..=39 => (1, "weak"),
        40..=59 => (2, "fair"),
        60..=79 => (3, "good"),
        _ => (4, "strong"),
    };
    Strength { score, label, bits }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_requested_length_and_classes() {
        let options = GeneratorOptions::default();
        for _ in 0..16 {
            let password = generate(&options).unwrap();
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
            let password = generate(&options).unwrap();
            for ambiguous in ['I', 'l', '1', 'O', '0', 'o'] {
                assert!(!password.contains(ambiguous), "found {ambiguous}");
            }
        }
    }

    #[test]
    fn generated_passwords_differ() {
        let options = GeneratorOptions::default();
        let first = generate(&options).unwrap();
        let second = generate(&options).unwrap();
        assert_ne!(&*first, &*second);
    }

    #[test]
    fn rejects_invalid_options() {
        assert!(generate(&GeneratorOptions {
            length: 4,
            ..GeneratorOptions::default()
        })
        .is_err());
        assert!(generate(&GeneratorOptions {
            lowercase: false,
            uppercase: false,
            digits: false,
            symbols: false,
            ..GeneratorOptions::default()
        })
        .is_err());
        assert!(generate(&GeneratorOptions {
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
        let weak = strength("abc");
        let fair = strength("abcdefghij");
        let strong = strength("abcdefghijklmnop1234!@#$");
        assert!(weak.score < fair.score);
        assert!(fair.score < strong.score);
        assert_eq!(strength("").score, 0);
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
        let password = generate(&options).unwrap();
        assert!(password.chars().all(|c| c.is_ascii_digit()));
    }
}
