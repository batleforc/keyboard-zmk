//! Generates the ZMK Studio protobuf types with prost-build, using protox as a
//! pure-Rust protobuf compiler (no system `protoc` needed).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let files = [
        "proto/zmk/studio.proto",
        "proto/zmk/meta.proto",
        "proto/zmk/core.proto",
        "proto/zmk/behaviors.proto",
        "proto/zmk/keymap.proto",
    ];
    for f in &files {
        println!("cargo:rerun-if-changed={f}");
    }
    let fds = protox::compile(files, ["proto/zmk"])?;
    prost_build::Config::new().compile_fds(fds)?;
    Ok(())
}
