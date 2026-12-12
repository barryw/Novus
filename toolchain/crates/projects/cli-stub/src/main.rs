#![forbid(unsafe_code)]

fn main() {
    println!("Hello from AmigaOS CLI");

    // Optional: std supplies Shell arguments and normal exit status.
    // for argument in std::env::args().skip(1) { println!("{argument}"); }
    // For recoverable errors, return Result<(), Box<dyn std::error::Error>>
    // from main and use `?` at each failing operation.
}
