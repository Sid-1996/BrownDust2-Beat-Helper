fn main() {
    // Rebuild when the Slint style is overridden from the environment, and when
    // anything under ui/ changes (app.slint or the images it embeds).
    println!("cargo:rerun-if-env-changed=SLINT_STYLE");
    println!("cargo:rerun-if-changed=ui");

    // fluent-light: the window design is light-themed, so pin the light
    // variant — plain "fluent" follows the system scheme and renders white
    // widget foregrounds on a dark-mode machine. An explicit SLINT_STYLE in
    // the environment wins, so the pin can be overridden while debugging.
    if std::env::var_os("SLINT_STYLE").is_none() {
        std::env::set_var("SLINT_STYLE", "fluent-light");
    }
    slint_build::compile("ui/app.slint").unwrap();
}
