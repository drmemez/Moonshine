//! A save section as a tree. Numbers and strings keep the exact text the game
//! wrote, objects keep their key order, and the game writes no whitespace, so
//! writing an untouched tree back gives the same bytes.

use anyhow::{Result, bail};

use super::err;

#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    /// The number as written, e.g. `-25.000000` or `4294967295`.
    Num(String),
    /// The text between the quotes, escapes left as written.
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn parse(t: &[u8]) -> Result<J> {
        let mut p = Parser { t, i: 0 };
        let v = p.value()?;
        if p.i != t.len() {
            bail!(err::layout("A save section has text after its end."));
        }
        Ok(v)
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        match self {
            J::Null => out.extend_from_slice(b"null"),
            J::Bool(true) => out.extend_from_slice(b"true"),
            J::Bool(false) => out.extend_from_slice(b"false"),
            J::Num(n) => out.extend_from_slice(n.as_bytes()),
            J::Str(s) => {
                out.push(b'"');
                out.extend_from_slice(s.as_bytes());
                out.push(b'"');
            }
            J::Arr(a) => {
                out.push(b'[');
                for (k, v) in a.iter().enumerate() {
                    if k > 0 {
                        out.push(b',');
                    }
                    v.write(out);
                }
                out.push(b']');
            }
            J::Obj(m) => {
                out.push(b'{');
                for (k, (key, v)) in m.iter().enumerate() {
                    if k > 0 {
                        out.push(b',');
                    }
                    out.push(b'"');
                    out.extend_from_slice(key.as_bytes());
                    out.extend_from_slice(b"\":");
                    v.write(out);
                }
                out.push(b'}');
            }
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }

    // ---- building values the way the game writes them

    pub fn int(v: i64) -> J {
        J::Num(v.to_string())
    }

    pub fn uint(v: u64) -> J {
        J::Num(v.to_string())
    }

    /// A float as the game prints it: the f32 value with six decimals.
    pub fn float(v: f64) -> J {
        J::Num(fmt_float(v))
    }

    pub fn str(s: &str) -> J {
        J::Str(s.to_owned())
    }

    /// `{"$data":"0x1234abcd"}`, the way the game writes a hash.
    pub fn hex32(v: u32) -> J {
        J::Obj(vec![("$data".into(), J::Str(format!("0x{v:08x}")))])
    }

    // ---- reading

    pub fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut J> {
        match self {
            J::Obj(m) => m.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The value at `key`, or a layout error naming the key.
    pub fn key(&self, key: &str) -> Result<&J> {
        self.get(key).ok_or_else(|| err::layout(format!("The save has no {key} where Moonshine expects it.")).into())
    }

    pub fn key_mut(&mut self, key: &str) -> Result<&mut J> {
        if self.get(key).is_none() {
            bail!(err::layout(format!("The save has no {key} where Moonshine expects it.")));
        }
        Ok(self.get_mut(key).unwrap())
    }

    /// Follows object keys in order.
    pub fn path(&self, keys: &[&str]) -> Result<&J> {
        keys.iter().try_fold(self, |v, k| v.key(k))
    }

    pub fn path_mut(&mut self, keys: &[&str]) -> Result<&mut J> {
        let mut v = self;
        for k in keys {
            v = v.key_mut(k)?;
        }
        Ok(v)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            J::Num(n) => n.parse().ok().or_else(|| n.parse::<f64>().ok().filter(|f| f.fract() == 0.0).map(|f| f as i64)),
            J::Bool(b) => Some(*b as i64),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            J::Num(n) => n.parse().ok(),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            J::Num(n) => n.parse().ok(),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            J::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&Vec<J>> {
        match self {
            J::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_arr_mut(&mut self) -> Option<&mut Vec<J>> {
        match self {
            J::Arr(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_obj(&self) -> Option<&Vec<(String, J)>> {
        match self {
            J::Obj(m) => Some(m),
            _ => None,
        }
    }

    pub fn as_obj_mut(&mut self) -> Option<&mut Vec<(String, J)>> {
        match self {
            J::Obj(m) => Some(m),
            _ => None,
        }
    }

    pub fn is_obj(&self) -> bool {
        matches!(self, J::Obj(_))
    }

    /// The hash in `{"$data":"0x…"}`.
    pub fn hex(&self) -> Option<u32> {
        let s = self.get("$data")?.as_str()?;
        u32::from_str_radix(s.strip_prefix("0x").unwrap_or(s), 16).ok()
    }

    /// The elements of a list the game writes either bare (`[…]`) or typed
    /// (`{"$content":"int_array","$data":[…]}`). A typed list with no
    /// elements has no `$data` at all.
    pub fn items(&self) -> &[J] {
        match self {
            J::Arr(a) => a,
            J::Obj(_) => self.get("$data").and_then(J::as_arr).map_or(&[], Vec::as_slice),
            _ => &[],
        }
    }

    /// The elements of a bare or typed list, to change in place. A typed list
    /// without `$data` gets one at its end, as the game writes it.
    pub fn items_mut(&mut self) -> Result<&mut Vec<J>> {
        match self {
            J::Arr(a) => Ok(a),
            J::Obj(m) => {
                if !m.iter().any(|(k, _)| k == "$data") {
                    m.push(("$data".into(), J::Arr(Vec::new())));
                }
                let v = m.iter_mut().find(|(k, _)| k == "$data").map(|(_, v)| v).unwrap();
                v.as_arr_mut().ok_or_else(|| err::layout("A save list is not a list.").into())
            }
            _ => bail!(err::layout("A save list is not a list.")),
        }
    }

    /// The numbers of a bare or typed list as i64 (other elements as 0).
    pub fn ints(&self) -> Vec<i64> {
        self.items().iter().map(|v| v.as_i64().unwrap_or(0)).collect()
    }

    /// Sets `key` on an object, appending it when missing.
    pub fn set(&mut self, key: &str, value: J) -> Result<()> {
        let m = self.as_obj_mut().ok_or_else(|| anyhow::Error::from(err::layout("A save value is not an object.")))?;
        match m.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => *v = value,
            None => m.push((key.to_owned(), value)),
        }
        Ok(())
    }

    pub fn remove(&mut self, key: &str) -> Option<J> {
        let m = self.as_obj_mut()?;
        let at = m.iter().position(|(k, _)| k == key)?;
        Some(m.remove(at).1)
    }
}

/// `'%.6f' % float32(v)`: the game's float text.
pub fn fmt_float(v: f64) -> String {
    let v = v as f32 as f64;
    let s = format!("{v:.6}");
    if s == "-0.000000" { "0.000000".into() } else { s }
}

struct Parser<'a> {
    t: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn bad<T>(&self) -> Result<T> {
        bail!(err::layout(format!("A save section is not readable at byte {}.", self.i)))
    }

    fn eat(&mut self, c: u8) -> Result<()> {
        if self.t.get(self.i) != Some(&c) {
            return self.bad();
        }
        self.i += 1;
        Ok(())
    }

    fn string(&mut self) -> Result<String> {
        self.eat(b'"')?;
        let start = self.i;
        while let Some(&c) = self.t.get(self.i) {
            match c {
                b'\\' => self.i += 2,
                b'"' => {
                    let s = std::str::from_utf8(&self.t[start..self.i]).map_err(|_| err::layout("A save text is not UTF-8."))?;
                    self.i += 1;
                    return Ok(s.to_owned());
                }
                _ => self.i += 1,
            }
        }
        self.bad()
    }

    fn value(&mut self) -> Result<J> {
        match self.t.get(self.i) {
            Some(b'{') => {
                self.i += 1;
                let mut m = Vec::new();
                if self.t.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(J::Obj(m));
                }
                loop {
                    let k = self.string()?;
                    self.eat(b':')?;
                    m.push((k, self.value()?));
                    match self.t.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(J::Obj(m));
                        }
                        _ => return self.bad(),
                    }
                }
            }
            Some(b'[') => {
                self.i += 1;
                let mut a = Vec::new();
                if self.t.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(J::Arr(a));
                }
                loop {
                    a.push(self.value()?);
                    match self.t.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(J::Arr(a));
                        }
                        _ => return self.bad(),
                    }
                }
            }
            Some(b'"') => Ok(J::Str(self.string()?)),
            Some(b't') if self.t[self.i..].starts_with(b"true") => {
                self.i += 4;
                Ok(J::Bool(true))
            }
            Some(b'f') if self.t[self.i..].starts_with(b"false") => {
                self.i += 5;
                Ok(J::Bool(false))
            }
            Some(b'n') if self.t[self.i..].starts_with(b"null") => {
                self.i += 4;
                Ok(J::Null)
            }
            Some(c) if *c == b'-' || c.is_ascii_digit() => {
                let start = self.i;
                while self.t.get(self.i).is_some_and(|c| matches!(c, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
                    self.i += 1;
                }
                Ok(J::Num(String::from_utf8_lossy(&self.t[start..self.i]).into_owned()))
            }
            _ => self.bad(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_back_the_same_bytes() {
        let t = br#"{"a":[1,-2.500000,{"b":"0x00ff"}],"c":{"$content":"int_array"},"d":true,"e":null,"f":[]}"#;
        assert_eq!(J::parse(t).unwrap().to_bytes(), t);
    }

    #[test]
    fn typed_lists_gain_data_at_their_end() {
        let mut v = J::parse(br#"{"$content":"int_array"}"#).unwrap();
        assert!(v.items().is_empty());
        v.items_mut().unwrap().push(J::int(7));
        assert_eq!(v.to_bytes(), br#"{"$content":"int_array","$data":[7]}"#);
    }

    #[test]
    fn floats_have_six_decimals() {
        assert_eq!(fmt_float(200.0), "200.000000");
        assert_eq!(fmt_float(0.52), "0.520000");
        assert_eq!(fmt_float(-0.0), "0.000000");
        assert_eq!(fmt_float(1.0 / 3.0), "0.333333");
    }
}
