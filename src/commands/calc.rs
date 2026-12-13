//! Bounded expression parser. Never invokes a shell or a scripting engine.
struct Parser<'a>(&'a str);
impl Parser<'_> {
    fn take(&mut self, s: &str) -> bool {
        self.0 = self.0.trim_start();
        if let Some(rest) = self.0.strip_prefix(s) {
            self.0 = rest;
            true
        } else {
            false
        }
    }
    fn expr(&mut self, min: u8, depth: u8) -> Option<f64> {
        if depth > 40 {
            return None;
        }
        let mut v = if self.take("-") {
            -self.expr(5, depth + 1)?
        } else if self.take("+") {
            self.expr(5, depth + 1)?
        } else if self.take("(") {
            let v = self.expr(0, depth + 1)?;
            self.take(")").then_some(v)?
        } else if self.take("pi") {
            std::f64::consts::PI
        } else if self.0.starts_with(|c: char| c.is_ascii_alphabetic()) {
            let n = self.0.find('(')?;
            let name = self.0[..n].trim();
            self.0 = &self.0[n + 1..];
            let v = self.expr(0, depth + 1)?;
            if !self.take(")") {
                return None;
            }
            match name {
                "sqrt" => v.sqrt(),
                "sin" => v.sin(),
                "cos" => v.cos(),
                "tan" => v.tan(),
                "ln" => v.ln(),
                "log" => v.log10(),
                "abs" => v.abs(),
                "round" => v.round(),
                _ => return None,
            }
        } else {
            let n = self
                .0
                .find(|c: char| !c.is_ascii_digit() && c != '.')
                .unwrap_or(self.0.len());
            let v = self.0[..n].parse::<f64>().ok()?;
            self.0 = &self.0[n..];
            v
        };
        loop {
            if self.take("%") {
                v /= 100.;
                continue;
            }
            let Some(op) = self.0.chars().next() else {
                break;
            };
            let (l, r) = match op {
                '+' | '-' => (1, 2),
                '*' | '/' => (3, 4),
                '^' => (6, 5),
                _ => break,
            };
            if l < min {
                break;
            }
            self.0 = &self.0[1..];
            let b = self.expr(r, depth + 1)?;
            v = match op {
                '+' => v + b,
                '-' => v - b,
                '*' => v * b,
                '/' => v / b,
                _ => v.powf(b),
            };
        }
        v.is_finite().then_some(v)
    }
}
fn factor(unit: &str) -> Option<(u8, f64)> {
    Some(match unit {
        "mm" => (0, 0.001),
        "cm" => (0, 0.01),
        "m" => (0, 1.),
        "km" => (0, 1000.),
        "in" => (0, 0.0254),
        "ft" => (0, 0.3048),
        "mi" => (0, 1609.344),
        "g" => (1, 0.001),
        "kg" => (1, 1.),
        "lb" | "lbs" => (1, 0.45359237),
        "s" => (2, 1.),
        "min" => (2, 60.),
        "h" => (2, 3600.),
        "day" => (2, 86400.),
        "m/s" => (3, 1.),
        "km/h" | "kph" => (3, 1. / 3.6),
        "mph" => (3, 0.44704),
        "kt" => (3, 1852. / 3600.),
        _ => return None,
    })
}
pub fn evaluate(query: &str, precision: u8) -> Option<String> {
    if query.len() > 256 {
        return None;
    }
    let s = query
        .trim()
        .trim_start_matches('=')
        .trim()
        .to_lowercase()
        .replace('×', "*")
        .replace('÷', "/");
    let mut p = Parser(&s);
    let mut value = p.expr(0, 0)?;
    let mut suffix = String::new();
    if !p.0.trim().is_empty() {
        let (a, b) = p.0.trim().split_once(" to ")?;
        value = match (a, b) {
            ("c", "f") => value * 1.8 + 32.,
            ("f", "c") => (value - 32.) / 1.8,
            _ => {
                let (d, x) = factor(a)?;
                let (e, y) = factor(b)?;
                if d != e {
                    return None;
                }
                value * x / y
            }
        };
        suffix = format!(" {b}");
    } else if !query.trim().starts_with('=') && s.parse::<f64>().is_ok() {
        return None;
    }
    if !value.is_finite() {
        return None;
    }
    let n = precision.min(12) as usize;
    let mut result = format!("{value:.n$}");
    if result.contains('.') {
        result = result
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned();
    }
    Some(result + &suffix)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn math() {
        for (q, want) in [
            ("2+3*4", "14"),
            ("2^3^2", "512"),
            ("sqrt(81) + 50%", "9.5"),
            ("18 km/h to m/s", "5 m/s"),
            ("32 f to c", "0 c"),
            ("1/3", "0.333"),
            ("-2^2", "-4"),
        ] {
            assert_eq!(evaluate(q, 3).as_deref(), Some(want), "{q}");
        }
        for q in ["1/0", "(", "sqrt(-1)", "1 m to kg", "42", "cmd.exe"] {
            assert_eq!(evaluate(q, 3), None);
        }
    }
}
