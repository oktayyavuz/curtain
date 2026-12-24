fn main() {
    let ayar = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("src/ui/pencere.slint", ayar).expect("Arayüz derlenemedi");
}
