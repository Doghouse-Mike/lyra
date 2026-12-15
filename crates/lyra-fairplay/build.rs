fn main() {
    println!("cargo::rerun-if-changed=src/android/guard.c");
    cc::Build::new()
        .file("src/android/guard.c")
        .warnings(true)
        .extra_warnings(true)
        .compile("lyra_fairplay_guard");
}
