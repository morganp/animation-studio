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
    fn rejects_everything_else() {
        for bad in ["red", "#ffff", "#gggggg", "fff", "", "#", "rgb(0,0,0)", "#ffé"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
