//! Protokol serialisasi **NDJSON** (*Newline-Delimited JSON*) untuk komunikasi serial
//! USB dari node ESP32 ke Gateway (Modul 2) atau monitor laptop.
//!
//! Memisahkan pemformatan JSON murni (`core::fmt::Display`, tanpa I/O) dari efek samping
//! pencetakan serial (`esp_println::println!`) sehingga hanya diperlukan satu pemanggilan
//! `println!` per pesan utuh tanpa `print!` terpotong.

use core::fmt::{self, Display, Formatter};

use esp_println::println;

use crate::http::unix_secs_to_utc_parts;
use crate::sensors::{
    moisture::MoistureReading, npk::NpkReading, ph_dms::PhReading, tds_ec::TdsEcReading,
    temperature::TemperatureReading,
};

/// Payload progres detik demi detik selama fase pengukuran aktif (`Measuring`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Nomor urut siklus aktif.
    pub cycle: u32,
    /// Waktu yang telah berlalu dalam detik.
    pub elapsed_s: u32,
    /// Total durasi fase pengukuran dalam detik.
    pub total_s: u32,
}

impl Display for Progress {
    /// Memformat pesan progres sebagai satu objek JSON secara murni tanpa I/O.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{\"type\":\"progress\",\"cycle\":{},\"elapsed_s\":{},\"total_s\":{}}}",
            self.cycle, self.elapsed_s, self.total_s
        )
    }
}

/// Stempel waktu yang dihasilkan langsung oleh node ESP32.
///
/// `uptime_ms` selalu tersedia dari pewaktu internal ESP32 sejak booting, sedangkan
/// `unix_ms` (serta representasi ISO-8601 UTC) terisi otomatis setelah header HTTP `Date`
/// pertama diterima dari server Gateway Modul 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeTimestamp {
    /// Durasi perangkat berjalan sejak booting dalam milidetik.
    pub uptime_ms: u64,
    /// Stempel waktu Unix UTC dalam milidetik hasil sinkronisasi header HTTP `Date`,
    /// atau `None` sebelum sinkronisasi pertama berhasil.
    pub unix_ms: Option<u64>,
}

/// Koordinat lokasi stasioner node sensor dalam derajat desimal (**WGS84**).
///
/// Karena board ESP32 DevKit V1 tidak dilengkapi modul GPS satelit eksternal (seperti
/// `NEO-6M`), koordinat titik pemasangan stasioner dikonfigurasi secara eksplisit melalui
/// `NODE_LAT` dan `NODE_LON` di `.cargo/esp-config.toml` dengan label sumber `"configured"`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaticLocation {
    /// Garis lintang (`-90.0..=90.0`, derajat desimal WGS84).
    pub lat: f64,
    /// Garis bujur (`-180.0..=180.0`, derajat desimal WGS84).
    pub lon: f64,
}

/// Mem-parsing string `NODE_LAT` dan `NODE_LON` menjadi `StaticLocation` valid pada rentang
/// WGS84 (`lat ∈ [-90, 90]`, `lon ∈ [-180, 180]`) secara murni tanpa mutasi.
pub fn parse_location(lat_str: &str, lon_str: &str) -> Option<StaticLocation> {
    let lat: f64 = lat_str.trim().parse().ok()?;
    let lon: f64 = lon_str.trim().parse().ok()?;
    if lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
    {
        Some(StaticLocation { lat, lon })
    } else {
        None
    }
}

/// Kumpulan lengkap hasil pembacaan kelima sensor tanah pada akhir satu siklus pengukuran.
pub struct Snapshot {
    /// Nomor urut siklus pengukuran.
    pub cycle: u32,
    /// Hasil pembacaan kelembapan tanah (`SEN0308 @ D34`).
    pub moisture: MoistureReading,
    /// Hasil pembacaan suhu tanah (`DS18B20 @ D4`), `None` jika sensor gagal/CRC invalid.
    pub temperature: Option<TemperatureReading>,
    /// Hasil pembacaan indeks NPK komposit (`NPK Serial @ D16`), `None` jika timeout.
    pub npk: Option<NpkReading>,
    /// Hasil pembacaan pH tanah (`pH + DMS @ D35/D13`).
    pub ph: PhReading,
    /// Hasil pembacaan EC & TDS (`SEN0244 @ D32`) dengan kompensasi suhu.
    pub tds_ec: TdsEcReading,
    /// Stempel waktu perangkat (`uptime_ms` + sinkronisasi UTC dari header HTTP `Date`).
    pub timestamp: NodeTimestamp,
    /// Koordinat statis titik pemasangan perangkat (`None` jika `NODE_LAT`/`NODE_LON` kosong).
    pub location: Option<StaticLocation>,
}

/// Memformat bagian JSON kelembapan tanah secara murni.
fn fmt_moisture(f: &mut Formatter<'_>, cycle: u32, m: MoistureReading) -> fmt::Result {
    if m.pct.is_finite() {
        write!(
            f,
            "{{\"type\":\"snapshot\",\"cycle\":{},\"soil_moisture\":{{\"status\":\"ok\",\"raw\":{},\"pct\":{:.1}}},",
            cycle, m.raw, m.pct
        )
    } else {
        write!(
            f,
            "{{\"type\":\"snapshot\",\"cycle\":{},\"soil_moisture\":{{\"status\":\"error\",\"raw\":{},\"pct\":null}},",
            cycle, m.raw
        )
    }
}

/// Memformat bagian JSON suhu tanah secara murni.
fn fmt_temperature(f: &mut Formatter<'_>, temp: Option<TemperatureReading>) -> fmt::Result {
    match temp {
        Some(t) if t.celsius.is_finite() => {
            write!(
                f,
                "\"temperature\":{{\"status\":\"ok\",\"c\":{:.2}}},",
                t.celsius
            )
        }
        _ => write!(f, "\"temperature\":{{\"status\":\"error\",\"c\":null}},"),
    }
}

/// Memformat bagian JSON indeks kesuburan NPK komposit secara murni.
fn fmt_npk(f: &mut Formatter<'_>, npk: Option<NpkReading>) -> fmt::Result {
    match npk {
        Some(n) if n.npk_pct.is_finite() => write!(
            f,
            "\"npk\":{{\"status\":\"ok\",\"category_code\":{},\"category\":\"{}\",\"npk_pct\":{:.2}}},",
            n.category_code, n.category, n.npk_pct
        ),
        _ => write!(
            f,
            "\"npk\":{{\"status\":\"timeout\",\"category_code\":null,\"category\":null,\"npk_pct\":null}},"
        ),
    }
}

/// Memformat bagian JSON pH tanah secara murni.
fn fmt_ph(f: &mut Formatter<'_>, ph: PhReading) -> fmt::Result {
    match ph.value {
        Some(v) if v.is_finite() => write!(
            f,
            "\"ph\":{{\"status\":\"ok\",\"raw_12bit\":{},\"adc_10bit\":{},\"value\":{:.1}}},",
            ph.raw_12bit, ph.adc_10bit, v
        ),
        _ => write!(
            f,
            "\"ph\":{{\"status\":\"out_of_range\",\"raw_12bit\":{},\"adc_10bit\":{},\"value\":null}},",
            ph.raw_12bit, ph.adc_10bit
        ),
    }
}

/// Memformat bagian JSON TDS/EC secara murni.
fn fmt_tds_ec(f: &mut Formatter<'_>, tds_ec: TdsEcReading) -> fmt::Result {
    if tds_ec.voltage.is_finite() && tds_ec.ec_ms_cm.is_finite() && tds_ec.tds_ppm.is_finite() {
        write!(
            f,
            "\"tds_ec\":{{\"status\":\"ok\",\"raw_12bit\":{},\"voltage\":{:.3},\"ec_ms_cm\":{:.3},\"tds_ppm\":{:.1},\"temp_compensated\":{}}},",
            tds_ec.raw_12bit,
            tds_ec.voltage,
            tds_ec.ec_ms_cm,
            tds_ec.tds_ppm,
            tds_ec.temp_compensated
        )
    } else {
        write!(
            f,
            "\"tds_ec\":{{\"status\":\"error\",\"raw_12bit\":{},\"voltage\":null,\"ec_ms_cm\":null,\"tds_ppm\":null,\"temp_compensated\":{}}},",
            tds_ec.raw_12bit, tds_ec.temp_compensated
        )
    }
}

/// Memformat bagian JSON stempel waktu perangkat (`uptime_ms` dan UTC sinkronisasi HTTP `Date`).
fn fmt_timestamp(f: &mut Formatter<'_>, ts: NodeTimestamp) -> fmt::Result {
    match ts.unix_ms {
        Some(unix_ms) => {
            let (year, month, day, hour, minute, second) = unix_secs_to_utc_parts(unix_ms / 1_000);
            write!(
                f,
                "\"timestamp\":{{\"uptime_ms\":{},\"unix_ms\":{},\"iso_utc\":\"{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z\",\"source\":\"http_date_sync\"}},",
                ts.uptime_ms, unix_ms, year, month, day, hour, minute, second
            )
        }
        None => write!(
            f,
            "\"timestamp\":{{\"uptime_ms\":{},\"unix_ms\":null,\"iso_utc\":null,\"source\":\"uptime_only\"}},",
            ts.uptime_ms
        ),
    }
}

/// Memformat bagian JSON koordinat statis perangkat dan menutup objek JSON snapshot secara murni.
fn fmt_location(f: &mut Formatter<'_>, loc: Option<StaticLocation>) -> fmt::Result {
    match loc {
        Some(coords) if coords.lat.is_finite() && coords.lon.is_finite() => write!(
            f,
            "\"location\":{{\"source\":\"configured\",\"lat\":{:.6},\"lon\":{:.6}}}}}",
            coords.lat, coords.lon
        ),
        _ => write!(
            f,
            "\"location\":{{\"source\":\"unconfigured\",\"lat\":null,\"lon\":null}}}}"
        ),
    }
}

impl Display for Snapshot {
    /// Memformat seluruh `Snapshot` menjadi satu baris objek JSON utuh secara murni.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        fmt_moisture(f, self.cycle, self.moisture)?;
        fmt_temperature(f, self.temperature)?;
        fmt_npk(f, self.npk)?;
        fmt_ph(f, self.ph)?;
        fmt_tds_ec(f, self.tds_ec)?;
        fmt_timestamp(f, self.timestamp)?;
        fmt_location(f, self.location)
    }
}

/// Memancarkan satu baris JSON progres siklus melalui keluaran serial ESP32.
pub fn emit_progress(cycle: u32, elapsed_s: u32, total_s: u32) {
    let progress = Progress {
        cycle,
        elapsed_s,
        total_s,
    };
    println!("{progress}");
}

/// Payload status konektivitas Wi-Fi yang diformat murni sebagai satu baris NDJSON.
pub struct WifiStatus<'a> {
    /// Status Wi-Fi (`"connecting"`, `"connected"`, `"disconnected"`, `"disabled"`).
    pub status: &'a str,
    /// Rincian tambahan seperti SSID, alamat IPv4, atau alasan gagal.
    pub detail: &'a str,
}

impl Display for WifiStatus<'_> {
    /// Memformat status Wi-Fi sebagai satu objek JSON tanpa efek samping cetak serial.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{\"type\":\"wifi\",\"status\":\"{}\",\"detail\":\"{}\"}}",
            self.status, self.detail
        )
    }
}

/// Payload hasil transaksi HTTP POST ke Gateway Modul 2 untuk serialisasi NDJSON murni.
pub struct HttpStatus<'a> {
    /// Nomor urut siklus snapshot yang dikirim.
    pub cycle: u32,
    /// Status pengiriman (`"ok"`, `"rejected"`, atau `"error"`).
    pub status: &'a str,
    /// Kode status HTTP respons jika diterima (`200`, `202`, dll.).
    pub code: Option<u16>,
    /// Rincian path endpoint atau kode kesalahan jaringan.
    pub detail: &'a str,
}

impl Display for HttpStatus<'_> {
    /// Memformat hasil transaksi HTTP POST sebagai satu objek JSON tanpa efek samping cetak.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.code {
            Some(c) => write!(
                f,
                "{{\"type\":\"http\",\"cycle\":{},\"status\":\"{}\",\"code\":{},\"detail\":\"{}\"}}",
                self.cycle, self.status, c, self.detail
            ),
            None => write!(
                f,
                "{{\"type\":\"http\",\"cycle\":{},\"status\":\"{}\",\"code\":null,\"detail\":\"{}\"}}",
                self.cycle, self.status, self.detail
            ),
        }
    }
}

/// Memancarkan satu baris JSON snapshot lengkap kelima sensor melalui keluaran serial ESP32.
pub fn emit_snapshot(snap: &Snapshot) {
    println!("{snap}");
}

/// Memancarkan status konektivitas Wi-Fi sebagai satu baris NDJSON ke monitor serial.
pub fn emit_wifi_status(status: &str, detail: &str) {
    let msg = WifiStatus { status, detail };
    println!("{msg}");
}

/// Memancarkan hasil pengiriman HTTP POST ke Gateway Modul 2 sebagai satu baris NDJSON.
pub fn emit_http_status(cycle: u32, status: &str, code: Option<u16>, detail: &str) {
    let msg = HttpStatus {
        cycle,
        status,
        code,
        detail,
    };
    println!("{msg}");
}
