//! A QR code for a link, as a square of dark and light modules the window draws.
use qrcode::{Color, EcLevel, QrCode};

/// A QR code: `width` by `width` modules, row by row, `true` for dark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Qr {
    /// Modules per side (without the quiet zone).
    pub width: usize,
    /// The modules, row by row.
    pub dark: Vec<bool>,
}

impl Qr {
    /// Encode `text` at medium error correction.
    pub fn new(text: &str) -> Result<Qr, qrcode::types::QrError> {
        let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M)?;
        Ok(Qr { width: code.width(), dark: code.to_colors().into_iter().map(|c| c == Color::Dark).collect() })
    }

    /// Whether the module at column `x`, row `y` is dark.
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < self.width && y < self.width && self.dark[y * self.width + x]
    }

    /// The code as text, two characters per module, with a quiet zone of `quiet` modules; for a
    /// terminal or a log.
    pub fn to_text(&self, quiet: usize) -> String {
        let n = self.width + 2 * quiet;
        let mut s = String::new();
        for y in 0..n {
            for x in 0..n {
                let d = x >= quiet && y >= quiet && self.is_dark(x - quiet, y - quiet);
                s.push_str(if d { "██" } else { "  " });
            }
            s.push('\n');
        }
        s
    }
}
