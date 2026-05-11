fn main() {
    match gatherers2::app::new_app() {
        Ok(mut app) => {
            let _ = app.run();
        }
        Err(error) => {
            eprintln!(
                "failed to bootstrap Gatherers 2: {}",
                gatherers2::app::format_startup_failure(&error)
            );
            std::process::exit(1);
        }
    }
}
