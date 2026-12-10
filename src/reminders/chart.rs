use super::Hydration;
use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, Timelike};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Period {
    #[default]
    Day,
    Week,
    Month,
}

impl Period {
    pub fn range(self, date: NaiveDate) -> Range<NaiveDate> {
        match self {
            Self::Day => date..date + Days::new(1),
            Self::Week => {
                let start = date - Days::new(date.weekday().num_days_from_monday().into());
                start..start + Days::new(7)
            }
            Self::Month => {
                let start = date.with_day(1).unwrap();
                start..start + Months::new(1)
            }
        }
    }

    pub fn buckets(self, hydration: &Hydration, range: &Range<NaiveDate>) -> Vec<u64> {
        let count = if self == Self::Day {
            24
        } else {
            (range.end - range.start).num_days() as usize
        };
        let mut buckets = vec![0; count];
        for drink in hydration.drinks.iter() {
            let time = DateTime::<Local>::from(drink.confirmed_at);
            let day = time.date_naive();
            if range.contains(&day) {
                let index = if self == Self::Day {
                    time.hour() as usize
                } else {
                    (day - range.start).num_days() as usize
                };
                buckets[index] += u64::from(drink.milliliters);
            }
        }
        buckets
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reminders::Drink;
    use chrono::TimeZone;

    #[test]
    fn historical_charts_include_local_boundaries_and_leap_day() {
        let date = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let drink = |m, d, h, ml| Drink {
            confirmed_at: Local.with_ymd_and_hms(2024, m, d, h, 0, 0).unwrap().into(),
            milliliters: ml,
        };
        let hydration = Hydration {
            drinks: vec![
                drink(2, 29, 0, 200),
                drink(2, 29, 0, 150),
                drink(2, 29, 23, 75),
                drink(3, 1, 0, 300),
            ]
            .into(),
            ..Default::default()
        };
        let feb = Period::Month.range(date(2024, 2, 17));
        let days = Period::Month.buckets(&hydration, &feb);
        assert_eq!(
            (days.len(), days[28], days.iter().sum::<u64>()),
            (29, 425, 425)
        );
        let week = Period::Week.range(feb.end);
        assert_eq!(
            Period::Week.buckets(&hydration, &week),
            [0, 0, 0, 425, 300, 0, 0]
        );
        let hours = Period::Day.buckets(&hydration, &Period::Day.range(date(2024, 2, 29)));
        assert_eq!((hours.len(), hours[0], hours[23]), (24, 350, 75));
        let year_boundary = Period::Week.range(date(2025, 1, 1));
        assert_eq!(year_boundary, date(2024, 12, 30)..date(2025, 1, 6));
        assert_eq!(Period::Week.buckets(&hydration, &year_boundary), [0; 7]);
    }
}
