//! When to send a request again. No unsafe code.
use super::TransportResponse;
use std::hash::{BuildHasher, Hasher};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(super) const MAX: u32 = 10;

/// The wait before the next attempt, or `None` when the outcome is final. No
/// response is a failed connection.
pub(super) fn delay<B>(attempt: u32, response: Option<&TransportResponse<B>>) -> Option<Duration> {
    if let Some(response) = response {
        if !matches!(response.status, 408 | 429 | 500 | 502 | 503 | 504) {
            return None;
        }
        let stated = response
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
            .and_then(|(_, value)| after(std::str::from_utf8(value).ok()?.trim()));
        if let Some(wait) = stated {
            // A server that asks for more than a minute gets its answer to the caller.
            return (wait <= Duration::from_secs(60)).then_some(wait);
        }
    }
    // Half to all of 0.5, 1, 2, 4 and then 8 seconds: clients that failed
    // together don't come back together.
    let limit = 500u64.saturating_mul(1 << attempt.min(4)).min(8000);
    let random = std::hash::RandomState::new().build_hasher().finish();
    Some(Duration::from_millis(limit / 2 + random % (limit / 2 + 1)))
}

/// `Retry-After` is a number of seconds or a date in the future.
fn after(value: &str) -> Option<Duration> {
    if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Some(Duration::from_secs(value.parse().unwrap_or(u64::MAX)));
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    Duration::from_secs(date(value)?).checked_sub(now)
}

/// Seconds since 1970 of `Sun, 06 Nov 1994 08:49:37 GMT`, the only form that
/// servers may send.
fn date(value: &str) -> Option<u64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let [_, day, month, year, time, "GMT"] = value.split(' ').collect::<Vec<_>>()[..] else {
        return None;
    };
    let day: u64 = day.parse().ok().filter(|day| (1..=31).contains(day))?;
    let month = MONTHS.iter().position(|name| *name == month)? as u64;
    let year: u64 = year.parse().ok().filter(|year| (1970..=9999).contains(year))?;
    let mut clock = 0;
    let parts = time.split(':').collect::<Vec<_>>();
    if parts.len() != 3 {
        return None;
    }
    for part in parts {
        clock = clock * 60 + part.parse::<u64>().ok().filter(|part| *part <= 60)?;
    }
    // Days before the month in a year that starts in March, so that a leap day is last.
    let (years, months) = if month < 2 { (year - 1, month + 10) } else { (year, month - 2) };
    let days = years * 365 + years / 4 - years / 100 + years / 400 + (153 * months + 2) / 5 + day;
    Some(days.checked_sub(719_469)? * 86_400 + clock)
}
