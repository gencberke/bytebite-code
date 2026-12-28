//! The visual arithmetic grammar, with names resolved to local slider indices.
pub(super) enum Expression {
    Number(f64),
    Slider(usize),
    Negative(Box<Self>),
    Binary(fn(f64, f64) -> f64, Box<Self>, Box<Self>),
}

impl Expression {
    pub fn parse(mut source: &str, names: &[String]) -> Option<Self> {
        if source.encode_utf16().count() > 240 {
            return None;
        }
        let mut tokens = Vec::new();
        while !source.trim_start().is_empty() {
            source = source.trim_start();
            if tokens.len() == 64 {
                return None;
            }
            let mut chars = source.chars();
            let first = chars.next()?;
            let len = match first {
                'a'..='z' | 'A'..='Z' | '_' => {
                    1 + chars
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .count()
                }
                '0'..='9' | '.' => {
                    let digits = source.bytes().take_while(u8::is_ascii_digit).count();
                    if source[digits..].starts_with('.') {
                        digits
                            + 1
                            + source[digits + 1..]
                                .bytes()
                                .take_while(u8::is_ascii_digit)
                                .count()
                    } else {
                        digits
                    }
                }
                '+' | '-' | '*' | '/' | ',' | '(' | ')' => 1,
                _ => return None,
            };
            tokens.push(&source[..len]);
            source = &source[len..];
        }
        let mut parser = Parser {
            tokens: &tokens,
            names,
        };
        let result = parser.expression(0)?;
        parser.tokens.is_empty().then_some(result)
    }

    pub fn evaluate(&self, inputs: &[f64]) -> f64 {
        match self {
            Self::Number(value) => *value,
            Self::Slider(i) => inputs[*i],
            Self::Negative(expr) => -expr.evaluate(inputs),
            Self::Binary(op, a, b) => op(a.evaluate(inputs), b.evaluate(inputs)),
        }
    }
}

struct Parser<'a> {
    tokens: &'a [&'a str],
    names: &'a [String],
}

impl Parser<'_> {
    fn take(&mut self, expected: &str) -> Option<()> {
        let (&token, remaining) = self.tokens.split_first()?;
        if token != expected {
            return None;
        }
        self.tokens = remaining;
        Some(())
    }

    fn expression(&mut self, minimum: u8) -> Option<Expression> {
        use Expression::*;
        let (&token, rest) = self.tokens.split_first()?;
        self.tokens = rest;
        let mut left = match token {
            "-" => Negative(Box::new(self.expression(3)?)),
            "(" => {
                let value = self.expression(0)?;
                self.take(")")?;
                value
            }
            "min" | "max" if self.take("(").is_some() => {
                let a = self.expression(0)?;
                self.take(",")?;
                let b = self.expression(0)?;
                self.take(")")?;
                // JS min and max propagate NaN. Rust's f64 methods skip it.
                let op: fn(f64, f64) -> f64 = if token == "min" {
                    |a, b| {
                        if a.is_nan() || b.is_nan() {
                            f64::NAN
                        } else {
                            a.min(b)
                        }
                    }
                } else {
                    |a, b| {
                        if a.is_nan() || b.is_nan() {
                            f64::NAN
                        } else {
                            a.max(b)
                        }
                    }
                };
                Binary(op, Box::new(a), Box::new(b))
            }
            _ if token.starts_with(|c: char| c.is_ascii_digit() || c == '.') => {
                Number(token.parse::<f64>().ok().filter(|v| v.is_finite())?)
            }
            _ => Slider(self.names.iter().position(|name| name == token)?),
        };
        loop {
            let (priority, op): (u8, fn(f64, f64) -> f64) = match self.tokens.first().copied() {
                Some("+") => (1, |a, b| a + b),
                Some("-") => (1, |a, b| a - b),
                Some("*") => (2, |a, b| a * b),
                Some("/") => (2, |a, b| a / b),
                _ => break,
            };
            if priority < minimum {
                break;
            }
            self.tokens = &self.tokens[1..];
            let right = self.expression(priority + 1)?;
            left = Binary(op, Box::new(left), Box::new(right));
        }
        Some(left)
    }
}
