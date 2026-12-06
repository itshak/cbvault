//! Keep the executable's stack budget consistent for native PGN export.
fn main() {
    // Windows/MSVC defaults to a much smaller executable stack than Linux.
    // Debug ARM64 PGN export has exceeded it in the public CI fixture.
    // This applies to the shipped executable, not only the test runner.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!("cargo:rustc-link-arg-bin=cbvault=/STACK:8388608");
    }
}
