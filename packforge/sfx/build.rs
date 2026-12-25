#[path = "../build_icons.rs"]
mod build_icons;
fn main() {
    build_icons::compile("../");
}
