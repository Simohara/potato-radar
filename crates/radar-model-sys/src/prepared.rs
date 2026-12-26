//! Public snapshot stub: neutral fallback outputs with no private formulas or native library.
pub fn run(op: u32, fields: &[f64], _data: &[f64]) -> [f64; 8] {
    let mut out = [f64::NAN; 8];
    match op {
        1 => out[0] = 50.0,
        4 => {
            out[0] = 50.0;
            out[1] = 0.0;
        }
        5 => out[0] = 0.0,
        7 if fields.get(1) == Some(&2.0) => {
            out[0] = 1.0;
            out[1] = 1.0;
            out[2] = 1.0;
        }
        8 => out[0] = fields.first().copied().filter(|x| x.is_finite()).unwrap_or(50.0),
        10 | 11 | 18 | 34 => out[0] = 0.0,
        12 => {
            out[0] = 0.0;
            out[1] = 0.5;
            out[2] = 0.0;
        }
        15 | 33 => out[0] = fields.first().copied().unwrap_or(0.5),
        16 | 17 => out[0] = fields.first().copied().unwrap_or(0.0),
        19 => {
            out[0] = 50.0;
            out[1] = 50.0;
            out[2] = 0.0;
        }
        _ => {}
    }
    out
}

pub fn own(_all_accounts: bool, _win_rate: Option<f64>, _estimate: Option<(f64, f64)>, _rows: &[[f64; 8]]) -> f64 {
    0.0
}

pub fn own_at(whole: f64, _sec: f64) -> f64 {
    whole
}

pub fn number(op: u32, fields: &[f64]) -> f64 {
    run(op, fields, &[])[0]
}

pub fn get(x: f64) -> Option<f64> {
    (!x.is_nan()).then_some(x)
}

pub fn put(x: Option<f64>) -> f64 {
    x.unwrap_or(f64::NAN)
}

pub fn kind(c: Option<&str>) -> f64 {
    ["dd", "ca", "bb", "cv", "ss"].iter().position(|&k| Some(k) == c).map_or(f64::NAN, |i| i as f64)
}
