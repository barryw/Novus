//@ pass
#![forbid(unsafe_code)]
use amiga::arexx::prelude::*;
use amiga::arexx::HostError;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    fn add(&mut self, amount: i32) -> i32 {
        self.value += amount;
        self.value
    }

    fn get(&self) -> i32 {
        self.value
    }

    fn name(&self, text: Option<&str>, upper: bool) -> Option<String> {
        text.map(|text| if upper { text.to_uppercase() } else { text.into() })
    }

    fn total(&self, numbers: &[String], start: Option<i32>) -> Result<i32, RexxError> {
        numbers.iter().try_fold(start.unwrap_or(0), |sum, text| {
            text.parse::<i32>().map(|value| sum + value).map_err(|_| RexxError::error(1))
        })
    }

    #[arexx(name = "SAY", template = "TEXT/A/F")]
    fn say_text(&self, text: String) -> String {
        text
    }

    fn quit(&mut self) {
        self.value = -1;
    }
}

fn main() -> Result<(), HostError> {
    let rexx = Rexx::open()?;
    let host = rexx.host::<Counter>()?;
    println!("ARexx port {}", host.name());
    let mut counter = Counter::default();
    let _mask = host.signal_mask();
    host.run(&mut counter, |counter| counter.value < 0);
    Ok(())
}
