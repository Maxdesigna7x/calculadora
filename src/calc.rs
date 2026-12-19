use rust_decimal::Decimal as D;

type Value = Result<D, &'static str>;
const RANGE: &str = "Fuera de rango";
const INVALID: &str = "Revisa la operación";

struct Parser<'a>(std::iter::Peekable<std::str::Chars<'a>>);
impl Parser<'_> {
    // Each level consumes only its own operators, leaving ')' to its caller.
    fn sum(&mut self) -> Value {
        let mut a = self.product()?.0;
        while let Some(op @ ('+' | '-')) = self.0.next_if(|c| matches!(c, '+' | '-')) {
            let mut b = self.product()?;
            // In 200 + 10%, the percentage is relative to 200.
            if b.1 {
                b.0 = a.checked_mul(b.0).ok_or(RANGE)?;
            }
            a = if op == '+' {
                a.checked_add(b.0)
            } else {
                a.checked_sub(b.0)
            }
            .ok_or(RANGE)?;
        }
        Ok(a)
    }
    fn product(&mut self) -> Result<(D, bool), &'static str> {
        let mut a = self.atom()?;
        while let Some(op) = self.0.next_if(|c| matches!(c, '*' | '/')) {
            let b = self.atom()?.0;
            if op == '/' && b.is_zero() {
                return Err("No se puede dividir entre cero");
            }
            a = (
                if op == '*' {
                    a.0.checked_mul(b)
                } else {
                    a.0.checked_div(b)
                }
                .ok_or(RANGE)?,
                false,
            );
        }
        Ok(a)
    }
    fn atom(&mut self) -> Result<(D, bool), &'static str> {
        let negative = self.0.next_if_eq(&'-').is_some();
        let mut n = if self.0.next_if_eq(&'(').is_some() {
            let n = self.sum()?;
            self.0.next_if_eq(&')').ok_or(INVALID)?;
            n
        } else {
            let mut s = String::new();
            while let Some(c) = self.0.next_if(|c| c.is_ascii_digit() || *c == '.') {
                s.push(c)
            }
            if s.is_empty() {
                return Err(INVALID);
            }
            D::from_str_exact(&s).map_err(|_| RANGE)?
        };
        let percent = self.0.next_if_eq(&'%').is_some();
        if percent {
            n = n.checked_div(D::ONE_HUNDRED).ok_or(RANGE)?
        }
        Ok((if negative { -n } else { n }, percent))
    }
}
pub fn evaluate(s: &str) -> Result<String, &'static str> {
    let mut p = Parser(s.chars().peekable());
    let n = p.sum()?;
    if p.0.next().is_some() {
        return Err(INVALID);
    }
    Ok(n.normalize().to_string())
}

#[derive(Default)]
pub struct Calc {
    pub input: String,
    pub done: bool,
    pub history: Vec<(String, String)>,
}
impl Calc {
    pub fn press(&mut self, key: char) {
        if key == '=' {
            if !self.done
                && let Ok(result) = evaluate(&self.input)
            {
                self.history.insert(0, (self.input.clone(), result.clone()));
                self.history.truncate(10);
                self.input = result;
                self.done = true;
            }
            return;
        }
        if key == 'C' || (self.done && matches!(key, '0'..='9' | '.' | '(' | 'p')) {
            self.input.clear()
        }
        self.done = false;
        let s = &mut self.input;
        if key == 'b' {
            s.pop();
            return;
        }
        if s.len() >= 120 {
            return;
        }
        let end = s.ends_with(|c: char| c.is_ascii_digit() || matches!(c, ')' | '%' | '.'));
        let open = s.matches('(').count() > s.matches(')').count();
        let key = if key == 'p' {
            if open && end { ')' } else { '(' }
        } else {
            key
        };
        match key {
            '0'..='9' | '.' => {
                if s.ends_with([')', '%']) {
                    s.push('*')
                }
                let last = s.rsplit(['+', '-', '/', '*', '(']).next().unwrap_or("");
                if key == '.' {
                    if last.contains('.') {
                        return;
                    }
                    if last.is_empty() {
                        s.push('0')
                    }
                } else if last == "0" {
                    s.pop();
                }
                s.push(key)
            }
            '(' => {
                if end {
                    s.push('*')
                }
                s.push('(')
            }
            ')' if end && open => s.push(key),
            '%' if end && !s.ends_with('%') => s.push(key),
            '+' | '-' | '*' | '/' => {
                if end || (key == '-' && !s.ends_with('-')) {
                    s.push(key)
                } else if s.ends_with(['+', '-', '*', '/']) {
                    let base = s.trim_end_matches(['+', '-', '*', '/']);
                    if !base.is_empty() && !base.ends_with('(') {
                        s.truncate(base.len());
                        s.push(key)
                    }
                }
            }
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn run(keys: &str) -> Calc {
        let mut c = Calc::default();
        for k in keys.chars() {
            c.press(k)
        }
        c
    }
    #[test]
    fn arithmetic() {
        for (s, r) in [
            ("200/1000", "0.2"),
            ("1000/200", "5"),
            ("0.1+0.2", "0.3"),
            ("2+3*4", "14"),
            ("2(3+4)", "14"),
            ("200-15%", "170"),
            ("200*10%", "20"),
            ("5*-2", "-10"),
            ("p2+3p*4", "20"),
            ("20+10%", "22"),
        ] {
            assert_eq!(evaluate(&run(s).input).as_deref(), Ok(r), "{s}");
        }
    }
    #[test]
    fn editing() {
        for (s, r) in [
            ("2+3=*4=", "20"),
            ("3+4=9", "9"),
            ("1.2.3b", "1.2"),
            ("12C.2", "0.2"),
            ("2+*3=", "6"),
        ] {
            assert_eq!(run(s).input, r)
        }
        assert_eq!(run("2+2==").history.len(), 1);
    }
    #[test]
    fn invalid() {
        for s in ["1/0", "2+", "(3", "99999999999999999999999999999"] {
            assert!(evaluate(s).is_err())
        }
    }
}
