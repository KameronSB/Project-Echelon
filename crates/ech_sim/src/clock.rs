use std::{error::Error, fmt};

use serde::{Deserialize, Serialize};

/// Minutes of in-game time represented by one authoritative simulation tick.
///
/// This is the single canonical definition of the simulation tick duration. It
/// is shared by the continuous clock and by movement planning so that calendar
/// time and travel estimates always agree.
pub const MINUTES_PER_SIMULATION_TICK: u64 = 15;

const MINUTES_PER_HOUR: u64 = 60;
const MINUTES_PER_DAY: u64 = 24 * MINUTES_PER_HOUR;

/// Authoritative elapsed simulation time measured in whole ticks.
///
/// One tick is [`MINUTES_PER_SIMULATION_TICK`] in-game minutes. This is an
/// absolute count from the scenario epoch, not a duration; travel durations use
/// the separate [`crate::TravelTicks`] type.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
#[repr(transparent)]
pub struct SimTick(u64);

impl SimTick {
    pub const ZERO: Self = Self(0);

    /// Creates an elapsed-tick count from its raw value.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the raw elapsed-tick count.
    #[must_use]
    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for SimTick {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Failure returned when a [`SimEpoch`] is not a valid Gregorian date and time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidEpochError;

impl fmt::Display for InvalidEpochError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("epoch is not a valid Gregorian date and time")
    }
}

impl Error for InvalidEpochError {}

/// Starting in-game date and time for an authoritative [`SimClock`].
///
/// The provisional epoch is `1935-01-01 00:00`. It is exposed as a default and
/// not embedded into the clock architecture, so a future scenario definition can
/// supply its own starting date and time via [`SimEpoch::new`].
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SimEpoch {
    year: i64,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
}

impl SimEpoch {
    /// Provisional scenario epoch: `1 January 1935, 00:00`.
    ///
    /// This default will eventually be supplied by scenario data.
    #[must_use]
    pub const fn provisional_1935() -> Self {
        Self {
            year: 1935,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
        }
    }

    /// Creates a validated epoch.
    ///
    /// `month` is 1-indexed (`1..=12`), `day` is `1..=days_in_month`, `hour` is
    /// `0..=23`, and `minute` is `0..=59`. Gregorian leap-year rules apply.
    pub fn new(
        year: i64,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
    ) -> Result<Self, InvalidEpochError> {
        if !(1..=12).contains(&month)
            || hour > 23
            || minute > 59
            || day < 1
            || day > days_in_month(year, month)
        {
            return Err(InvalidEpochError);
        }
        Ok(Self {
            year,
            month,
            day,
            hour,
            minute,
        })
    }

    #[must_use]
    pub const fn year(self) -> i64 {
        self.year
    }

    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    #[must_use]
    pub const fn day(self) -> u8 {
        self.day
    }

    #[must_use]
    pub const fn hour(self) -> u8 {
        self.hour
    }

    #[must_use]
    pub const fn minute(self) -> u8 {
        self.minute
    }
}

impl Default for SimEpoch {
    fn default() -> Self {
        Self::provisional_1935()
    }
}

/// Authoritative deterministic simulation clock.
///
/// Stores only integer elapsed ticks plus the scenario epoch. Calendar
/// conversion is derived on demand and never stored, so authoritative time
/// remains independent of frame delta, wall-clock time, and rendering.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SimClock {
    elapsed_ticks: SimTick,
    epoch: SimEpoch,
}

impl SimClock {
    /// Creates a clock at tick zero anchored to `epoch`.
    #[must_use]
    pub const fn new_at_epoch(epoch: SimEpoch) -> Self {
        Self {
            elapsed_ticks: SimTick::ZERO,
            epoch,
        }
    }

    /// Creates a clock at the provisional `1935-01-01 00:00` epoch.
    #[must_use]
    pub const fn provisional() -> Self {
        Self::new_at_epoch(SimEpoch::provisional_1935())
    }

    /// Returns the authoritative elapsed-tick count.
    #[must_use]
    pub const fn elapsed(&self) -> SimTick {
        self.elapsed_ticks
    }

    /// Returns the scenario epoch used for calendar conversion.
    #[must_use]
    pub const fn epoch(&self) -> SimEpoch {
        self.epoch
    }

    /// Advances the clock by exactly one simulation tick.
    pub fn advance(&mut self) {
        self.elapsed_ticks = SimTick::new(self.elapsed_ticks.value().saturating_add(1));
    }

    /// Advances the clock by `ticks` simulation ticks.
    ///
    /// Saturates at `u64::MAX`; intended primarily for tests.
    pub fn advance_by(&mut self, ticks: u64) {
        self.elapsed_ticks = SimTick::new(self.elapsed_ticks.value().saturating_add(ticks));
    }

    /// Converts the current elapsed time to a deterministic calendar moment.
    #[must_use]
    pub fn calendar(&self) -> CalendarMoment {
        calendar_moment(self.epoch, self.elapsed_ticks)
    }

    /// Converts an authoritative tick in this scenario epoch to calendar time.
    #[must_use]
    pub fn calendar_at(&self, tick: SimTick) -> CalendarMoment {
        calendar_moment(self.epoch, tick)
    }
}

/// Deterministic Gregorian date and 24-hour time derived from a [`SimClock`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CalendarMoment {
    year: i64,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
}

impl CalendarMoment {
    #[must_use]
    pub const fn year(self) -> i64 {
        self.year
    }

    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    #[must_use]
    pub const fn day(self) -> u8 {
        self.day
    }

    #[must_use]
    pub const fn hour(self) -> u8 {
        self.hour
    }

    #[must_use]
    pub const fn minute(self) -> u8 {
        self.minute
    }

    /// Returns the full month name, e.g. `"January"`.
    #[must_use]
    pub const fn month_name(self) -> &'static str {
        match self.month {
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
            _ => "December",
        }
    }

    /// Returns the date as `"1 January 1935"`.
    #[must_use]
    pub fn date_string(self) -> String {
        format!("{} {} {}", self.day, self.month_name(), self.year)
    }

    /// Returns the 24-hour time as `"00:15"` (always two-digit hour and minute).
    #[must_use]
    pub fn time_string(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// Returns the full date and time as `"1 January 1935 - 00:15"`.
    ///
    /// Uses a plain ASCII hyphen rather than an em-dash so the string renders
    /// correctly with the default Bevy UI font (no missing-glyph boxes).
    #[must_use]
    pub fn date_time_string(self) -> String {
        format!("{} - {}", self.date_string(), self.time_string())
    }
}

fn calendar_moment(epoch: SimEpoch, elapsed: SimTick) -> CalendarMoment {
    let epoch_minutes = i128::from(days_from_civil(
        epoch.year,
        u32::from(epoch.month),
        u32::from(epoch.day),
    )) * i128::from(MINUTES_PER_DAY)
        + i128::from(epoch.hour) * i128::from(MINUTES_PER_HOUR)
        + i128::from(epoch.minute);
    let elapsed_minutes = i128::from(elapsed.value()) * i128::from(MINUTES_PER_SIMULATION_TICK);
    let total_minutes = epoch_minutes + elapsed_minutes;

    let day_index = total_minutes.div_euclid(i128::from(MINUTES_PER_DAY));
    let minute_of_day = total_minutes.rem_euclid(i128::from(MINUTES_PER_DAY));
    let hour = (minute_of_day / i128::from(MINUTES_PER_HOUR)) as u8;
    let minute = (minute_of_day % i128::from(MINUTES_PER_HOUR)) as u8;

    let clamped_day_index = day_index.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
    let (year, month, day) = civil_from_days(clamped_day_index);
    CalendarMoment {
        year,
        month: month as u8,
        day: day as u8,
        hour,
        minute,
    }
}

/// Returns `true` if `year` is a Gregorian leap year.
fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Returns the number of days in `month` of `year`.
fn days_in_month(year: i64, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Days since `1970-01-01` for a Gregorian `y/m/d` (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + u64::from(doy);
    era * 146_097 + doe as i64 - 719_468
}

/// Gregorian `y/m/d` for days since `1970-01-01` (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::{
        CalendarMoment, InvalidEpochError, MINUTES_PER_SIMULATION_TICK, SimClock, SimEpoch,
        SimTick, calendar_moment, civil_from_days, days_from_civil, is_leap_year,
    };

    #[test]
    fn clock_begins_at_tick_zero() {
        assert_eq!(SimClock::provisional().elapsed(), SimTick::ZERO);
        assert_eq!(
            SimClock::new_at_epoch(SimEpoch::provisional_1935()).elapsed(),
            SimTick::ZERO
        );
    }

    #[test]
    fn tick_zero_resolves_to_the_provisional_epoch() {
        let moment = SimClock::provisional().calendar();
        assert_eq!(
            moment,
            CalendarMoment {
                year: 1935,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0
            }
        );
        assert_eq!(moment.date_time_string(), "1 January 1935 - 00:00");
    }

    #[test]
    fn one_tick_resolves_to_fifteen_minutes_past_midnight() {
        let mut clock = SimClock::provisional();
        clock.advance();
        let moment = clock.calendar();
        assert_eq!((moment.hour(), moment.minute()), (0, 15));
        assert_eq!(moment.date_time_string(), "1 January 1935 - 00:15");
    }

    #[test]
    fn four_ticks_resolves_to_one_oclock() {
        let mut clock = SimClock::provisional();
        clock.advance_by(4);
        let moment = clock.calendar();
        assert_eq!((moment.hour(), moment.minute()), (1, 0));
        assert_eq!(moment.date_time_string(), "1 January 1935 - 01:00");
    }

    #[test]
    fn ninety_six_ticks_resolve_to_the_next_day() {
        let mut clock = SimClock::provisional();
        clock.advance_by(96);
        let moment = clock.calendar();
        assert_eq!(
            moment,
            CalendarMoment {
                year: 1935,
                month: 1,
                day: 2,
                hour: 0,
                minute: 0
            }
        );
    }

    #[test]
    fn end_of_january_advances_to_february() {
        let mut clock = SimClock::provisional();
        // 31 January 1935 23:45 is one tick before 1 February 1935 00:00.
        clock.advance_by(31 * 96 - 1);
        let january_end = clock.calendar();
        assert_eq!((january_end.month(), january_end.day()), (1, 31));
        assert_eq!((january_end.hour(), january_end.minute()), (23, 45));

        clock.advance();
        let february_start = clock.calendar();
        assert_eq!(
            february_start,
            CalendarMoment {
                year: 1935,
                month: 2,
                day: 1,
                hour: 0,
                minute: 0
            }
        );
    }

    #[test]
    fn end_of_december_advances_to_the_following_year() {
        let mut clock = SimClock::provisional();
        // 1935 has 365 days.
        clock.advance_by(365 * 96);
        let moment = clock.calendar();
        assert_eq!(
            moment,
            CalendarMoment {
                year: 1936,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0
            }
        );
    }

    #[test]
    fn year_1935_is_treated_as_a_non_leap_year() {
        assert!(!is_leap_year(1935));
        assert_eq!(days_in_month_value(1935, 2), 28);

        // February 1935 ends on the 28th and rolls into March.
        let mut clock = SimClock::provisional();
        clock.advance_by((31 + 28) * 96);
        let moment = clock.calendar();
        assert_eq!((moment.year(), moment.month(), moment.day()), (1935, 3, 1));
    }

    #[test]
    fn year_1936_is_treated_as_a_leap_year() {
        assert!(is_leap_year(1936));
        assert_eq!(days_in_month_value(1936, 2), 29);

        // 29 February 1936 exists and is followed by 1 March.
        let mut clock = SimClock::provisional();
        clock.advance_by(365 * 96 + (31 + 28) * 96);
        let feb_29 = clock.calendar();
        assert_eq!((feb_29.year(), feb_29.month(), feb_29.day()), (1936, 2, 29));
        clock.advance_by(96);
        let march_1 = clock.calendar();
        assert_eq!(
            (march_1.year(), march_1.month(), march_1.day()),
            (1936, 3, 1)
        );
    }

    #[test]
    fn gregorian_century_leap_year_rules_are_correct() {
        // Divisible by 100 but not by 400: not a leap year.
        assert!(!is_leap_year(1900));
        assert_eq!(days_in_month_value(1900, 2), 28);
        // Divisible by 400: a leap year.
        assert!(is_leap_year(2000));
        assert_eq!(days_in_month_value(2000, 2), 29);
    }

    #[test]
    fn time_formatting_always_uses_two_digit_24_hour_hour_and_minute() {
        let cases = [
            (0u8, 0u8, "00:00"),
            (0, 15, "00:15"),
            (1, 0, "01:00"),
            (9, 5, "09:05"),
            (23, 59, "23:59"),
        ];
        for (hour, minute, expected) in cases {
            let moment = CalendarMoment {
                year: 1935,
                month: 1,
                day: 1,
                hour,
                minute,
            };
            assert_eq!(moment.time_string(), expected);
        }
    }

    #[test]
    fn custom_epoch_is_used_for_calendar_conversion() {
        let epoch = SimEpoch::new(1944, 6, 6, 6, 30).unwrap();
        let clock = SimClock::new_at_epoch(epoch);
        let moment = clock.calendar();
        assert_eq!(moment.date_time_string(), "6 June 1944 - 06:30");
    }

    #[test]
    fn invalid_epochs_are_rejected() {
        assert_eq!(SimEpoch::new(1935, 0, 1, 0, 0), Err(InvalidEpochError));
        assert_eq!(SimEpoch::new(1935, 13, 1, 0, 0), Err(InvalidEpochError));
        assert_eq!(SimEpoch::new(1935, 1, 0, 0, 0), Err(InvalidEpochError));
        assert_eq!(SimEpoch::new(1935, 2, 30, 0, 0), Err(InvalidEpochError));
        assert_eq!(SimEpoch::new(1936, 2, 30, 0, 0), Err(InvalidEpochError));
        assert_eq!(SimEpoch::new(1935, 1, 1, 24, 0), Err(InvalidEpochError));
        assert_eq!(SimEpoch::new(1935, 1, 1, 0, 60), Err(InvalidEpochError));
        assert!(SimEpoch::new(2000, 2, 29, 23, 59).is_ok());
    }

    #[test]
    fn advancing_a_long_time_stays_representable() {
        let mut clock = SimClock::provisional();
        clock.advance_by(u64::MAX);
        // Conversion must not panic; only that it resolves deterministically.
        let _ = clock.calendar();
    }

    #[test]
    fn civil_day_round_trip_is_consistent_across_the_epoch() {
        for (y, m, d) in [
            (1935i64, 1u32, 1u32),
            (1935, 12, 31),
            (1936, 2, 29),
            (1900, 3, 1),
            (2000, 2, 29),
            (1970, 1, 1),
        ] {
            let days = days_from_civil(y, m, d);
            let (ry, rm, rd) = civil_from_days(days);
            assert_eq!((ry, rm, rd), (y, m, d));
        }
    }

    #[test]
    fn elapsed_minutes_match_the_tick_definition() {
        assert_eq!(MINUTES_PER_SIMULATION_TICK, 15);
        let epoch = SimEpoch::provisional_1935();
        // 4 ticks = 60 minutes = 1 hour, independent of the epoch.
        assert_eq!(
            calendar_moment(epoch, SimTick::new(4)).hour(),
            epoch.hour() + 1
        );
    }

    fn days_in_month_value(year: i64, month: u8) -> u8 {
        super::days_in_month(year, month)
    }
}
