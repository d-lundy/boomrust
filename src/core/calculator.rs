//! A small calculator for what is typed in quick search: `+ - * / ^`, percent and brackets.

/// Longer texts are no calculation that somebody types, and brackets can't go too deep.
pub const LONGEST: usize = 200;
const DEEPEST: usize = 40;

/// The result as text. `None` if this is not a calculation, for example a plain number.
pub fn calculate(text: &str) -> Option<String> {
    let (result, calculates) = read(text)?;
    calculates.then(|| written(result, 14))
}

/// The same for a part of something else. Here a plain number is fine.
pub fn value(text: &str) -> Option<f64> {
    read(text).map(|(result, _)| result)
}

/// The result, and whether something was calculated at all.
fn read(text: &str) -> Option<(f64, bool)> {
    if text.len() > LONGEST {
        return None;
    }
    let letters: Vec<char> = text
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .collect();
    let mut reader = Reader {
        letters: &letters,
        at: 0,
        depth: 0,
        calculates: false,
    };
    let result = reader.sum()?;
    (reader.at == letters.len() && result.is_finite()).then_some((result, reader.calculates))
}

/// Without the last digits, which are noise: 0.1 + 0.2 is 0.3. Whole numbers have none.
pub fn written(number: f64, digits: usize) -> String {
    let rounded: f64 = match number.fract() == 0.0 && number.abs() < 1e15 {
        true => number,
        false => format!("{number:.*e}", digits.saturating_sub(1))
            .parse()
            .unwrap_or(number),
    };
    let size = rounded.abs();
    if size != 0.0 && !(1e-6..1e15).contains(&size) {
        return format!("{rounded:e}");
    }
    // Without a sign in front of zero.
    format!("{}", rounded + 0.0)
}

struct Reader<'a> {
    letters: &'a [char],
    at: usize,
    depth: usize,
    /// Whether something was calculated at all.
    calculates: bool,
}

impl Reader<'_> {
    /// Goes on if one of these is next.
    fn take(&mut self, wanted: &[char]) -> Option<char> {
        let next = *self.letters.get(self.at)?;
        wanted.contains(&next).then(|| {
            self.at += 1;
            next
        })
    }

    fn sum(&mut self) -> Option<f64> {
        let mut left = self.product()?;
        while let Some(sign) = self.take(&['+', '-', '−']) {
            let right = self.product()?;
            self.calculates = true;
            let right = if sign == '+' { right } else { -right };
            let sum = left + right;
            // What is left of 0.3 - 0.1 - 0.2 is noise, too.
            let is_noise = sum.fract() != 0.0 && sum.abs() < left.abs() * 1e-15;
            left = if is_noise { 0.0 } else { sum };
        }
        Some(left)
    }

    fn product(&mut self) -> Option<f64> {
        let mut left = self.signed()?;
        while let Some(sign) = self.take(&['*', '×', '·', 'x', '/', '÷']) {
            let right = self.signed()?;
            self.calculates = true;
            left = match sign {
                '/' | '÷' => left / right,
                _ => left * right,
            };
        }
        Some(left)
    }

    fn signed(&mut self) -> Option<f64> {
        let mut is_negative = false;
        while let Some(sign) = self.take(&['+', '-', '−']) {
            is_negative ^= sign != '+';
        }
        let number = self.power()?;
        Some(if is_negative { -number } else { number })
    }

    /// From the right: 2^3^2 is 2^9. All in one loop, so that a long row needs no deep stack.
    fn power(&mut self) -> Option<f64> {
        let mut row = vec![(1.0, self.percent()?)];
        while self.take(&['^']).is_some() {
            self.calculates = true;
            let sign = match self.take(&['-', '−']) {
                Some(_) => -1.0,
                None => 1.0,
            };
            row.push((sign, self.percent()?));
        }
        let last = row.pop()?;
        let (_, result) = row.into_iter().rfold(last, |(above, power), (sign, base)| {
            (sign, base.powf(above * power))
        });
        Some(result)
    }

    fn percent(&mut self) -> Option<f64> {
        let mut number = self.number()?;
        while self.take(&['%']).is_some() {
            self.calculates = true;
            number /= 100.0;
        }
        Some(number)
    }

    fn number(&mut self) -> Option<f64> {
        if self.take(&['(']).is_some() {
            self.depth += 1;
            if self.depth > DEEPEST {
                return None;
            }
            let inside = self.sum()?;
            self.depth -= 1;
            return self.take(&[')']).map(|_| inside);
        }
        let start = self.at;
        while self
            .letters
            .get(self.at)
            .is_some_and(|letter| letter.is_ascii_digit() || *letter == '.')
        {
            self.at += 1;
        }
        let digits: String = self.letters[start..self.at].iter().collect();
        digits.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn is(text: &str, right: &str) {
        assert_eq!(calculate(text).as_deref(), Some(right), "{text}");
    }

    #[test]
    fn it_calculates_as_in_school() {
        is("1+2*3", "7");
        is("(1 + 2) × 3", "9");
        is("2^3^2", "512");
        is("-2^2", "-4");
        is("2^-1", "0.5");
        is("10 - 4 - 3", "3");
        is("100 / 8", "12.5");
        is("0.1 + 0.2", "0.3");
        is("80 * 20%", "16");
        is("3x4", "12");
        is("1 / 3", "0.33333333333333");
        is("1234567*1234567", "1524155677489");
        is("12345678901.23+1", "12345678902.23");
        is("0.1+0.2-0.3", "0");
        is("0.3-0.1-0.2", "0");
        is("9*10^14+1-9*10^14", "1");
        is("4.35*100", "435");
        is("5 - 5", "0");
        is("0 * -1", "0");
        is("10^20", "1e20");
        is(".5+1.", "1.5");
    }

    #[test]
    fn everything_else_is_no_calculation() {
        for text in [
            "", "7", "-7", "(7)", "1.2.3+1", "1+", "+", "1/0", "0/0", "2(3)", "a+b", "1,000+1",
            "Notes", "(1+2", "10:30", "1+2)", "10^999", "7-zip", "--",
        ] {
            assert_eq!(calculate(text), None, "{text}");
        }
        assert_eq!(calculate(&"(".repeat(199)), None);
        assert_eq!(calculate(&format!("1{}", "+1".repeat(150))), None);
    }

    proptest! {
        #[test]
        fn it_agrees_with_the_computer(a in -1000i32..1000, b in -1000i32..1000, c in 1i32..100) {
            let right = f64::from(a) + f64::from(b) * f64::from(c);
            is(&format!("{a}+{b}*{c}"), &right.to_string());
            is(&format!("({a}+{b}*{c})^1"), &right.to_string());
        }

        #[test]
        fn nothing_breaks_it(text in "[-0-9.+*/^%()x ]{0,220}") {
            if let Some(result) = calculate(&text) {
                prop_assert!(result.len() < 30, "{result}");
                prop_assert!(result.parse::<f64>().is_ok_and(f64::is_finite));
            }
        }
    }
}
