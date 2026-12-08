#![forbid(unsafe_code)]

use amiga::arexx::prelude::*;
use amiga::arexx::{Commands, dispatch};
use amiga::handler::prelude::*;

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

    fn get(&self) -> String {
        self.value.to_string()
    }

    fn greet(&self, name: Option<&str>, loud: bool) -> String {
        let text = format!("hello {}", name.unwrap_or("world"));
        if loud { text.to_uppercase() } else { text }
    }

    fn sum(&self, numbers: Vec<String>) -> Result<i32, RexxError> {
        numbers.iter().map(|text| text.parse::<i32>().map_err(|_| RexxError::warn(1))).sum()
    }

    #[arexx(name = "ECHO", template = "TEXT/A/F")]
    fn echo_text(&self, text: &str) -> String {
        text.into()
    }

    fn reset(&mut self) {
        self.value = 0;
    }
}

#[test]
fn arexx_host_dispatches_commands() {
    let mut counter = Counter::default();
    assert_eq!(Counter::PORT, "COUNTER");
    assert_eq!(dispatch(&mut counter, "ADD 5"), Ok(Some("5".into())));
    assert_eq!(dispatch(&mut counter, "add amount=-2"), Ok(Some("3".into())));
    assert_eq!(dispatch(&mut counter, "GET"), Ok(Some("3".into())));
    assert_eq!(dispatch(&mut counter, "GREET"), Ok(Some("hello world".into())));
    assert_eq!(dispatch(&mut counter, "greet amiga LOUD"), Ok(Some("HELLO AMIGA".into())));
    assert_eq!(dispatch(&mut counter, "SUM 1 2 3"), Ok(Some("6".into())));
    assert_eq!(dispatch(&mut counter, "SUM 1 x"), Err(RexxError::warn(1)));
    assert_eq!(dispatch(&mut counter, "ECHO  two  words "), Ok(Some("two  words".into())));
    assert_eq!(dispatch(&mut counter, "RESET"), Ok(None));
    assert_eq!(counter.value, 0);
    assert_eq!(dispatch(&mut counter, "ADD"), Err(RexxError::error(116)));
    assert_eq!(dispatch(&mut counter, "ADD x"), Err(RexxError::error(115)));
    assert_eq!(dispatch(&mut counter, "GET 1"), Err(RexxError::error(118)));
    assert_eq!(dispatch(&mut counter, "JUMP"), Err(RexxError::error(amiga::arexx::ERROR_ACTION_NOT_KNOWN)));
}

struct Hello;

#[amiga_handler(device = "HELLO", volume = "Hello", startup = "greeting")]
impl FileSystem for Hello {
    type File = ();

    fn start(_startup: &str) -> Result<Self, Error> {
        Ok(Hello)
    }

    fn examine(&mut self, _path: &str) -> Result<Entry, Error> {
        Err(Error::OBJECT_NOT_FOUND)
    }

    fn list(&mut self, _path: &str) -> Result<Vec<Entry>, Error> {
        Ok(Vec::new())
    }

    fn open(&mut self, _path: &str, _mode: OpenMode) -> Result<(), Error> {
        Err(Error::OBJECT_NOT_FOUND)
    }

    fn read(&mut self, _file: &mut (), _offset: u32, _buffer: &mut [u8]) -> Result<usize, Error> {
        Ok(0)
    }
}

#[test]
fn amiga_handler_embeds_its_mount_file() {
    let manifest = __NOVUS_HANDLER_MOUNT;
    let fields: Vec<&str> = manifest.split('\0').collect();
    assert_eq!(&fields[..3], ["NOVUS_HANDLER_V1", "HELLO", "amiga"]);
    assert!(fields[3].contains("Handler   = L:amiga\n"));
    assert!(fields[3].contains("GlobVec   = -1\n"));
    assert!(fields[3].contains("Startup   = \"greeting\"\n"));
    assert!(Hello::start("").is_ok());
}
