use anyhow::{Result, bail};
use chrono::{Datelike, Days, NaiveDate, TimeDelta};

use crate::query::parse_date;

pub(crate) fn parse_editor_date(value: &str, today: NaiveDate) -> Result<Option<NaiveDate>> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let expanded = if value.bytes().all(|byte| byte.is_ascii_digit()) {
        match value.len() {
            8 => format!("{}-{}-{}", &value[..4], &value[4..6], &value[6..]),
            6 => format!("20{}-{}-{}", &value[..2], &value[2..4], &value[4..]),
            4 => format!("{:04}-{}-{}", today.year(), &value[..2], &value[2..]),
            _ => value.to_owned(),
        }
    } else {
        value.to_owned()
    };
    if let Ok(date) = parse_date(&expanded) {
        return Ok(Some(date));
    }
    bail!("Invalid date '{value}'. Use YYYY-MM-DD, YYYYMMDD, YYMMDD, or MMDD.")
}

/// The calendar keeps typed offsets relative to today, and arrow movements
/// relative to the day currently highlighted.
#[derive(Clone, Debug)]
pub(crate) struct Calendar {
    pub base: NaiveDate,
    pub input: String,
}

impl Calendar {
    pub fn new(base: NaiveDate) -> Self {
        Self {
            base,
            input: String::new(),
        }
    }

    /// An empty expression selects the highlighted day. Only x clears the date.
    pub fn preview(&self, today: NaiveDate) -> Result<Option<NaiveDate>, ()> {
        use crate::planning::DuePreset;

        let value = self.input.trim();
        let date = match value {
            "" => self.base,
            "x" => return Ok(None),
            "t" => today,
            "T" => today.succ_opt().ok_or(())?,
            // Keep the prefix of "thu" usable as the sequence today, then left.
            "th" => today.pred_opt().ok_or(())?,
            "Th" => today,
            "w" => DuePreset::NextMonday
                .resolve(today)
                .map_err(|_| ())?
                .ok_or(())?,
            _ if value.starts_with('+') => {
                let digits = &value[1..];
                let (amount, scale) = digits.strip_suffix('w').map_or((digits, 1), |n| (n, 7));
                if !amount.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(());
                }
                let days = amount
                    .parse::<u64>()
                    .map_err(|_| ())?
                    .checked_mul(scale)
                    .ok_or(())?;
                today.checked_add_days(Days::new(days)).ok_or(())?
            }
            _ => {
                let weekdays = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
                if let Some(day) = weekdays
                    .iter()
                    .position(|name| value.eq_ignore_ascii_case(name))
                {
                    let delta =
                        (day as u64 + 6 - u64::from(today.weekday().num_days_from_monday())) % 7
                            + 1;
                    today.checked_add_days(Days::new(delta)).ok_or(())?
                } else {
                    parse_editor_date(value, today).map_err(|_| ())?.ok_or(())?
                }
            }
        };
        if !(1..=9999).contains(&date.year()) {
            return Err(());
        }
        Ok(Some(date))
    }

    pub fn step(&mut self, days: i64, today: NaiveDate) {
        if let Ok(date) = self.preview(today)
            && let Some(next) = date
                .unwrap_or(self.base)
                .checked_add_signed(TimeDelta::days(days))
            && (1..=9999).contains(&next.year())
        {
            self.base = next;
            self.input.clear();
        }
    }

    pub fn type_char(&mut self, c: char, today: NaiveDate) {
        // "th" starts Thursday. A single t still previews today.
        match c {
            'h' if !self.input.eq_ignore_ascii_case("t") => self.step(-1, today),
            'l' => self.step(1, today),
            'j' => self.step(7, today),
            'k' => self.step(-7, today),
            _ => self.input.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::Query;

    #[test]
    fn calendar_uses_today_for_expressions_and_the_preview_for_steps() {
        let today = parse_date("2026-12-29").unwrap();
        let base = parse_date("2025-01-05").unwrap();
        for (expression, expected) in [
            ("j", "2025-01-12"),
            ("kjhl", "2025-01-05"),
            ("+3", "2027-01-01"),
            ("+2w", "2027-01-12"),
            ("+0", "2026-12-29"),
            ("wj", "2027-01-11"),
            ("th", "2026-12-28"),
            ("Th", "2026-12-29"),
            ("wll", "2027-01-06"),
            ("tue", "2027-01-05"),
            ("wed", "2026-12-30"),
            ("thu", "2026-12-31"),
            ("fri", "2027-01-01"),
            ("270115", "2027-01-15"),
            ("2028-02-29", "2028-02-29"),
            ("T", "2026-12-30"),
        ] {
            let mut calendar = Calendar::new(base);
            for c in expression.chars() {
                calendar.type_char(c, today);
            }
            assert_eq!(
                calendar.preview(today),
                Ok(Some(parse_date(expected).unwrap())),
                "{expression}"
            );
        }
        let mut calendar = Calendar::new(base);
        for bad in [
            "+",
            "+w",
            "++3",
            "+18446744073709551615w",
            "+99999999",
            "00000101",
            "0230",
            "fr",
        ] {
            calendar.input = bad.into();
            assert!(calendar.preview(today).is_err(), "{bad}");
            calendar.step(1, today);
            assert_eq!(calendar.input, bad);
        }
        calendar.input = "x".into();
        assert_eq!(calendar.preview(today), Ok(None));
        calendar = Calendar::new(parse_date("9999-12-31").unwrap());
        calendar.step(1, today);
        assert_eq!(calendar.base, parse_date("9999-12-31").unwrap());
    }

    #[test]
    fn accepts_iso_and_compact_dates_without_changing_external_date_syntax() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 8).unwrap();
        let expected = NaiveDate::from_ymd_opt(2026, 11, 9).unwrap();
        for input in ["2026-11-09", "20261109", "261109", "1109"] {
            assert_eq!(parse_editor_date(input, today).unwrap(), Some(expected));
            assert_eq!(
                parse_editor_date(&format!(" \t{input}\n"), today).unwrap(),
                Some(expected)
            );
        }
        for input in ["20261109", "261109", "1109"] {
            assert!(parse_date(input).is_err());
            assert!(Query::parse(&format!("due:{input}")).is_err());
        }
        for input in ["", " \t\n"] {
            assert_eq!(parse_editor_date(input, today).unwrap(), None);
        }
    }

    #[test]
    fn short_years_always_use_2000_through_2099() {
        let today = NaiveDate::from_ymd_opt(2105, 1, 1).unwrap();
        for (input, expected) in [
            ("000229", "2000-02-29"),
            ("700101", "2070-01-01"),
            ("991231", "2099-12-31"),
            ("19991231", "1999-12-31"),
        ] {
            assert_eq!(
                parse_editor_date(input, today).unwrap(),
                Some(parse_date(expected).unwrap())
            );
        }
    }

    #[test]
    fn month_and_day_use_the_injected_year_without_rolling_forward() {
        let december = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let january = december.succ_opt().unwrap();
        assert_eq!(
            parse_editor_date("0101", december).unwrap(),
            Some(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap())
        );
        assert_eq!(parse_editor_date("0101", january).unwrap(), Some(january));
        let normalized = parse_editor_date("0101", december)
            .unwrap()
            .unwrap()
            .to_string();
        assert_eq!(
            parse_editor_date(&normalized, january).unwrap(),
            Some(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap())
        );
        assert!(parse_editor_date("0229", december).is_err());
        assert_eq!(
            parse_editor_date("0229", NaiveDate::from_ymd_opt(2028, 1, 1).unwrap()).unwrap(),
            Some(NaiveDate::from_ymd_opt(2028, 2, 29).unwrap())
        );
    }

    #[test]
    fn rejects_impossible_dates_non_ascii_digits_and_incomplete_input() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 8).unwrap();
        for input in [
            "2026-02-29",
            "20260229",
            "260229",
            "0230",
            "0000",
            "1301",
            "1131",
            "2026-",
            "2026-1-09",
            "2026-01-9",
            "26-11-09",
            "11-09",
            "11/09",
            "110",
            "11090",
            "2026110",
            "202611090",
            "20 61109",
            "２６１１０９",
            "١١٠٩",
            "1109x",
            "+20261109",
        ] {
            let error = parse_editor_date(input, today).unwrap_err();
            assert_eq!(
                error.to_string(),
                format!("Invalid date '{input}'. Use YYYY-MM-DD, YYYYMMDD, YYMMDD, or MMDD.")
            );
        }
    }
}
