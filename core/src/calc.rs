/// Works out what someone typed into Spotlight. Returns `None` for anything
/// that isn't a sum, including a lone number.
pub fn evaluate(input: &str) -> Option<f64> {
    let text: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ',')
        .map(|c| match c {
            '×' => '*',
            '÷' => '/',
            '−' => '-',
            c => c.to_ascii_lowercase(),
        })
        .collect();
    if text.is_empty() || text.len() > 200 || text.parse::<f64>().is_ok() {
        return None;
    }
    let mut p = Parser { s: text.as_bytes(), i: 0, depth: 0 };
    let v = p.sum()?;
    (p.i == p.s.len() && v.is_finite()).then_some(v)
}

/// Trims float noise: 0.1+0.2 reads as 0.3.
pub fn display(v: f64) -> String {
    let v = if v == 0.0 { 0.0 } else { v };
    if v.abs() >= 1e15 || (v != 0.0 && v.abs() < 1e-9) {
        return format!("{v:e}");
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let (sign, s) = s.strip_prefix('-').map_or(("", s), |r| ("-", r));
    let (whole, rest) = s.split_once('.').map_or((s, None), |(a, b)| (a, Some(b)));
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    match rest {
        Some(r) => format!("{sign}{grouped}.{r}"),
        None => format!("{sign}{grouped}"),
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: u8,
}

impl Parser<'_> {
    fn eat(&mut self, c: u8) -> bool {
        let hit = self.s.get(self.i) == Some(&c);
        self.i += hit as usize;
        hit
    }

    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        loop {
            if self.eat(b'+') {
                v += self.product()?;
            } else if self.eat(b'-') {
                v -= self.product()?;
            } else {
                return Some(v);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut v = self.signed()?;
        loop {
            if self.eat(b'*') {
                v *= self.signed()?;
            } else if self.eat(b'/') {
                v /= self.signed()?;
            } else if self.s.get(self.i) == Some(&b'(') {
                v *= self.signed()?;
            } else {
                return Some(v);
            }
        }
    }

    fn signed(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 60 {
            return None;
        }
        let v = if self.eat(b'-') {
            self.signed().map(|v| -v)
        } else if self.eat(b'+') {
            self.signed()
        } else {
            self.power()
        };
        self.depth -= 1;
        v
    }

    fn power(&mut self) -> Option<f64> {
        let mut base = self.atom()?;
        while self.eat(b'%') {
            base /= 100.0;
        }
        if self.eat(b'^') {
            return Some(base.powf(self.signed()?));
        }
        Some(base)
    }

    fn atom(&mut self) -> Option<f64> {
        if self.eat(b'(') {
            let v = self.sum()?;
            return self.eat(b')').then_some(v);
        }
        let start = self.i;
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
            self.i += 1;
        }
        if self.i > start {
            return std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok();
        }
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let f: fn(f64) -> f64 = match &self.s[start..self.i] {
            b"pi" => return Some(std::f64::consts::PI),
            b"e" => return Some(std::f64::consts::E),
            b"sqrt" => f64::sqrt,
            b"sin" => f64::sin,
            b"cos" => f64::cos,
            b"tan" => f64::tan,
            b"ln" => f64::ln,
            b"log" => f64::log10,
            b"abs" => f64::abs,
            b"round" => f64::round,
            _ => return None,
        };
        (self.s.get(self.i) == Some(&b'(')).then(|| self.atom()).flatten().map(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &str) -> Option<String> {
        evaluate(s).map(display)
    }

    #[test]
    fn sums() {
        for (q, a) in [
            ("2+2*3", "8"),
            ("(2+2)*3", "12"),
            ("2(3+4)", "14"),
            ("-3^2", "-9"),
            ("2^-1", "0.5"),
            ("2^3^2", "512"),
            ("15% * 80", "12"),
            ("0.1+0.2", "0.3"),
            ("1,250 × 4", "5,000"),
            ("sqrt(144)/4", "3"),
            ("1-1.0", "0"),
            ("-1234567.5*1", "-1,234,567.5"),
        ] {
            assert_eq!(run(q).as_deref(), Some(a), "{q}");
        }
    }

    #[test]
    fn leaves_words_and_broken_sums_alone() {
        for q in ["", "42", "chrome", "e-mail", "2+", "(1+2", "1/0", "7zip", "sqrt4"] {
            assert_eq!(run(q), None, "{q}");
        }
        assert_eq!(evaluate(&"-".repeat(150)), None);
        assert_eq!(evaluate(&"(".repeat(190)), None);
    }
}
