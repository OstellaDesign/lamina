//! sRGB swatches shared by the desktop studios and their headless exports.

// Codex Chromatica in the ARMISTICE config.
pub const STYGIAN: u32 = 0x050404;
pub const EIGENGRAU: u32 = 0x16161d;
pub const SERAPH: u32 = 0x110c11;
pub const PRUINA: u32 = 0xd1c4d1;
pub const ASPHODEL: u32 = 0xc9bcc9;
pub const ARGENT: u32 = 0xd8dde6;
pub const FORNAX: u32 = 0xe67e5a;
pub const VISCERA: u32 = 0xe65a7e;
pub const ARCANUM: u32 = 0x7e5ae6;
pub const FULMEN: u32 = 0x5a7ee6;
pub const ARGILLA: u32 = 0xf0b19c;
pub const CARO: u32 = 0xf09cb1;
pub const AETHER: u32 = 0xb19cf0;
pub const STASIS: u32 = 0x9cb1f0;
pub const OPHANIM: u32 = 0xe6c25a;
pub const LUMEN: u32 = 0xfcfdbf;
pub const HALCYON: u32 = 0x7ef7fb;
pub const ACHERON: u32 = 0x2d3f73;
pub const NYX: u32 = 0x3f2d73;
pub const OBOLUS: u32 = 0x464b50;
pub const COCYTUS: u32 = 0x06051a;
pub const VULCANUM: u32 = 0x400505;
pub const BOREALIS: u32 = 0x050540;
pub const CALCINATIO: u32 = 0xf67f7f;
pub const LIMEN: u32 = 0xbbbbbb;

// The extended sRGB tokens in AETHER/src/styles/tokens.css.
pub const CINIS_AA: u32 = 0x8a848a;
pub const VELUM: u32 = 0x08090d;
pub const UMBRA: u32 = 0x1b1d26;
pub const PROFUNDUS: u32 = 0x2a2c39;
pub const ANIMA_FORNAX: u32 = 0x2f1d19;
pub const ALBEDO: u32 = 0x3d3d47;
pub const AURUM_IGNIS: u32 = 0x7d5530;
pub const AURUM_LENIS: u32 = 0xc8b878;
pub const NUPTIAE_AURANTIA: u32 = 0xd6625d;
pub const NUPTIAE_PURPUREA: u32 = 0xc65ea6;

// Light Instrument swatches in the ARMISTICE brand guidelines.
pub const LIGHT_INSTRUMENT_PANEL: u32 = 0xfcfbf5;
pub const LIGHT_INSTRUMENT_SURFACE: u32 = 0xf2efe7;
pub const LIGHT_INSTRUMENT_INK: u32 = 0x292b31;

pub const fn rgb(color: u32) -> [u8; 3] {
    let [_, r, g, b] = color.to_be_bytes();
    [r, g, b]
}

pub const fn rgba(color: u32) -> [u8; 4] {
    let [r, g, b] = rgb(color);
    [r, g, b, u8::MAX]
}
