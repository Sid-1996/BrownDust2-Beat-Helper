mod analyze;
mod common;
mod detect_dxgi;
mod detect_gdi;
mod scene;

use std::env;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let rest: &[String] = if args.is_empty() { &[] } else { &args[1..] };
    match cmd {
        "scene" => scene::run(rest),
        "detect-dxgi" => detect_dxgi::run(rest),
        "detect-gdi" => detect_gdi::run(rest),
        "analyze" => analyze::run(rest),
        _ => {
            eprintln!("usage: bd2-poc scene|detect-dxgi|detect-gdi|analyze [args]");
            eprintln!("  scene <n_stimuli=40> <out.csv>");
            eprintln!("  detect-dxgi <seconds=45> <out.csv>");
            eprintln!("  detect-gdi <seconds=45> <out.csv>");
            eprintln!("  analyze <scene.csv> <detector.csv>");
        }
    }
}
