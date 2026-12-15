// `sqlx::migrate!` reads the migrations at build time: rebuild when one is added.
fn main() {
    println!("cargo::rerun-if-changed=migrations");
}
