use crate::lib::{init_config, process_data, Config};

fn main() {
    let config = init_config();
    let results = process_data("hello world");
    println!("Config: {}", config.name);
    run_pipeline(results);
}

fn run_pipeline(data: Vec<String>) {
    for item in data {
        println!("Processing: {}", item);
    }
}

struct App {
    config: Config,
}

impl App {
    fn new() -> Self {
        App {
            config: init_config(),
        }
    }
}
