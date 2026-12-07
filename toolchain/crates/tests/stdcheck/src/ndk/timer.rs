//! timer.device: arithmetic on times, the system time and the E-Clock.

use crate::Check;
use amiga_sys::types as t;
use amiga_sys::Timer;
use std::cmp::Ordering;

pub fn check() -> Check {
    {
        let timer = Timer::open().map_err(|error| error.to_string())?;
        let time = |tv_secs, tv_micro| t::timeval { tv_secs, tv_micro };
        let pair = |time: &t::timeval| (time.tv_secs, time.tv_micro);

        let mut sum = time(1, 600_000);
        ensure!(timer.AddTime(&mut sum, &time(2, 700_000)) && pair(&sum) == (4, 300_000));
        ensure!(timer.SubTime(&mut sum, &time(2, 700_000)) && pair(&sum) == (1, 600_000));
        ensure!(timer.AddTime(&mut sum, &time(0, 0)) && pair(&sum) == (1, 600_000));
        ensure!(timer.AddTime(&mut sum, &time(0, 999_999)) && pair(&sum) == (2, 599_999));

        // Microseconds of a million or more are refused and nothing is changed.
        ensure!(!timer.AddTime(&mut sum, &time(0, 1_000_000)) && !timer.SubTime(&mut sum, &time(0, u32::MAX)));
        let mut wrong = time(5, 1_000_000);
        ensure!(!timer.AddTime(&mut wrong, &time(1, 0)) && !timer.SubTime(&mut wrong, &time(1, 0)));
        ensure!(pair(&sum) == (2, 599_999) && pair(&wrong) == (5, 1_000_000));
        ensure!(timer.CmpTime(&wrong, &sum).is_none() && timer.CmpTime(&sum, &wrong).is_none());

        ensure!(timer.CmpTime(&time(2, 0), &time(1, 999_999)) == Some(Ordering::Greater));
        ensure!(timer.CmpTime(&time(1, 5), &time(1, 6)) == Some(Ordering::Less));
        ensure!(timer.CmpTime(&time(7, 7), &time(7, 7)) == Some(Ordering::Equal));
        ensure!(timer.CmpTime(&time(u32::MAX, 0), &time(0, 0)) == Some(Ordering::Greater));

        // The system time is normalized and does not run backwards.
        let (mut first, mut second) = (time(0, u32::MAX), time(0, u32::MAX));
        timer.GetSysTime(&mut first);
        timer.GetSysTime(&mut second);
        ensure!(first.tv_micro < 1_000_000 && second.tv_micro < 1_000_000);
        // A fast processor reads the clock twice within one of its steps.
        ensure!(timer.CmpTime(&second, &first) != Some(Ordering::Less));

        let (mut early, mut late) = (t::EClockVal { ev_hi: 0, ev_lo: 0 }, t::EClockVal { ev_hi: 0, ev_lo: 0 });
        let rate = timer.ReadEClock(&mut early);
        ensure!(rate != 0 && timer.ReadEClock(&mut late) == rate);
        ensure!((late.ev_hi, late.ev_lo) >= (early.ev_hi, early.ev_lo));
        println!("ndk: timer: E-Clock {rate} Hz");
        Ok(())
    }
}
