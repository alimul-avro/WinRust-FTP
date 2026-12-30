use std::time::{SystemTime, UNIX_EPOCH};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Convert Unix seconds to UTC (year, month, day, hour, minute, second).
pub fn parts(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let secs = secs.max(0);
    let days = secs / 86400;
    let rem = secs % 86400;
    let (y, m, d) = civil_from_days(days);
    (
        y,
        m,
        d,
        (rem / 3600) as u32,
        ((rem % 3600) / 60) as u32,
        (rem % 60) as u32,
    )
}

// Howard Hinnant's civil_from_days algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Unix "ls" style date: "Dec 30 03:15" for recent files, "Dec 30  2025" for older.
pub fn list_time(modified: i64, now: i64) -> String {
    let (y, m, d, hh, mm, _) = parts(modified);
    let month = MONTHS[(m - 1) as usize];
    if modified > now - 180 * 86400 && modified < now + 86400 {
        format!("{:<3} {:>2} {:02}:{:02}", month, d, hh, mm)
    } else {
        format!("{:<3} {:>2}  {}", month, d, y)
    }
}

/// Stamp for MDTM and MLSD: "YYYYMMDDHHMMSS" in UTC.
pub fn stamp(secs: i64) -> String {
    let (y, m, d, hh, mm, ss) = parts(secs);
    format!("{:04}{:02}{:02}{:02}{:02}{:02}", y, m, d, hh, mm, ss)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_known_times() {
        assert_eq!(parts(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(parts(1_700_000_000), (2023, 11, 14, 22, 13, 20));
        assert_eq!(stamp(1_700_000_000), "20231114221320");
        assert_eq!(parts(1_798_588_800), (2026, 12, 30, 0, 0, 0));
    }

    #[test]
    fn formats_list_dates() {
        let now = 1_700_000_000;
        assert_eq!(list_time(now - 3600, now), "Nov 14 21:13");
        assert_eq!(list_time(now - 400 * 86400, now), "Oct 10  2022");
    }
}
