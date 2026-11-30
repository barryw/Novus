//! Program under test for `launchprobe`.
//! From the Shell it echoes its arguments. From Workbench it writes a report.

use std::fmt::Display;
use std::{env, fs, process};

const REPORT: &str = "RAM:launch-report.txt";
const CLI_EXIT_CODE: i32 = 7;

fn value<T: Display, E: Display>(result: Result<T, E>) -> String {
    match result {
        Ok(value) => value.to_string(),
        Err(error) => format!("ERROR {error}"),
    }
}

fn main() {
    let arguments: Vec<String> = env::args().collect();
    if !amiga::started_from_workbench() {
        println!("{}", arguments[1..].join("|"));
        process::exit(CLI_EXIT_CODE);
    }

    let project = arguments.get(1).map_or("", String::as_str);
    let report = format!(
        "cwd={}\nexe={}\nbeside={}\nargs={}\nproject={}\nnote={}\n",
        value(env::current_dir().map(|path| path.display().to_string())),
        value(env::current_exe().map(|path| path.display().to_string())),
        value(fs::read_to_string("beside.txt")),
        arguments.len(),
        project,
        value(fs::read_to_string(project)),
    );
    let _ = fs::write(REPORT, report);
}
