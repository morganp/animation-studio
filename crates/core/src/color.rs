//! Colour parsing. Only "#rgb" and "#rrggbb" are accepted, so every colour
//! has one meaning in every output format.

/// Parses "#rgb" or "#rrggbb" into red, green, blue.
pub fn parse(s: &str) -> Option<[u8; 3]> {
    let hex = s.strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |i: usize| u8::from_str_radix(&hex[i..i + 1], 16).ok();
    match hex.len() {
        3 => Some([digit(0)? * 17, digit(1)? * 17, digit(2)? * 17]),
        6 => Some([
            digit(0)? * 16 + digit(1)?,
            digit(2)? * 16 + digit(3)?,
            digit(4)? * 16 + digit(5)?,
        ]),
        _ => None,
    }
}

/// Formats a colour as lower case "#rrggbb".
pub fn format(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// Normalises a paint value: a colour becomes "#rrggbb", "none" stays "none".
pub fn normalise_paint(s: &str) -> Option<String> {
    if s == "none" {
        Some("none".to_string())
    } else {
        parse(s).map(format)
    }
}

fn to_linear(c: u8) -> f64 {
    let v = f64::from(c) / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn from_linear(v: f64) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

fn to_oklab(rgb: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = rgb.map(to_linear);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

fn from_oklab(lab: [f64; 3]) -> [u8; 3] {
    let [l, a, b] = lab;
    let l_ = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m_ = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s_ = (l - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        from_linear(4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_),
        from_linear(-1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_),
        from_linear(-0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701_0 * s_),
    ]
}

/// Mixes two colours in Oklab, which keeps midpoints from going muddy.
/// `u` is 0 for `a` and 1 for `b`.
pub fn mix(a: [u8; 3], b: [u8; 3], u: f64) -> [u8; 3] {
    if u <= 0.0 {
        return a;
    }
    if u >= 1.0 {
        return b;
    }
    let (x, y) = (to_oklab(a), to_oklab(b));
    from_oklab([0, 1, 2].map(|i| x[i] + (y[i] - x[i]) * u))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_short_and_long() {
        assert_eq!(parse("#fff"), Some([255, 255, 255]));
        assert_eq!(parse("#0F766E"), Some([15, 118, 110]));
        assert_eq!(normalise_paint("#C41"), Some("#cc4411".to_string()));
        assert_eq!(normalise_paint("none"), Some("none".to_string()));
    }

    #[test]
    fn mixes_through_oklab() {
        let (teal, orange) = ([15, 118, 110], [194, 65, 12]);
        assert_eq!(mix(teal, orange, 0.0), teal);
        assert_eq!(mix(teal, orange, 1.0), orange);
        assert_eq!(mix([0, 0, 0], [255, 255, 255], 1.0), [255, 255, 255]);
        // Round trip through Oklab is exact to the byte.
        for c in [teal, orange, [255, 255, 255], [0, 0, 0], [1, 2, 3]] {
            assert_eq!(from_oklab(to_oklab(c)), c);
        }
        let grey = mix([0, 0, 0], [255, 255, 255], 0.5);
        assert!(grey[0] == grey[1] && grey[1] == grey[2], "{grey:?}");
    }

    #[test]
    fn rejects_everything_else() {
        for bad in ["red", "#ffff", "#gggggg", "fff", "", "#", "rgb(0,0,0)", "#ffé"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
