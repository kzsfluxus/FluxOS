//! Hungarian public holidays (Munka törvénykönyve 102. § (1), as amended in
//! 2026: December 24 is a day off from 2026 on). Moved working days, which a
//! decree sets each year, are not included.

use fluxos_egui::t;
use fluxos_egui::time::Date;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Holiday {
    pub name: &'static str,
    /// A day off by law (munkaszüneti nap); Easter and Pentecost Sunday are named only.
    pub day_off: bool,
}

/// Easter Sunday (Gregorian; anonymous / Meeus–Jones–Butcher algorithm).
pub fn easter(year: i32) -> Date {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    Date::new(year, month as u32, day as u32)
}

pub fn holiday(d: Date) -> Option<Holiday> {
    let named = |name| Some(Holiday { name, day_off: true });
    match (d.month, d.day) {
        (1, 1) => return named(t("Újév")),
        (3, 15) => return named(t("Nemzeti ünnep")),
        (5, 1) => return named(t("A munka ünnepe")),
        (8, 20) => return named(t("Államalapítás ünnepe")),
        (10, 23) => return named(t("Nemzeti ünnep")),
        (11, 1) => return named(t("Mindenszentek")),
        (12, 24) => return Some(Holiday { name: t("Szenteste"), day_off: d.year >= 2026 }),
        (12, 25) => return named(t("Karácsony")),
        (12, 26) => return named(t("Karácsony másnapja")),
        _ => {}
    }
    let offset = d.to_days() - easter(d.year).to_days();
    match offset {
        // Good Friday has been a day off since 2017.
        -2 => Some(Holiday { name: t("Nagypéntek"), day_off: d.year >= 2017 }),
        0 => Some(Holiday { name: t("Húsvétvasárnap"), day_off: false }),
        1 => named(t("Húsvéthétfő")),
        49 => Some(Holiday { name: t("Pünkösdvasárnap"), day_off: false }),
        50 => named(t("Pünkösdhétfő")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easter_dates() {
        assert_eq!(easter(2024), Date::new(2024, 3, 31));
        assert_eq!(easter(2025), Date::new(2025, 4, 20));
        assert_eq!(easter(2026), Date::new(2026, 4, 5));
        assert_eq!(easter(2027), Date::new(2027, 3, 28));
        assert_eq!(easter(2038), Date::new(2038, 4, 25), "latest possible");
    }

    #[test]
    fn hungarian_holidays() {
        let h = |y, m, d| holiday(Date::new(y, m, d));
        assert_eq!(h(2026, 3, 15).unwrap().name, "Nemzeti ünnep");
        assert_eq!(h(2026, 4, 3).unwrap().name, "Nagypéntek");
        assert_eq!(h(2026, 4, 6).unwrap().name, "Húsvéthétfő");
        assert_eq!(h(2026, 5, 25).unwrap().name, "Pünkösdhétfő");
        assert!(!h(2026, 5, 24).unwrap().day_off, "Pentecost Sunday is named, not a separate day off");
        assert!(h(2026, 12, 24).unwrap().day_off, "Szenteste: day off from 2026");
        assert!(!h(2025, 12, 24).unwrap().day_off);
        assert_eq!(h(2026, 12, 11), None);
        // 12 days off a year from 2026 (the law's list), all distinct.
        let mut d = Date::new(2027, 1, 1);
        let mut off = 0;
        while d.year == 2027 {
            off += h(d.year, d.month, d.day).filter(|x| x.day_off).is_some() as i32;
            d = d.add_days(1);
        }
        assert_eq!(off, 12);
    }
}
