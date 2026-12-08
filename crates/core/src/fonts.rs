//! Bundled fonts. Only these are ever used, so text renders the same on
//! every machine. Host fonts are never consulted.

use resvg::usvg::{Font, FontData, FontFamily, FontKey, FontResolver};
use skrifa::{FontRef, MetadataProvider};

static INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
static INTER_BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");
/// The wide fallback font. Empty when the `cjk` feature is off, which saves
/// 8 MB and makes CJK text a validation error.
#[cfg(feature = "cjk")]
static NOTO_SC_REGULAR: &[u8] = include_bytes!("../assets/fonts/NotoSansSC-Regular.otf");
#[cfg(not(feature = "cjk"))]
static NOTO_SC_REGULAR: &[u8] = &[];

/// Which bundled family draws a run of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// Inter: Latin, Greek, Cyrillic and common symbols.
    Primary,
    /// Noto Sans SC: CJK and whatever else Inter lacks.
    Wide,
}

impl Face {
    /// The family name written into the SVG.
    pub fn family(self) -> &'static str {
        match self {
            Face::Primary => "Inter",
            Face::Wide => "Noto Sans SC",
        }
    }
}

/// Splits text into runs by the bundled face that covers each character.
/// Inter is preferred. Returns the first character no bundled font covers
/// as the error.
pub fn runs(text: &str) -> Result<Vec<(Face, String)>, char> {
    let primary = FontRef::new(INTER_REGULAR).expect("bundled Inter parses");
    let wide = (!NOTO_SC_REGULAR.is_empty())
        .then(|| FontRef::new(NOTO_SC_REGULAR).expect("bundled Noto Sans SC parses"));
    let primary_map = primary.charmap();
    let wide_map = wide.as_ref().map(|font| font.charmap());

    let mut out: Vec<(Face, String)> = Vec::new();
    for c in text.chars() {
        let face = if primary_map.map(c).is_some() {
            Face::Primary
        } else if wide_map.as_ref().is_some_and(|map| map.map(c).is_some()) {
            Face::Wide
        } else {
            return Err(c);
        };
        match out.last_mut() {
            Some((last, run)) if *last == face => run.push(c),
            _ => out.push((face, c.to_string())),
        }
    }
    Ok(out)
}

const KEY_REGULAR: FontKey = FontKey(0);
const KEY_BOLD: FontKey = FontKey(1);
const KEY_WIDE: FontKey = FontKey(2);

/// Resolves every font request to a bundled face. There is no fallback:
/// `runs` has already assigned each character to a face that covers it.
pub struct Bundled;

impl FontResolver for Bundled {
    fn select_font(&self, font: &Font) -> Option<FontKey> {
        let wide = font
            .families()
            .iter()
            .any(|f| matches!(f, FontFamily::Named(name) if name == Face::Wide.family()));
        Some(if wide {
            KEY_WIDE
        } else if font.weight() >= 600 {
            KEY_BOLD
        } else {
            KEY_REGULAR
        })
    }

    fn select_fallback(&self, _: char, _: &Font, _: &[FontKey]) -> Option<FontKey> {
        None
    }

    fn load(&self, key: FontKey) -> Option<FontData> {
        let bytes = match key {
            KEY_REGULAR => INTER_REGULAR,
            KEY_BOLD => INTER_BOLD,
            KEY_WIDE if !NOTO_SC_REGULAR.is_empty() => NOTO_SC_REGULAR,
            _ => return None,
        };
        Some(FontData::new(bytes, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "cjk")]
    #[test]
    fn splits_mixed_text_into_runs() {
        let r = runs("Done 完成 Ünï").unwrap();
        assert_eq!(
            r,
            vec![
                (Face::Primary, "Done ".to_string()),
                (Face::Wide, "完成".to_string()),
                (Face::Primary, " Ünï".to_string()),
            ]
        );
    }

    #[test]
    fn reports_uncovered_characters() {
        assert_eq!(runs("ok 😀"), Err('😀'));
    }
}
