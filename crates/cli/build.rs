//! Passes the Rust target to the crate. It names the release archive that
//! `pickcheck update` downloads.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=TALANTON_RELEASE");
    println!("cargo:rerun-if-env-changed=PICKCHECK_RELEASE");
    let target = std::env::var("TARGET").expect("cargo sets TARGET for build scripts");
    println!("cargo:rustc-env=PICKCHECK_TARGET={target}");
}
