//! How Coach identifies itself in a FIT file: by numbers. Its name is not in there, as the
//! file may be published (the owner, 2026-12-24).

/// Product number under the `development` manufacturer.
pub const PRODUCT: u16 = 1;
/// Serial number: one rider, one installation.
pub const SERIAL: u32 = 1;
/// Identifies the app as the author of its developer fields. A fixed random
/// UUID; changing it makes platforms see a different field.
pub const APPLICATION_ID: [u8; 16] = [
    0x8c, 0x1f, 0x4a, 0x2e, 0x5b, 0x7d, 0x4e, 0x61, 0x9a, 0x3c, 0x0d, 0x62, 0xf4, 0x17, 0xb8, 0x55,
];
/// Index of that developer within the file.
pub const DEVELOPER_INDEX: u8 = 0;
/// Field number of the second power stream.
pub const POWER2_FIELD: u8 = 0;
/// Its name, which intervals.icu recognises.
pub const POWER2_NAME: &str = "Power2";
/// Its unit.
pub const POWER2_UNITS: &str = "watts";
