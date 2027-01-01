//! Makes passwords. Nothing here keeps, writes or logs one.

const SMALL: &str = "abcdefghijklmnopqrstuvwxyz";
const CAPITALS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
/// Those that nearly every web page takes, and that a program does not read as something else.
const SYMBOLS: &str = "!#$%&*+-=?@_";
/// These look like each other in many fonts.
const ALIKE: &str = "0O1lI";

/// What the user can choose from.
pub const LENGTHS: [usize; 5] = [8, 12, 16, 20, 32];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wish {
    pub length: usize,
    pub digits: bool,
    pub symbols: bool,
    /// Without those that are easily mixed up.
    pub is_easy: bool,
}

/// How hard it is to guess.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strength {
    Weak,
    Good,
    Strong,
    VeryStrong,
}

impl Strength {
    pub fn name(self) -> &'static str {
        match self {
            Self::Weak => "Weak. Use a longer one if you can.",
            Self::Good => "Good",
            Self::Strong => "Strong",
            Self::VeryStrong => "Very strong",
        }
    }

    /// How much of a bar it fills.
    pub fn share(self) -> f32 {
        match self {
            Self::Weak => 0.25,
            Self::Good => 0.5,
            Self::Strong => 0.75,
            Self::VeryStrong => 1.0,
        }
    }
}

impl Default for Wish {
    fn default() -> Self {
        Self {
            length: 20,
            digits: true,
            symbols: true,
            is_easy: false,
        }
    }
}

impl Wish {
    /// Letters are always there, so there is always something to choose from.
    fn signs(self) -> Vec<u8> {
        let parts = [
            (true, SMALL),
            (true, CAPITALS),
            (self.digits, DIGITS),
            (self.symbols, SYMBOLS),
        ];
        let signs = parts.iter().filter(|(is_on, _)| *is_on);
        let signs = signs.flat_map(|(_, signs)| signs.bytes());
        signs
            .filter(|sign| !self.is_easy || !ALIKE.as_bytes().contains(sign))
            .collect()
    }

    /// How hard it is to guess: how often one has to halve all possible passwords until one is left.
    fn bits(self) -> f64 {
        (self.signs().len() as f64).log2() * self.length as f64
    }

    pub fn strength(self) -> Strength {
        // Computers try billions of passwords in a second. With 80 bits, they need millions of years.
        match self.bits() {
            ..56.0 => Strength::Weak,
            56.0..72.0 => Strength::Good,
            72.0..90.0 => Strength::Strong,
            _ => Strength::VeryStrong,
        }
    }

    /// Each sign is as likely as every other one, and does not depend on those before it. `random` fills
    /// the bytes.
    pub fn password<E>(
        self,
        mut random: impl FnMut(&mut [u8]) -> Result<(), E>,
    ) -> Result<String, E> {
        let signs = self.signs();
        // The rest of a division would make the first signs more likely, so the last numbers don't count.
        let end = 256 - 256 % signs.len();
        let mut password = String::with_capacity(self.length);
        while password.len() < self.length {
            let mut bytes = [0; 64];
            random(&mut bytes)?;
            let fitting = bytes
                .map(usize::from)
                .into_iter()
                .filter(|byte| *byte < end);
            let missing = self.length - password.len();
            password.extend(
                fitting
                    .take(missing)
                    .map(|byte| char::from(signs[byte % signs.len()])),
            );
        }
        Ok(password)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn all() -> impl Iterator<Item = Wish> {
        (0..8_u8).flat_map(|bits| {
            let is = move |bit: u8| bits & (1 << bit) != 0;
            LENGTHS.into_iter().map(move |length| Wish {
                length,
                digits: is(0),
                symbols: is(1),
                is_easy: is(2),
            })
        })
    }

    #[test]
    fn it_has_what_was_asked_for() {
        for wish in all() {
            let password = wish.password(getrandom::fill).unwrap();
            assert_eq!(password.len(), wish.length);
            let signs = wish.signs();
            assert!(password.bytes().all(|sign| signs.contains(&sign)));
            let has = |part: &str| part.bytes().any(|sign| signs.contains(&sign));
            assert!(has(SMALL));
            assert_eq!(
                [has(CAPITALS), has(DIGITS), has(SYMBOLS), has("0O1lI")],
                [
                    true,
                    wish.digits,
                    wish.symbols,
                    // The small l is always there otherwise.
                    !wish.is_easy
                ]
            );
        }
    }

    /// With every byte equally often, every sign is there equally often.
    #[test]
    fn no_sign_is_more_likely() {
        for wish in all() {
            let count = wish.signs().len();
            let mut next = 0_u8;
            let length = 256 / count * count;
            let password = Wish { length, ..wish }.password(|bytes| {
                for byte in bytes {
                    *byte = next;
                    next = next.wrapping_add(1);
                }
                Ok::<_, ()>(())
            });
            let password = password.unwrap();
            for sign in wish.signs() {
                let found = password.bytes().filter(|other| *other == sign).count();
                assert_eq!(found, 256 / count);
            }
        }
    }

    #[test]
    fn without_random_numbers_there_is_none() {
        assert_eq!(Wish::default().password(|_| Err("no")), Err("no"));
    }

    #[test]
    fn a_longer_one_is_better() {
        let of = |length| Wish {
            length,
            ..Wish::default()
        };
        let strengths = LENGTHS.map(|length| of(length).strength());
        let [weak, strong, very @ ..] = strengths;
        assert_eq!([weak, strong], [Strength::Weak, Strength::Strong]);
        assert!(very.iter().all(|one| *one == Strength::VeryStrong));
        assert_eq!(Wish::default().bits() as u32, 124);
    }

    proptest! {
        #[test]
        fn two_are_never_the_same(length in 12_usize..64) {
            let wish = Wish { length, ..Wish::default() };
            prop_assert_ne!(wish.password(getrandom::fill), wish.password(getrandom::fill));
        }
    }
}
