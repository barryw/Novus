//! A counter that ARexx scripts drive through the port `COUNTER`
//! (`COUNTER.1` and so on when one is already running). Try `rx counter.rexx`.
#![forbid(unsafe_code)]

use amiga::arexx::HostError;
use amiga::arexx::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
    quit: bool,
}

#[arexx_host(port = "COUNTER")]
impl Counter {
    /// `ADD AMOUNT/A/N`: adds and answers the new value.
    fn add(&mut self, amount: i32) -> i32 {
        self.value = self.value.saturating_add(amount);
        self.value
    }

    /// `GET`: answers the value.
    fn get(&self) -> i32 {
        self.value
    }

    /// `DIVIDE BY/A/N`: RC 10, RC2 1 when dividing by zero.
    fn divide(&mut self, by: i32) -> Result<i32, RexxError> {
        self.value = self.value.checked_div(by).ok_or(RexxError::error(1))?;
        Ok(self.value)
    }

    /// `LABEL TEXT,UPPER/S`: answers the value with a label.
    fn label(&self, text: Option<&str>, upper: bool) -> String {
        let label = format!("{}={}", text.unwrap_or("value"), self.value);
        if upper { label.to_uppercase() } else { label }
    }

    /// `SUM NUMBERS/M`: answers the sum of the numbers, or RC 5 if one is not.
    fn sum(&self, numbers: Vec<String>) -> Result<i32, RexxError> {
        numbers.iter().map(|text| text.parse::<i32>().map_err(|_| RexxError::warn(2))).sum()
    }

    /// `ECHO TEXT/A/F`: answers the rest of the line as written.
    #[arexx(template = "TEXT/A/F")]
    fn echo(&self, text: &str) -> String {
        text.into()
    }

    /// `RESET`: sets the value to zero; no result.
    fn reset(&mut self) {
        self.value = 0;
    }

    /// `QUIT`: ends the program.
    fn quit(&mut self) {
        self.quit = true;
    }
}

fn main() -> Result<(), HostError> {
    let rexx = Rexx::open()?;
    let host = rexx.host::<Counter>()?;
    println!("ARexx port {}", host.name());
    let mut counter = Counter::default();
    if !host.run(&mut counter, |counter| counter.quit) {
        println!("Break");
    }
    Ok(())
}
