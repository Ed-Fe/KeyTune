//! O fuso do computador: o dia em que um instante cai para quem usa o programa.
//!
//! O Python mostra as datas com `time.localtime`; os feeds e o banco guardam
//! instantes em UTC, e perto da meia-noite o dia de lá não é o daqui.

use keytune_core::text::civil_date;

/// Dias desde 1970 de um ano, mês e dia (o inverso de `civil_date`).
#[cfg_attr(not(windows), allow(dead_code))]
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Ano, mês e dia de um instante num fuso `offset` segundos a leste do UTC.
pub fn date_with_offset(epoch: i64, offset: i64) -> (i64, i64, i64) {
    civil_date((epoch + offset).div_euclid(86_400))
}

/// Ano, mês e dia de um instante (segundos desde 1970 em UTC) no fuso do computador.
pub fn local_date(epoch: i64) -> (i64, i64, i64) {
    date_with_offset(epoch, platform::offset(epoch))
}

#[cfg(windows)]
mod platform {
    use super::{civil_date, days_from_civil};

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
        fn SystemTimeToTzSpecificLocalTime(
            zone: *const u8,
            universal: *const SystemTime,
            local: *mut SystemTime,
        ) -> i32;
    }

    /// Quantos segundos o relógio do computador anda à frente do UTC naquele instante.
    pub fn offset(epoch: i64) -> i64 {
        // O Windows só conhece datas a partir de 1601.
        if !(0..=253_402_300_799).contains(&epoch) {
            return 0;
        }
        let (year, month, day) = civil_date(epoch.div_euclid(86_400));
        let in_day = epoch.rem_euclid(86_400);
        let universal = SystemTime {
            year: year as u16,
            month: month as u16,
            day: day as u16,
            hour: (in_day / 3600) as u16,
            minute: (in_day / 60 % 60) as u16,
            second: (in_day % 60) as u16,
            ..SystemTime::default()
        };
        let mut local = SystemTime::default();
        // SAFETY: a função só lê a primeira estrutura e escreve na segunda, as duas no
        // formato do Windows; o fuso nulo quer dizer o do computador.
        let done = unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &universal, &mut local) };
        if done == 0 {
            return 0;
        }
        let days = days_from_civil(i64::from(local.year), i64::from(local.month), i64::from(local.day));
        let seconds = i64::from(local.hour) * 3600 + i64::from(local.minute) * 60 + i64::from(local.second);
        days * 86_400 + seconds - epoch
    }
}

/// Fora do Windows o relógio é o UTC: o programa de verdade só roda lá.
#[cfg(not(windows))]
mod platform {
    pub fn offset(_epoch: i64) -> i64 {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_follows_the_time_zone() {
        // 29/02/2024 00:00 UTC.
        let midnight = 1_709_164_800;
        assert_eq!(date_with_offset(midnight, 0), (2024, 2, 29));
        // Em Brasília (UTC-3) ainda é a noite do dia 28.
        assert_eq!(date_with_offset(midnight, -3 * 3600), (2024, 2, 28));
        assert_eq!(date_with_offset(midnight + 20 * 3600, 5 * 3600 + 1800), (2024, 3, 1));
        assert_eq!(date_with_offset(0, -3 * 3600), (1969, 12, 31));
    }

    #[test]
    fn civil_days_go_both_ways() {
        for days in [-1, 0, 1, 59, 365, 19_782, 20_000, 47_482] {
            let (year, month, day) = civil_date(days);
            assert_eq!(days_from_civil(year, month, day), days);
        }
    }

    #[test]
    fn the_local_date_is_within_a_day_of_utc() {
        let epoch = 1_709_164_800 + 12 * 3600;
        let utc = date_with_offset(epoch, 0);
        let local = local_date(epoch);
        let (a, b) = (days_from_civil(utc.0, utc.1, utc.2), days_from_civil(local.0, local.1, local.2));
        assert!((a - b).abs() <= 1, "{utc:?} {local:?}");
    }
}
