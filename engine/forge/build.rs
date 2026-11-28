//! Compile les accélérateurs C++ (option `natif`, active par défaut).

fn main() {
    println!("cargo:rerun-if-changed=natif/forge_natif.cpp");
    #[cfg(feature = "natif")]
    cc::Build::new()
        .cpp(true)
        .file("natif/forge_natif.cpp")
        .flag_if_supported("-std=c++17")
        .flag_if_supported("/std:c++17")
        .flag_if_supported("-O3")
        .warnings(true)
        .compile("forge_natif");
}
