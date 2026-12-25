//! A data e a hora locais, para nomes de pasta e linhas de log.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

impl Moment {
    /// `2026-07-27 21:05:09`, como o `strftime` do log em Python.
    pub fn log_stamp(&self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }

    /// `20260727-210509`, para o nome da pasta de backup.
    pub fn folder_stamp(&self) -> String {
        format!("{:04}{:02}{:02}-{:02}{:02}{:02}", self.year, self.month, self.day, self.hour, self.minute, self.second)
    }
}

#[cfg(windows)]
pub fn now() -> Moment {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    unsafe extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
    }
    let mut time = SystemTime::default();
    // SAFETY: `time` tem o formato de SYSTEMTIME e vale durante a chamada.
    unsafe { GetLocalTime(&mut time) };
    Moment {
        year: time.year,
        month: time.month,
        day: time.day,
        hour: time.hour,
        minute: time.minute,
        second: time.second,
    }
}

/// Fora do Windows, a hora de Greenwich: o que importa é o nome ser único e ordenável.
#[cfg(not(windows))]
pub fn now() -> Moment {
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_secs());
    from_unix(seconds)
}

#[cfg(any(test, not(windows)))]
fn from_unix(seconds: u64) -> Moment {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    // Dias desde 1970 para ano, mês e dia (calendário gregoriano).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    Moment {
        year: year as u16,
        month: month as u16,
        day: day as u16,
        hour: (rest / 3_600) as u16,
        minute: (rest % 3_600 / 60) as u16,
        second: (rest % 60) as u16,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_time_becomes_a_calendar_date() {
        let moment = from_unix(1_785_186_309);
        assert_eq!(moment.log_stamp(), "2026-07-27 21:05:09");
        assert_eq!(from_unix(0).folder_stamp(), "19700101-000000");
        assert_eq!(from_unix(951_782_400).log_stamp(), "2000-02-29 00:00:00");
    }
}
