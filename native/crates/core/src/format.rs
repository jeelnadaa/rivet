//! Text formatting shared by the views: sizes the way Explorer prints them, counts, durations.

/// Details-view size: Explorer rounds up to whole KB ("1 KB" for 1 byte, "0 KB" only for empty files).
pub fn size_kb(bytes: u64) -> String {
    if bytes == 0 {
        return "0 KB".into();
    }
    let kb = bytes.div_ceil(1024);
    format!("{} KB", group_digits(kb))
}

/// Short human size used in the status bar, Properties and transfers ("1.45 MB", "820 bytes").
pub fn size_short(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
    if bytes < 1024 {
        return if bytes == 1 { "1 byte".into() } else { format!("{bytes} bytes") };
    }
    let mut v = bytes as f64 / 1024.0;
    let mut u = 0;
    while v >= 1000.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    // Explorer keeps three significant digits and truncates rather than rounds.
    let s = if v >= 100.0 {
        format!("{}", v.trunc() as u64)
    } else if v >= 10.0 {
        format!("{:.1}", (v * 10.0).trunc() / 10.0)
    } else {
        format!("{:.2}", (v * 100.0).trunc() / 100.0)
    };
    format!("{s} {}", UNITS[u])
}

/// "1.45 MB (1,523,712 bytes)" as on the Properties sheet.
pub fn size_long(bytes: u64) -> String {
    format!("{} ({} bytes)", size_short(bytes), group_digits(bytes))
}

pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "3 items", "1 item", "2 items selected  1.20 MB".
pub fn items(n: usize) -> String {
    if n == 1 {
        "1 item".into()
    } else {
        format!("{} items", group_digits(n as u64))
    }
}

pub fn duration(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs} s"),
        60..=3599 => format!("{} min {} s", secs / 60, secs % 60),
        _ => format!("{} h {} min", secs / 3600, (secs % 3600) / 60),
    }
}

pub fn rate(bytes_per_sec: f64) -> String {
    format!("{}/s", size_short(bytes_per_sec.max(0.0) as u64))
}

/// Attribute letters as Explorer's Attributes column shows them (R H S A C E ...).
pub fn attributes(a: u32) -> String {
    use crate::item::attr::*;
    let mut s = String::new();
    for (bit, c) in [(READONLY, 'R'), (HIDDEN, 'H'), (SYSTEM, 'S'), (ARCHIVE, 'A'), (COMPRESSED, 'C'), (ENCRYPTED, 'E'), (OFFLINE, 'O'), (PINNED, 'P')] {
        if a & bit != 0 {
            s.push(c);
        }
    }
    s
}

/// Convert a FILETIME to (year, month, day, hour, minute) in UTC; the platform layer applies time zone and locale.
pub fn filetime_civil(ft: u64) -> (i64, u32, u32, u32, u32) {
    let secs = (ft / 10_000_000) as i64 - 11_644_473_600;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d, (rem / 3600) as u32, ((rem % 3600) / 60) as u32)
}

/// Fallback date text ("2026-12-05 14:03") when the locale formatter is unavailable.
pub fn filetime_iso(ft: u64) -> String {
    if ft == 0 {
        return String::new();
    }
    let (y, mo, d, h, mi) = filetime_civil(ft);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(size_kb(0), "0 KB");
        assert_eq!(size_kb(1), "1 KB");
        assert_eq!(size_kb(1025), "2 KB");
        assert_eq!(size_kb(5_000_000), "4,883 KB");
        assert_eq!(size_short(820), "820 bytes");
        assert_eq!(size_short(1_523_712), "1.45 MB");
        assert_eq!(size_short(1024 * 1024 * 1024), "1.00 GB");
        assert_eq!(size_long(2048), "2.00 KB (2,048 bytes)");
    }

    #[test]
    fn civil() {
        // 2026-12-05 00:00 UTC
        let ft = (1_796_428_800u64 + 11_644_473_600) * 10_000_000;
        assert_eq!(filetime_civil(ft), (2026, 12, 5, 0, 0));
        assert_eq!(filetime_iso(ft), "2026-12-05 00:00");
    }
}
