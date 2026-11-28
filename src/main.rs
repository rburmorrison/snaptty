use std::process::ExitCode;

fn main() -> ExitCode {
    match snaptty::run() {
        Ok(exit_code) => exit_code,
        Err(error) => {
            eprintln!("Error: {error:#}");
            ExitCode::FAILURE
        }
    }
}
