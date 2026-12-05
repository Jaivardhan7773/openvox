fn main() {
    println!("cargo::rerun-if-changed=cpp/stretch_bridge.cpp");
    println!("cargo::rerun-if-changed=cpp/signalsmith-stretch/signalsmith-stretch.h");

    cc::Build::new()
        .file("cpp/stretch_bridge.cpp")
        .include("cpp")
        .cpp(true)
        .std("c++14")
        .compile("openvox_stretch");

    tauri_build::build()
}
