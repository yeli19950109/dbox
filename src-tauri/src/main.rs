// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    use dbox_lib::providers::splash_m1::{run_update_helper, UPDATE_ARGUMENT};

    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some(UPDATE_ARGUMENT) {
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .and_then(|runtime| runtime.block_on(run_update_helper(&args.collect::<Vec<_>>())));
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    let _ = dbox_lib::environment::fix_gui_path();
    dbox_lib::run()
}
