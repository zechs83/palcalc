//! Compiles the .slint screens with Slint's dark Fluent style.

fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/main.slint", config).expect("the .slint files compile");
}
