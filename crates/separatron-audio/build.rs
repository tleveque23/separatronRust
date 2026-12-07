//! Builds Signalsmith Stretch (C++ headers in vendor/) behind the small C interface in csrc/stretch.cpp.

fn main() {
    println!("cargo::rerun-if-changed=csrc/stretch.cpp");
    println!("cargo::rerun-if-changed=vendor");
    let mut build = cc::Build::new();
    build.cpp(true).file("csrc/stretch.cpp").include("vendor").warnings(false);
    if build.get_compiler().is_like_msvc() {
        build.flag("/std:c++14").flag("/EHsc");
    } else {
        build.flag("-std=c++14");
    }
    build.compile("separatron_stretch");
}
