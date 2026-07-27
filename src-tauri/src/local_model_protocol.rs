pub const MAGIC: [u8; 4] = *b"YAI1";
pub const VERSION: u16 = 1;
pub const SAMPLE_RATE_HZ: u32 = 16_000;
pub const MAX_DURATION_SECONDS: u32 = 30;
pub const MIN_SAMPLES: usize = SAMPLE_RATE_HZ as usize / 4;
pub const MAX_SAMPLES: usize = SAMPLE_RATE_HZ as usize * MAX_DURATION_SECONDS as usize;
