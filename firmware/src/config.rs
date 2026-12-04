// --- Soil Moisture (SEN0308 @ D34) ---
pub const MOISTURE_DRY_RAW: u16 = 2816;
pub const MOISTURE_WET_RAW: u16 = 350; // Sesuaikan setelah celup probe SEN0308 ke air
pub const ADC_AVG_SAMPLES: usize = 16;

// --- pH Tanah + DMS (D35 & D13) ---
pub const PH_SLOPE: f32 = -0.0233;
pub const PH_INTERCEPT: f32 = 12.698;
pub const DMS_MEASURE_MS: u64 = 10_000;
pub const DMS_COOLDOWN_MS: u64 = 3_000;

// --- DS18B20 (D4 / 1-Wire) ---
// Konversi suhu dipicu pada detik ke-8,5 agar tepat selesai (>750ms) sebelum snapshot di detik ke-10
pub const DS18B20_TRIGGER_AT_MS: u64 = 8_500;

// --- NPK Serial (D16 / UART2 9600 bps) ---
pub const NPK_BAUDRATE: u32 = 9_600;
pub const NPK_TIMEOUT_MS: u64 = 3_000;

// --- Gravity TDS/EC V1.0 (SEN0244 @ D33) ---
pub const ADC_VREF: f32 = 3.3;
pub const TDS_SAMPLE_COUNT: usize = 30;
pub const TDS_SAMPLE_INTERVAL_MS: u64 = 100;
pub const TDS_DEFAULT_TEMP_C: f32 = 25.0;
pub const TDS_K_VALUE: f32 = 1.0;
