macro_rules! localized_format {
    ($en:literal, $id:literal $(, $arg:expr)* $(,)?) => {
        if crate::i18n::indonesian() {
            format!($id $(, $arg)*)
        } else {
            format!($en $(, $arg)*)
        }
    };
}

mod app;
mod core;
mod i18n;
mod system;
mod ui;
mod utils;

fn main() {
    app::run();
}
