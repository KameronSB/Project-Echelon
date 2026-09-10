fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=ECH_APP_PDB");

    // The full Bevy app can exceed MSVC's PDB limits (LNK1140/LNK1318).
    // Scope the workaround to this binary, without rebuilding dependencies or
    // changing debug assertions. Opt in explicitly when symbolic debugging is
    // needed on a toolchain that can successfully produce the complete PDB.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && std::env::var("ECH_APP_PDB").as_deref() != Ok("1")
    {
        println!("cargo::rustc-link-arg-bin=ech_app=/DEBUG:NONE");
    }
}
