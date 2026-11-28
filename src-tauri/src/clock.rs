//! Время запроса: одна точка, из которой команды берут «сейчас» (аудит 2026-10-15, A1).
//!
//! Метки изменений пишутся по UTC, а календарные границы («текущий месяц», «сегодня») — по
//! местной дате пользователя. Выводить одно из другого нельзя: в UTC+N первые N часов месяца по
//! UTC ещё прошлый.

use std::sync::atomic::{AtomicBool, Ordering};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use planning_budget_core::YearMonth;

use crate::AppError;

/// Часовой пояс системы. `ZonedDateTime::now()` молча берёт UTC, если пояс не определён, и
/// «сегодня» уезжает на соседние сутки без следа; здесь тот же откат, но с записью в
/// журнал — один раз за запуск, без названия пояса.
fn system_zone() -> TimeZone {
    static WARNED: AtomicBool = AtomicBool::new(false);
    TimeZone::try_system().unwrap_or_else(|_| {
        if !WARNED.swap(true, Ordering::Relaxed) {
            tracing::warn!("system time zone not detected, local dates follow UTC");
        }
        TimeZone::UTC
    })
}

/// Момент запроса: метка UTC и местная календарная дата одного и того же мгновения.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub utc: Timestamp,
    pub today: Date,
}

impl Now {
    /// Берёт текущее время один раз; метка и дата не расходятся даже на границе суток.
    #[must_use]
    pub fn capture() -> Self {
        let utc = Timestamp::now();
        Self {
            utc,
            today: utc.to_zoned_datetime(system_zone()).date(),
        }
    }

    /// Текущий месяц по местной дате.
    ///
    /// # Errors
    /// Год вне диапазона `YearMonth`.
    pub fn month(&self) -> Result<YearMonth, AppError> {
        YearMonth::new(self.year(), u8::try_from(self.today.month()).unwrap_or(1))
            .map_err(|_| AppError::invalid_field("month_invalid", "month"))
    }

    /// Местный календарный год; для года вне `u16` (дата далеко за пределами домена) — границы типа.
    #[must_use]
    pub fn year(&self) -> u16 {
        u16::try_from(self.today.year().max(0)).unwrap_or(u16::MAX)
    }
}
