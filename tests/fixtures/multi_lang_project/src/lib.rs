/// Core library for the multi-language project.

pub struct Config {
    pub name: String,
    pub debug: bool,
}

pub fn init_config() -> Config {
    Config {
        name: "graphify".to_string(),
        debug: false,
    }
}

pub fn process_data(input: &str) -> Vec<String> {
    input.split_whitespace().map(|s| s.to_string()).collect()
}

fn validate(input: &str) -> bool {
    !input.is_empty()
}
