use std::path::{Path, PathBuf};
use std::{env, process};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=AMIGA_NDK");
    println!("cargo:rerun-if-env-changed=LIBCLANG_PATH");

    let Some(ndk) = env::var_os("AMIGA_NDK").map(PathBuf::from) else {
        fail("AMIGA_NDK is not set");
    };
    for directory in ["SFD", "FD", "Include_H", "SANA+RoadshowTCP-IP/include"] {
        println!("cargo:rerun-if-changed={}", ndk.join(directory).display());
    }

    println!("cargo:rerun-if-changed=../../tools/ndkgen/include/bsdsocket_lib.sfd");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    let curated = Path::new(&env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets CARGO_MANIFEST_DIR")).join("src/curated");
    println!("cargo:rerun-if-changed={}", curated.display());
    println!("cargo:rerun-if-changed={}", Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/ndkgen/include/devices/netdev.h").display());
    match ndkgen::generate(Path::new(&ndk), &out, &curated) {
        Ok(summary) => {
            for library in ["amiga", "debug", "ddebug"] {
                println!("cargo:rustc-link-lib=dylib={library}");
            }
            println!("cargo:warning=amiga-sys generated from {}: {summary}", ndk.display());
        }
        Err(error) => fail(&error.to_string()),
    }
}

fn fail(reason: &str) -> ! {
    eprintln!("error: cannot generate amiga-sys: {reason}");
    eprintln!("The Amiga NDK is not distributed with this project.");
    eprintln!("Point AMIGA_NDK at your NDK directory, the one containing SFD, FD, and Include_H:");
    eprintln!("    export AMIGA_NDK=/path/to/NDK3.2");
    process::exit(1);
}
