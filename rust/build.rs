fn main() {
    // fluent-light: the window design is light-themed, so pin the light
    // variant — plain "fluent" follows the system scheme and renders white
    // widget foregrounds on a dark-mode machine.
    std::env::set_var("SLINT_STYLE", "fluent-light");
    slint_build::compile("ui/app.slint").unwrap();
}
