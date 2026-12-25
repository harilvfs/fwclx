use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_secs()).unwrap_or(0)
}

/// parse compact durations such as `6h` `14d` or `4w`
pub fn parse_duration(raw: &str) -> Result<Duration, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("duration is empty".into());
    }
    let (number, unit) = match raw.chars().last() {
        Some(ch) if ch.is_ascii_alphabetic() => (&raw[..raw.len() - 1], ch),
        _ => (raw, 'd'),
    };
    let value: u64 = number
        .parse()
        .map_err(|_| format!("invalid duration '{raw}' (use values like 6h, 14d, 4w)"))?;
    let seconds = match unit.to_ascii_lowercase() {
        's' => value,
        'm' => value.saturating_mul(60),
        'h' => value.saturating_mul(60 * 60),
        'd' => value.saturating_mul(24 * 60 * 60),
        'w' => value.saturating_mul(7 * 24 * 60 * 60),
        _ => return Err(format!("unknown duration unit '{unit}' (use s, m, h, d, or w)")),
    };
    if seconds == 0 {
        return Err("duration must be greater than zero".into());
    }
    Ok(Duration::from_secs(seconds))
}

pub fn format_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let time = secs % 86_400;
    let hour = time / 3_600;
    let minute = (time % 3_600) / 60;
    let second = time % 60;

    // convert days since unix epoch to civil date using howard hinnant's algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year + if month <= 2 { 1 } else { 0 };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// simple glob matcher supporting `*` (any sequence including `/`) and `?`
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let mut memo = vec![vec![None; text.len() + 1]; pattern.len() + 1];

    fn walk(
        pattern: &[char],
        text: &[char],
        pi: usize,
        ti: usize,
        memo: &mut Vec<Vec<Option<bool>>>,
    ) -> bool {
        if let Some(value) = memo[pi][ti] {
            return value;
        }
        let result = if pi == pattern.len() {
            ti == text.len()
        } else if pattern[pi] == '*' {
            walk(pattern, text, pi + 1, ti, memo)
                || (ti < text.len() && walk(pattern, text, pi, ti + 1, memo))
        } else if ti < text.len() && (pattern[pi] == '?' || pattern[pi] == text[ti]) {
            walk(pattern, text, pi + 1, ti + 1, memo)
        } else {
            false
        };
        memo[pi][ti] = Some(result);
        result
    }

    walk(&pattern, &text, 0, 0, &mut memo)
}

pub fn percent_encode_path(path: &str) -> String {
    let mut encoded = String::new();
    for byte in path.bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~');
        if keep {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compact_durations() {
        assert_eq!(parse_duration("6h").unwrap(), Duration::from_secs(6 * 3600));
        assert_eq!(parse_duration("14d").unwrap(), Duration::from_secs(14 * 86400));
        assert_eq!(parse_duration("2w").unwrap(), Duration::from_secs(14 * 86400));
        assert_eq!(parse_duration("90").unwrap(), Duration::from_secs(90 * 86400));
        assert!(parse_duration("0d").is_err());
        assert!(parse_duration("3mo").is_err());
        assert!(parse_duration("").is_err());
    }

    #[test]
    fn formats_known_timestamps() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(1_700_000_000), "2023-11-14T22:13:20Z");
    }

    #[test]
    fn matches_simple_globs() {
        assert!(glob_match("*.log", "app.log"));
        assert!(glob_match("~/.cache/*/tmp", "~/.cache/app/tmp"));
        assert!(glob_match("foo?bar", "foo1bar"));
        assert!(!glob_match("foo?bar", "foobar"));
        assert!(!glob_match("*.log", "app.txt"));
    }
}
