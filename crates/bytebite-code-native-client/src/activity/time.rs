use chrono::{DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, TimeZone, Weekday};

/// "now", then minutes, hours and days since the last activity.
#[cfg(test)]
pub(super) fn age(timestamp_ms: f64, now_ms: i64) -> String {
    age_with_deadline(timestamp_ms, now_ms).0
}

/// First integer millisecond at which the displayed label changes. Ages
/// advance relative to the Session timestamp, not the wall clock minute.
pub fn age_with_deadline(timestamp_ms: f64, now_ms: i64) -> (String, i64) {
    if !timestamp_ms.is_finite() {
        return ("now".into(), i64::MAX);
    }
    let elapsed = (now_ms as f64 - timestamp_ms).max(0.0);
    let (unit, suffix) = if elapsed < 3_600_000.0 {
        (60_000.0, "m")
    } else if elapsed < 86_400_000.0 {
        (3_600_000.0, "h")
    } else {
        (86_400_000.0, "d")
    };
    let count = (elapsed / unit).floor();
    let label = if count == 0.0 {
        "now".into()
    } else {
        format!("{}{suffix}", count as i64)
    };
    let deadline = (timestamp_ms + (count + 1.0) * unit).ceil() as i64;
    // An out-of-range remote timestamp can lose even a day to rounding.
    // Never re-arm an already expired deadline for an unchanged label.
    (
        label,
        if deadline > now_ms {
            deadline
        } else {
            i64::MAX
        },
    )
}

/// The local midnight that starts the day of `ms`.
pub(crate) fn local_day_start_ms(ms: i64) -> i64 {
    midnight_ms(local_datetime(ms).date_naive())
}

pub(crate) fn next_day_start_ms(ms: i64) -> i64 {
    midnight_ms(local_datetime(ms).date_naive() + Duration::days(1))
}

/// The first local midnight a filter period covers; calendar days, even
/// across daylight saving changes.
pub(crate) fn period_start_ms(period: Option<&str>, today_start_ms: i64) -> f64 {
    let Some(period) = period else {
        return f64::NEG_INFINITY;
    };
    let days = match period {
        "week" => 6,
        "month" => 29,
        _ => 0,
    };
    let date = local_datetime(today_start_ms).date_naive() - Duration::days(days);
    midnight_ms(date) as f64
}

/// The heading of a local day group: Today, Yesterday, a weekday this week,
/// or an older date naming the year only when it differs.
pub(crate) fn date_label(day_start_ms: i64, today_start_ms: i64) -> String {
    if day_start_ms >= today_start_ms {
        return "Today".into();
    }
    let today = local_datetime(today_start_ms).date_naive();
    let day = local_datetime(day_start_ms).date_naive();
    let days_ago = (today - day).num_days();
    if days_ago == 1 {
        return "Yesterday".into();
    }
    let days_since_monday = today.weekday().num_days_from_monday() as i64;
    if days_ago <= days_since_monday {
        return weekday_name(day.weekday()).into();
    }
    let month = month_name(day.month());
    if day.year() == today.year() {
        format!("{month} {}", day.day())
    } else {
        format!("{month} {}, {}", day.day(), day.year())
    }
}

fn local_datetime(ms: i64) -> DateTime<Local> {
    DateTime::from_timestamp_millis(ms)
        .unwrap_or(DateTime::<chrono::Utc>::UNIX_EPOCH)
        .with_timezone(&Local)
}

fn midnight_ms(date: NaiveDate) -> i64 {
    if let Some(naive) = date.and_hms_opt(0, 0, 0) {
        match Local.from_local_datetime(&naive) {
            LocalResult::Single(dt) => return dt.timestamp_millis(),
            LocalResult::Ambiguous(earlier, _) => return earlier.timestamp_millis(),
            LocalResult::None => {}
        }
    }
    // Some zones skip midnight at a daylight saving change. The day then
    // starts at the first local minute that exists.
    for minute in 1..24 * 60 {
        let hour = minute / 60;
        let minute_of_hour = minute % 60;
        if let Some(candidate) = date.and_hms_opt(hour, minute_of_hour, 0) {
            match Local.from_local_datetime(&candidate) {
                LocalResult::Single(dt) => return dt.timestamp_millis(),
                LocalResult::Ambiguous(earlier, _) => return earlier.timestamp_millis(),
                LocalResult::None => {}
            }
        }
    }
    date.and_hms_opt(0, 0, 0)
        .map(|naive| naive.and_utc().timestamp_millis())
        .unwrap_or(0)
}

fn weekday_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "",
    }
}
