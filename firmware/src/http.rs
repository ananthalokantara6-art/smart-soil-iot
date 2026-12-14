//! Pembuat permintaan **HTTP/1.1 POST** dan parser status respons secara murni (*Functional Core*).
//!
//! Seluruh fungsi pada modul ini bersifat *pure*, imutabel (tanpa variabel `mut` pada logika
//! domain), bebas I/O, dan memformat payload `Snapshot` melalui `core::fmt::Display`.
//!
//! Referensi protokol:
//! - **RFC 9110** (*HTTP Semantics*) & **RFC 9112** (*HTTP/1.1 Messaging*).
//! - **RFC 8259** (*The JavaScript Object Notation (JSON) Data Interchange Format*).
//! - **RFC 791** (*Internet Protocol — IPv4 Dotted-Decimal Notation*).

use core::fmt::{self, Display, Formatter, Write};

use crate::protocol::Snapshot;

/// Target tujuan pengiriman HTTP POST ke Gateway Modul 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpTarget<'a> {
    /// Alamat IPv4 server Gateway Modul 2 (misalnya `"192.168.1.100"`).
    pub host: &'a str,
    /// Port TCP server HTTP tujuan (misalnya `8080`).
    pub port: u16,
    /// Path endpoint HTTP POST (misalnya `"/api/v1/m2/snapshot"`).
    pub path: &'a str,
    /// Identitas unik node ESP32 yang dikirim pada header `X-Device-Id`.
    pub device_id: &'a str,
}

/// Penghitung panjang byte tanpa alokasi buffer untuk menentukan header `Content-Length`
/// sesuai syarat panjang pesan tetap **RFC 9112 Section 6.2**.
struct ByteCounter(usize);

impl Write for ByteCounter {
    /// Mengakumulasi panjang string UTF-8 yang diformat ke dalam penghitung byte.
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0 += s.len();
        Ok(())
    }
}

/// Menghitung jumlah byte hasil serialisasi objek `Display` secara murni tanpa alokasi *heap*.
///
/// Digunakan oleh `HttpPostRequest::fmt` untuk menentukan nilai header `Content-Length`
/// secara eksak sebelum menulis header dan body JSON (RFC 9110 Section 8.6).
pub fn encoded_len<T: Display>(value: &T) -> usize {
    let mut counter = ByteCounter(0);
    let _ = write!(counter, "{value}");
    counter.0
}

/// Mem-parsing string alamat IPv4 desimal bertitik (`"a.b.c.d"`) menjadi `[u8; 4]` secara
/// murni tanpa `mut` menggunakan dekonstruksi `split_once('.')`.
///
/// Mengembalikan `None` apabila jumlah oktet bukan 4 (kurang dari 3 titik atau ada titik
/// tambahan pada oktet keempat) atau ada oktet di luar rentang `0..=255` (Referensi: **RFC 791**).
pub fn parse_ipv4(text: &str) -> Option<[u8; 4]> {
    let (a, rest) = text.trim().split_once('.')?;
    let (b, rest) = rest.split_once('.')?;
    let (c, d) = rest.split_once('.')?;
    Some([
        a.parse::<u8>().ok()?,
        b.parse::<u8>().ok()?,
        c.parse::<u8>().ok()?,
        d.parse::<u8>().ok()?,
    ])
}

/// Mem-parsing string nomor port TCP (`"1".."65535"`) menjadi `u16` non-nol secara murni
/// (Referensi: **RFC 9293** Transmission Control Protocol).
pub fn parse_port(text: &str) -> Option<u16> {
    text.trim().parse::<u16>().ok().filter(|&p| p > 0)
}

/// Mem-parsing baris status awal respons HTTP (`"HTTP/1.1 200 OK\r\n..."`) menjadi kode
/// status numerik `u16` secara murni (Referensi: **RFC 9112 Section 4**, *Status Line*).
pub fn parse_http_status(response: &[u8]) -> Option<u16> {
    let text = core::str::from_utf8(response).ok()?;
    let first_line = text.lines().next()?;
    let status_token = first_line.split_whitespace().nth(1)?;
    status_token.parse::<u16>().ok()
}

/// Mengembalikan `true` apabila buffer respons HTTP sudah memuat pemisah akhir header
/// (`\r\n\r\n`) sesuai struktur pesan **RFC 9112 Section 2.1**.
pub fn has_http_headers_end(response: &[u8]) -> bool {
    response.windows(4).any(|w| w == b"\r\n\r\n")
}

/// Mengonversi singkatan nama bulan bahasa Inggris 3-huruf (RFC 9110 Section 5.6.7) menjadi
/// nomor bulan `1..=12` secara murni.
fn parse_http_month(abbr: &str) -> Option<u32> {
    match abbr {
        "Jan" => Some(1),
        "Feb" => Some(2),
        "Mar" => Some(3),
        "Apr" => Some(4),
        "May" => Some(5),
        "Jun" => Some(6),
        "Jul" => Some(7),
        "Aug" => Some(8),
        "Sep" => Some(9),
        "Oct" => Some(10),
        "Nov" => Some(11),
        "Dec" => Some(12),
        _ => None,
    }
}

/// Menghitung jumlah hari sejak Unix epoch (`1970-01-01`) dari tanggal kalender Gregorian
/// `(year, month, day)` secara murni menggunakan algoritma Howard Hinnant (*days_from_civil*).
fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    (days >= 0).then_some(days)
}

/// Mem-parsing string `IMF-fixdate` (`"Mon, 14 Dec 2026 08:19:00 GMT"`) sesuai **RFC 9110
/// Section 5.6.7** menjadi stempel waktu Unix UTC dalam detik secara murni (0 `mut`).
fn parse_imf_fixdate(value: &str) -> Option<u64> {
    let (_weekday, rest) = value.trim().split_once(' ')?;
    let (day_str, rest) = rest.trim_start().split_once(' ')?;
    let (month_str, rest) = rest.trim_start().split_once(' ')?;
    let (year_str, rest) = rest.trim_start().split_once(' ')?;
    let (time_str, tz) = rest.trim_start().split_once(' ')?;
    if tz.trim() != "GMT" {
        return None;
    }

    let day: u32 = day_str.parse().ok()?;
    let month = parse_http_month(month_str)?;
    let year: i64 = year_str.parse().ok()?;

    let (hh, rest) = time_str.split_once(':')?;
    let (mm, ss) = rest.split_once(':')?;
    let hour: u32 = hh.parse().ok()?;
    let minute: u32 = mm.parse().ok()?;
    let second: u32 = ss.parse().ok()?;
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }

    let days = days_from_civil(year, month, day)?;
    Some(
        (days as u64) * 86_400
            + u64::from(hour) * 3_600
            + u64::from(minute) * 60
            + u64::from(second),
    )
}

/// Mengekstrak header HTTP `Date:` dari respons HTTP/1.1 menjadi detik Unix UTC secara murni
/// (Referensi: **RFC 9110 Section 6.6.1 & 5.6.7**).
///
/// Digunakan oleh node ESP32 untuk menyelaraskan jam UTC dari server Gateway Modul 2 tanpa
/// memerlukan modul RTC berbaterai maupun akses NTP internet (UDP 123).
pub fn parse_http_date_unix_secs(response: &[u8]) -> Option<u64> {
    let text = core::str::from_utf8(response).ok()?;
    let header_block = text.split("\r\n\r\n").next().unwrap_or(text);
    header_block.lines().skip(1).find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("date")
            .then(|| parse_imf_fixdate(value.trim()))
            .flatten()
    })
}

/// Mengonversi stempel waktu Unix UTC (detik) menjadi komponen tanggal-waktu kalender
/// Gregorian `(year, month, day, hour, minute, second)` secara murni menggunakan
/// algoritma Howard Hinnant (*civil_from_days*).
pub fn unix_secs_to_utc_parts(unix_secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = (rem / 3_600) as u32;
    let minute = ((rem % 3_600) / 60) as u32;
    let second = (rem % 60) as u32;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = y + i64::from(month <= 2);

    (year, month, day, hour, minute, second)
}

/// Jangkar sinkronisasi jam UTC imutabel berbasis selisih `uptime_ms` (*Functional Core*).
///
/// Menyimpan detik Unix UTC dari header HTTP `Date` server beserta nilai `uptime_ms` saat
/// sinkronisasi diterima, sehingga waktu UTC siklus berikutnya dapat dihitung secara murni
/// tanpa modul RTC eksternal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcClockSync {
    /// Stempel waktu Unix UTC dalam milidetik saat sinkronisasi terakhir.
    pub server_unix_ms: u64,
    /// Nilai `uptime_ms` perangkat saat sinkronisasi terakhir diterima.
    pub synced_at_uptime_ms: u64,
}

impl UtcClockSync {
    /// Membentuk jangkar sinkronisasi jam UTC dari detik Unix server dan `uptime_ms` perangkat.
    pub const fn from_unix_secs(server_unix_secs: u64, synced_at_uptime_ms: u64) -> Self {
        Self {
            server_unix_ms: server_unix_secs.saturating_mul(1_000),
            synced_at_uptime_ms,
        }
    }

    /// Menghitung estimasi waktu Unix UTC (milidetik) saat ini berdasarkan `current_uptime_ms`.
    pub const fn now_unix_ms(self, current_uptime_ms: u64) -> u64 {
        self.server_unix_ms
            .saturating_add(current_uptime_ms.saturating_sub(self.synced_at_uptime_ms))
    }
}

/// Mengembalikan `true` apabila kode status HTTP menandakan keberhasilan kelas `2xx`
/// (`200..=299`, Referensi: **RFC 9110 Section 15.3**, *Successful 2xx*).
pub fn is_http_success(status_code: u16) -> bool {
    (200..300).contains(&status_code)
}

/// Representasi permintaan **HTTP/1.1 POST** lengkap dengan header dan body JSON `Snapshot`.
pub struct HttpPostRequest<'a> {
    /// Alamat tujuan dan identitas perangkat.
    pub target: HttpTarget<'a>,
    /// Payload sensor yang diserialisasi oleh `Snapshot::fmt`.
    pub snapshot: &'a Snapshot,
}

impl Display for HttpPostRequest<'_> {
    /// Memformat permintaan HTTP/1.1 POST lengkap beserta `Content-Length` akurat tanpa I/O
    /// sesuai struktur pesan **RFC 9112**.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let content_length = encoded_len(self.snapshot);
        write!(
            f,
            "POST {path} HTTP/1.1\r\n\
             Host: {host}:{port}\r\n\
             Content-Type: application/json\r\n\
             X-Device-Id: {device_id}\r\n\
             Connection: close\r\n\
             Content-Length: {content_length}\r\n\
             \r\n\
             {snapshot}",
            path = self.target.path,
            host = self.target.host,
            port = self.target.port,
            device_id = self.target.device_id,
            snapshot = self.snapshot,
        )
    }
}
