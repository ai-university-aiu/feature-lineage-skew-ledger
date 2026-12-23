// Import the system clock types - Purpose: Read the real time in the production clock
use std::time::{SystemTime, UNIX_EPOCH};

// Define the clock interface - Purpose: Let tests replace the real clock with a fixed one
pub trait Clock {
    // Declare the method that returns the current time text - Purpose: Give every record a server-side time
    fn clock_source_now_text(&self) -> String;
}

// Define the real clock structure - Purpose: Read the machine clock in production
pub struct SystemClock;

// Implement the clock interface for the real clock - Purpose: Make the real clock usable wherever a clock is needed
impl Clock for SystemClock {
    // Define the method returning the current time text - Purpose: Convert the machine time into the Specification format
    fn clock_source_now_text(&self) -> String {
        // Create a number variable called seconds from the machine clock - Purpose: Read the current time since 1970
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0);
        // Return the seconds formatted as text - Purpose: Hand back the RFC 3339 time
        clock_source_format_timestamp(seconds)
    }
}

// Define the fixed clock structure - Purpose: Give reproducible times in tests and with --as-of
pub struct FixedClock {
    // Field holding the fixed time text - Purpose: Return the same time every time
    pub text: String,
}

// Implement the clock interface for the fixed clock - Purpose: Make reproducible runs possible
impl Clock for FixedClock {
    // Define the method returning the fixed time text - Purpose: Never depend on the machine time
    fn clock_source_now_text(&self) -> String {
        // Return a copy of the fixed text - Purpose: Hand back the reproducible time
        self.text.clone()
    }
}

// Define a function called clock_source_days_from_civil with parameters year, month, and day - Purpose: Count days since 1970-01-01 for a calendar date
fn clock_source_days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    // Create a number variable called shifted_year - Purpose: Treat January and February as the end of the previous year
    let shifted_year = if month <= 2 { year - 1 } else { year };
    // Create a number variable called era - Purpose: Group years into 400-year cycles
    let era = shifted_year.div_euclid(400);
    // Create a number variable called year_of_era - Purpose: Find the year inside its cycle
    let year_of_era = shifted_year - era * 400;
    // Create a number variable called shifted_month - Purpose: Count months from March
    let shifted_month = (month + 9) % 12;
    // Create a number variable called day_of_year - Purpose: Count days from the start of the shifted year
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    // Create a number variable called day_of_era - Purpose: Count days inside the cycle
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    // Return the day count since 1970 - Purpose: Give the calendar date as one number
    era * 146097 + day_of_era - 719468
}

// Define a function called clock_source_parse_timestamp with parameter text - Purpose: Read the exact form YYYY-MM-DDTHH:MM:SSZ into seconds since 1970
pub fn clock_source_parse_timestamp(text: &str) -> Option<i64> {
    // Create a list variable called bytes of the text - Purpose: Check each position of the fixed layout
    let bytes = text.as_bytes();
    // Conditional block: If the length is wrong or a separator is misplaced - Purpose: Reject every other spelling
    if bytes.len() != 20 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' || bytes[13] != b':' || bytes[16] != b':' || bytes[19] != b'Z' {
        // Return nothing to the calling function - Purpose: Report the malformed time
        return None;
    }
    // Create a helper that reads a digit field - Purpose: Parse each number part without repeating code
    let field = |start: usize, end: usize| text.get(start..end).filter(|part| part.bytes().all(|byte| byte.is_ascii_digit())).and_then(|part| part.parse::<i64>().ok());
    // Read the year, month, day, hour, minute, and second - Purpose: Get every part or fail
    let (year, month, day, hour, minute, second) = (field(0, 4)?, field(5, 7)?, field(8, 10)?, field(11, 13)?, field(14, 16)?, field(17, 19)?);
    // Conditional block: If any part is out of range - Purpose: Reject impossible times
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        // Return nothing to the calling function - Purpose: Report the impossible time
        return None;
    }
    // Return the total seconds since 1970 - Purpose: Give a number that can be compared and added to
    Some(clock_source_days_from_civil(year, month, day) * 86400 + hour * 3600 + minute * 60 + second)
}

// Define a function called clock_source_format_timestamp with parameter seconds - Purpose: Write seconds since 1970 in the Specification time format
pub fn clock_source_format_timestamp(seconds: i64) -> String {
    // Create a number variable called days - Purpose: Split the seconds into days and the rest
    let days = seconds.div_euclid(86400);
    // Create a number variable called remainder - Purpose: Keep the seconds inside the day
    let remainder = seconds.rem_euclid(86400);
    // Create a number variable called shifted_days - Purpose: Move the origin to the start of a 400-year cycle
    let shifted_days = days + 719468;
    // Create a number variable called era - Purpose: Find the 400-year cycle
    let era = shifted_days.div_euclid(146097);
    // Create a number variable called day_of_era - Purpose: Find the day inside the cycle
    let day_of_era = shifted_days - era * 146097;
    // Create a number variable called year_of_era - Purpose: Find the year inside the cycle
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    // Create a number variable called day_of_year - Purpose: Find the day inside the shifted year
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // Create a number variable called shifted_month - Purpose: Find the month counted from March
    let shifted_month = (5 * day_of_year + 2) / 153;
    // Create a number variable called day - Purpose: Find the day of the month
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    // Create a number variable called month - Purpose: Convert back to January-based months
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    // Create a number variable called year - Purpose: Add one when the month is January or February
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };
    // Return the formatted text - Purpose: Give the RFC 3339 time in Coordinated Universal Time
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", year, month, day, remainder / 3600, (remainder % 3600) / 60, remainder % 60)
}

// Define a function called clock_source_add_days with parameters text and days - Purpose: Shift a time text by a whole number of days
pub fn clock_source_add_days(text: &str, days: i64) -> Option<String> {
    // Return the shifted time when the text parses - Purpose: Support lookback and waiver length checks
    clock_source_parse_timestamp(text).map(|seconds| clock_source_format_timestamp(seconds + days * 86400))
}
