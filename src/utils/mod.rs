pub mod paginator;
pub mod handlers;
pub mod db;

#[macro_export]
macro_rules! get_env {
    ($name:expr) => {
        std::env::var($name).unwrap_or_else(|_| {
            log::error!("Expected {} env", $name);
            std::process::exit(1);
        })
    };
}
