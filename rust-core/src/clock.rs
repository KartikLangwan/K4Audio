//! Duration/clock parsing (Kotlin `parseClockToMs` in `k4/K4Models.kt`,
//! Tauri `parse_clock_to_ms`/`format_duration` in `models.rs`).
//!
//! Divergence: the Tauri port accumulates with `wrapping_mul`/`wrapping_add`
//! and only then saturates the final `*1000`, so a hostile `"99999999999:00"`
//! wraps to a small plausible-looking duration. k4-core uses checked
//! arithmetic and returns 0 on overflow — 0 already means "unknown" to every
//! caller (both originals treat unparsable input as 0).

/// "3:45" -> 225000. Unparsable or overflowing -> 0.
pub fn parse_clock_to_ms(value: &str) -> i64 {
    let mut total: i64 = 0;
    for part in value.split(':') {
        match part.trim().parse::<i64>() {
            Ok(n) => {
                total = match total.checked_mul(60).and_then(|t| t.checked_add(n)) {
                    Some(t) => t,
                    None => return 0,
                };
            }
            Err(_) => return 0,
        }
    }
    total.checked_mul(1000).unwrap_or(0)
}

/// 65_000 -> "1:05", 3_723_000 -> "1:02:03". Negative input clamps to "0:00".
pub fn format_duration(ms: i64) -> String {
    let total = (ms / 1000).max(0);
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_round_trip() {
        // Tauri models test.
        assert_eq!(parse_clock_to_ms("1:05"), 65_000);
        assert_eq!(parse_clock_to_ms("1:02:03"), 3_723_000);
        assert_eq!(parse_clock_to_ms("junk"), 0);
        assert_eq!(format_duration(65_000), "1:05");
        assert_eq!(format_duration(3_723_000), "1:02:03");
        assert_eq!(format_duration(0), "0:00");
    }

    #[test]
    fn clock_edges() {
        assert_eq!(parse_clock_to_ms(""), 0);
        assert_eq!(parse_clock_to_ms("0"), 0);
        assert_eq!(parse_clock_to_ms("45"), 45_000);
        assert_eq!(parse_clock_to_ms(" 3 : 34 "), 214_000);
        assert_eq!(parse_clock_to_ms("3:34:0x"), 0);
        assert_eq!(parse_clock_to_ms("3::34"), 0);
        assert_eq!(parse_clock_to_ms("9999999999999999:00"), 0, "overflow is unknown, not wrapped");
        assert_eq!(parse_clock_to_ms("-1:30"), -30_000, "Kotlin parity: negative parts parse");
        assert_eq!(format_duration(-5_000), "0:00");
        assert_eq!(format_duration(59_999), "0:59");
        assert_eq!(format_duration(60_000), "1:00");
        assert_eq!(format_duration(3_600_000), "1:00:00");
        for ms in [0_i64, 1_000, 65_000, 214_000, 3_723_000] {
            assert_eq!(parse_clock_to_ms(&format_duration(ms)), ms);
        }
    }

    #[test]
    fn clock_hostile_never_panics() {
        assert_eq!(parse_clock_to_ms(&"0:".repeat(100_000)), 0);
        assert_eq!(parse_clock_to_ms(&"9".repeat(100_000)), 0, "huge part overflows parse -> 0");
        assert_eq!(parse_clock_to_ms("9223372036854775807"), 0, "*1000 overflow -> 0");
        assert_eq!(parse_clock_to_ms("-9223372036854775808:0"), 0, "*60 overflow -> 0");
        assert_eq!(parse_clock_to_ms("🎵:🎵"), 0);
        assert_eq!(format_duration(i64::MIN), "0:00");
        assert_eq!(format_duration(i64::MAX), "2562047788015:12:55");
        // Mutation sweep: truncations of a valid clock string.
        for n in 0..="12:34:56".len() {
            let _ = parse_clock_to_ms(&"12:34:56"[..n]);
        }
    }
}
