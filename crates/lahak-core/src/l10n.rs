//! Locale-aware formatting of dates, times, and numbers (l10n).
//!
//! Internationalization (see [`crate::i18n`]) selects a language and
//! translates messages. Localization formats structured data for that same
//! language: dates, times, and numbers, using CLDR data compiled into the
//! binary through ICU4X. The selected formatting locale is the current
//! request's resolved language, exposed as [`TemplateMeta::l10n`].
//!
//! Only Gregorian dates are formatted; calendar systems, time zones,
//! currency, and percent formatting are not part of this module. Dates and
//! times are formatted in the offset they carry, which is UTC for values read
//! from the database (`TIMESTAMPTZ`).

use std::fmt;

use ::time::{Date, OffsetDateTime, Time};
use icu_calendar::Gregorian;
use icu_datetime::fieldsets::{T, YMD};
use icu_datetime::input::{Date as IcuDate, DateTime as IcuDateTime, Time as IcuTime};
use icu_datetime::options::Length;
use icu_datetime::{FixedCalendarDateTimeFormatter, NoCalendarFormatter};
use icu_decimal::input::{Decimal, FloatPrecision};
use icu_decimal::DecimalFormatter;
use icu_locale_core::Locale;

use crate::extractors::TemplateMeta;

/// Bidi isolate start (first strong isolate) used around localized dates in
/// right-to-left layouts.
const RTL_DATE_ISOLATE_START: char = '\u{2068}';
/// Bidi isolate end (pop directional isolate).
const RTL_ISOLATE_END: char = '\u{2069}';

/// A length style for date and date-time formatting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// Short numeric form, such as `1/2/27`.
    Short,
    /// Abbreviated form, such as `Jan 2, 2027`.
    #[default]
    Medium,
    /// Spelled-out form, such as `January 2, 2027`.
    Long,
}

impl Style {
    /// Parse a style name from a template filter argument.
    ///
    /// Unknown names fall back to [`Style::Medium`].
    pub fn parse(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "short" => Self::Short,
            "long" => Self::Long,
            _ => Self::Medium,
        }
    }

    fn length(self) -> Length {
        match self {
            Self::Short => Length::Short,
            Self::Medium => Length::Medium,
            Self::Long => Length::Long,
        }
    }
}

/// Formats dates, times, and numbers for one language and direction.
///
/// Obtain a formatter from [`TemplateMeta::l10n`] in templates and handlers,
/// or build one directly from the negotiated language and direction with
/// [`Formatter::new`]. The CLDR data is compiled into the binary; formatting
/// does not perform I/O.
///
/// Fallback behavior: if the language identifier cannot be parsed the root
/// locale is used, and if ICU4X cannot format a value the output falls back to
/// an ASCII-like representation instead of failing.
#[derive(Clone, Debug)]
pub struct Formatter {
    locale: Locale,
    rtl: bool,
}

impl Formatter {
    /// Create a formatter for a BCP 47 language identifier and text direction.
    ///
    /// `direction` is `"rtl"` for right-to-left languages and `"ltr"`
    /// otherwise, matching [`TemplateMeta::direction`].
    pub fn new(language: &str, direction: &str) -> Self {
        Self {
            locale: language.parse::<Locale>().unwrap_or(Locale::UNKNOWN),
            rtl: direction.eq_ignore_ascii_case("rtl"),
        }
    }

    /// Return whether formatted dates are wrapped in bidi isolates.
    pub fn is_rtl(&self) -> bool {
        self.rtl
    }

    /// Format a date with the default [`Style::Medium`] style.
    pub fn date(&self, value: Date) -> String {
        self.date_with_style(value, Style::Medium)
    }

    /// Format a date with the given style.
    pub fn date_with_style(&self, value: Date, style: Style) -> String {
        let fallback = || self.fallback_date(value);
        let Some(icu_date) = to_icu_date(value) else {
            return self.isolate_date(fallback());
        };
        let formatter = FixedCalendarDateTimeFormatter::<Gregorian, YMD>::try_new(
            self.locale.clone().into(),
            YMD::for_length(style.length()),
        );
        match formatter {
            Ok(formatter) => self.isolate_date(formatter.format(&icu_date).to_string()),
            Err(_) => self.isolate_date(fallback()),
        }
    }

    /// Format a date and time with the default [`Style::Medium`] style and
    /// minute precision.
    pub fn datetime(&self, value: OffsetDateTime) -> String {
        self.datetime_with_style(value, Style::Medium)
    }

    /// Format a date and time with the given style and minute precision.
    pub fn datetime_with_style(&self, value: OffsetDateTime, style: Style) -> String {
        self.format_datetime(value, style, false)
    }

    /// Format a date and time with the default [`Style::Medium`] style and
    /// second precision.
    pub fn datetime_precise(&self, value: OffsetDateTime) -> String {
        self.format_datetime(value, Style::Medium, true)
    }

    /// Format a time of day with minute precision.
    pub fn time(&self, value: Time) -> String {
        self.format_time(value, false)
    }

    /// Format a time of day with second precision.
    pub fn time_precise(&self, value: Time) -> String {
        self.format_time(value, true)
    }

    /// Format a number with locale-aware grouping and digits.
    ///
    /// Floating-point values are rounded to three fractional digits. Numbers
    /// are returned without bidi isolation; use the [`number`] filter or Fluent
    /// interpolation, both of which handle bidi safely.
    pub fn number(&self, value: impl FormattableNumber) -> String {
        let fallback = value.fallback_string();
        let Some(decimal) = value.to_decimal() else {
            return fallback;
        };
        match DecimalFormatter::try_new(self.locale.clone().into(), Default::default()) {
            Ok(formatter) => formatter.format(&decimal).to_string(),
            Err(_) => fallback,
        }
    }

    fn format_datetime(&self, value: OffsetDateTime, style: Style, seconds: bool) -> String {
        let fallback = || self.fallback_datetime(value, seconds);
        let (Some(icu_date), Some(icu_time)) =
            (to_icu_date(value.date()), to_icu_time(value.time()))
        else {
            return self.isolate_date(fallback());
        };
        let fieldset = YMD::for_length(style.length());
        let fieldset = if seconds {
            fieldset.with_time_hms()
        } else {
            fieldset.with_time_hm()
        };
        let formatter = FixedCalendarDateTimeFormatter::<Gregorian, _>::try_new(
            self.locale.clone().into(),
            fieldset,
        );
        match formatter {
            Ok(formatter) => {
                let input = IcuDateTime {
                    date: icu_date,
                    time: icu_time,
                };
                self.isolate_date(formatter.format(&input).to_string())
            }
            Err(_) => self.isolate_date(fallback()),
        }
    }

    fn format_time(&self, value: Time, seconds: bool) -> String {
        let fallback = || self.fallback_time(value, seconds);
        let Some(icu_time) = to_icu_time(value) else {
            return self.isolate_date(fallback());
        };
        let fieldset = if seconds { T::hms() } else { T::hm() };
        let formatter = NoCalendarFormatter::<T>::try_new(self.locale.clone().into(), fieldset);
        match formatter {
            Ok(formatter) => self.isolate_date(formatter.format(&icu_time).to_string()),
            Err(_) => self.isolate_date(fallback()),
        }
    }

    fn isolate_date(&self, text: String) -> String {
        if self.rtl {
            format!("{RTL_DATE_ISOLATE_START}{text}{RTL_ISOLATE_END}")
        } else {
            text
        }
    }

    fn fallback_date(&self, value: Date) -> String {
        format!(
            "{:04}-{:02}-{:02}",
            value.year(),
            u8::from(value.month()),
            value.day()
        )
    }

    fn fallback_time(&self, value: Time, seconds: bool) -> String {
        if seconds {
            format!(
                "{:02}:{:02}:{:02}",
                value.hour(),
                value.minute(),
                value.second()
            )
        } else {
            format!("{:02}:{:02}", value.hour(), value.minute())
        }
    }

    fn fallback_datetime(&self, value: OffsetDateTime, seconds: bool) -> String {
        format!(
            "{} {}",
            self.fallback_date(value.date()),
            self.fallback_time(value.time(), seconds)
        )
    }
}

fn to_icu_date(value: Date) -> Option<IcuDate<Gregorian>> {
    IcuDate::try_new_gregorian(value.year(), u8::from(value.month()), value.day()).ok()
}

fn to_icu_time(value: Time) -> Option<IcuTime> {
    IcuTime::try_new(
        value.hour(),
        value.minute(),
        value.second(),
        value.nanosecond(),
    )
    .ok()
}

/// A date value that can be passed to the [`date`] template filter.
pub trait DateLike {
    /// Return the date to format.
    fn l10n_date(&self) -> Date;
}

impl DateLike for Date {
    fn l10n_date(&self) -> Date {
        *self
    }
}

impl DateLike for OffsetDateTime {
    fn l10n_date(&self) -> Date {
        self.date()
    }
}

impl<T: DateLike + ?Sized> DateLike for &T {
    fn l10n_date(&self) -> Date {
        (**self).l10n_date()
    }
}

/// A time value that can be passed to the [`time`] template filter.
pub trait TimeLike {
    /// Return the time of day to format.
    fn l10n_time(&self) -> Time;
}

impl TimeLike for Time {
    fn l10n_time(&self) -> Time {
        *self
    }
}

impl TimeLike for OffsetDateTime {
    fn l10n_time(&self) -> Time {
        self.time()
    }
}

impl<T: TimeLike + ?Sized> TimeLike for &T {
    fn l10n_time(&self) -> Time {
        (**self).l10n_time()
    }
}

/// A numeric value that can be passed to the [`Formatter::number`] method and
/// the [`number`] template filter.
///
/// Implemented for the standard integer and floating-point types. Floating
/// point values are rounded to three fractional digits.
pub trait FormattableNumber {
    /// Convert the value to an ICU decimal, or return `None` when the value is
    /// not finite or cannot be represented.
    #[doc(hidden)]
    fn to_decimal(&self) -> Option<Decimal>;

    /// Return a plain fallback rendering when the value cannot be formatted.
    #[doc(hidden)]
    fn fallback_string(&self) -> String;
}

macro_rules! impl_integer_number {
    ($($ty:ty),* $(,)?) => {
        $(
            impl FormattableNumber for $ty {
                fn to_decimal(&self) -> Option<Decimal> {
                    Some(Decimal::from(*self))
                }

                fn fallback_string(&self) -> String {
                    self.to_string()
                }
            }
        )*
    };
}

impl_integer_number!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

macro_rules! impl_float_number {
    ($($ty:ty),* $(,)?) => {
        $(
            impl FormattableNumber for $ty {
                fn to_decimal(&self) -> Option<Decimal> {
                    Decimal::try_from_f64(*self as f64, FloatPrecision::Magnitude(-3)).ok()
                }

                fn fallback_string(&self) -> String {
                    self.to_string()
                }
            }
        )*
    };
}

impl_float_number!(f32, f64);

impl<T: FormattableNumber + ?Sized> FormattableNumber for &T {
    fn to_decimal(&self) -> Option<Decimal> {
        (**self).to_decimal()
    }

    fn fallback_string(&self) -> String {
        (**self).fallback_string()
    }
}

/// Askama filters that format dates, times, and numbers for the request's
/// language.
///
/// Templates fetch the request metadata through the `i18n` filter pattern, so
/// the template must expose `meta: TemplateMeta`. The filters accept an
/// optional style name (`short`, `medium`, or `long`) for dates and
/// date-times.
#[allow(missing_docs)]
mod filter {
    use super::*;

    #[askama::filter_fn]
    pub fn date(
        value: impl DateLike,
        values: &dyn askama::Values,
        #[optional("medium")] style: &str,
    ) -> askama::Result<String> {
        let meta = askama::get_value::<TemplateMeta>(values, "meta")?;
        Ok(meta
            .l10n()
            .date_with_style(value.l10n_date(), Style::parse(style)))
    }

    #[askama::filter_fn]
    pub fn datetime(
        value: &OffsetDateTime,
        values: &dyn askama::Values,
        #[optional("medium")] style: &str,
    ) -> askama::Result<String> {
        let meta = askama::get_value::<TemplateMeta>(values, "meta")?;
        Ok(meta.l10n().datetime_with_style(*value, Style::parse(style)))
    }

    #[askama::filter_fn]
    pub fn time(value: impl TimeLike, values: &dyn askama::Values) -> askama::Result<String> {
        let meta = askama::get_value::<TemplateMeta>(values, "meta")?;
        Ok(meta.l10n().time(value.l10n_time()))
    }

    #[askama::filter_fn]
    pub fn number(
        value: impl FormattableNumber + fmt::Display,
        values: &dyn askama::Values,
    ) -> askama::Result<String> {
        let meta = askama::get_value::<TemplateMeta>(values, "meta")?;
        Ok(meta.l10n().number(value))
    }
}

pub use filter::{date, datetime, number, time};

#[cfg(test)]
mod tests {
    use ::time::macros::{date, datetime, time};

    use super::{Formatter, Style};
    use crate::l10n;

    #[test]
    fn dates_follow_the_locale() {
        let english = Formatter::new("en-US", "ltr");
        let hebrew = Formatter::new("he", "rtl");

        assert_eq!(english.date(date!(2027 - 01 - 02)), "Jan 2, 2027");
        assert_eq!(
            hebrew.date(date!(2027 - 01 - 02)),
            "\u{2068}2 בינו׳ 2027\u{2069}"
        );
    }

    #[test]
    fn date_styles_change_length() {
        let english = Formatter::new("en-US", "ltr");

        assert_eq!(
            english.date_with_style(date!(2027 - 01 - 02), Style::Long),
            "January 2, 2027"
        );
        assert_eq!(
            english.date_with_style(date!(2027 - 01 - 02), Style::Short),
            "1/2/27"
        );
    }

    #[test]
    fn numbers_use_locale_grouping() {
        assert_eq!(
            Formatter::new("en-US", "ltr").number(1_234_567),
            "1,234,567"
        );
        assert_eq!(
            Formatter::new("de-DE", "ltr").number(1_234_567),
            "1.234.567"
        );
    }

    #[test]
    fn datetimes_and_times_respect_the_direction() {
        let english = Formatter::new("en-US", "ltr");
        let hebrew = Formatter::new("he", "rtl");
        let moment = datetime!(2027-01-02 14:05:00 UTC);

        assert_eq!(english.datetime(moment), "Jan 2, 2027, 2:05\u{202f}PM");
        assert_eq!(
            english.datetime_precise(moment),
            "Jan 2, 2027, 2:05:00\u{202f}PM"
        );
        assert_eq!(english.time(time!(14:05)), "2:05\u{202f}PM");
        assert!(hebrew.datetime(moment).starts_with('\u{2068}'));
        assert!(hebrew.datetime(moment).ends_with('\u{2069}'));
    }

    #[test]
    fn invalid_locales_fall_back_to_root_formatting() {
        let formatter = Formatter::new("not a locale", "ltr");

        assert!(!formatter.date(date!(2027 - 01 - 02)).is_empty());
        assert!(!formatter.number(12345).is_empty());
    }

    #[test]
    fn template_filters_format_with_the_request_locale() {
        use std::any::Any;

        use askama::Template;
        use time::OffsetDateTime;

        use crate::extractors::test_meta;

        #[derive(Template)]
        #[template(
            source = r#"<time>{{ moment | l10n::datetime }}</time><span>{{ moment | l10n::datetime("short") }}</span><b>{{ count | l10n::number }}</b><i>{{ day | l10n::date("long") }}</i><em>{{ moment | l10n::time }}</em>"#,
            ext = "html"
        )]
        struct L10nTemplate {
            meta: crate::extractors::TemplateMeta,
            moment: OffsetDateTime,
            count: i64,
            day: time::Date,
        }

        let template = L10nTemplate {
            meta: test_meta(),
            moment: datetime!(2027-01-02 14:05:00 UTC),
            count: 1_234_567,
            day: date!(2027 - 01 - 02),
        };
        let values = [("meta", &template.meta as &dyn Any)];
        let html = template.render_with_values(&values).unwrap();

        assert!(html.contains("Jan 2, 2027, 2:05"), "{html}");
        assert!(html.contains("1/2/27"), "{html}");
        assert!(html.contains("<b>1,234,567</b>"), "{html}");
        assert!(html.contains("<i>January 2, 2027</i>"), "{html}");
        assert!(html.contains("<em>2:05"), "{html}");
    }
}
