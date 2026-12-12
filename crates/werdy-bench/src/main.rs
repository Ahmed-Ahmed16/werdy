//! Prints timings for a large made up history: `cargo run --release -p werdy-bench`.
//! Pass `--small` for a quick run.

fn main() -> std::process::ExitCode {
    let small = std::env::args().any(|arg| arg == "--small");
    let (scale, runs) = if small {
        (werdy_bench::Scale::SMALL, 3)
    } else {
        (werdy_bench::Scale::LARGE, 3)
    };
    match werdy_bench::run(scale, runs) {
        Ok(timings) => {
            println!("scale: {scale:?}, best of {runs} runs");
            for timing in timings {
                println!(
                    "{:<48} {:>12.3} ms",
                    timing.name,
                    timing.best.as_secs_f64() * 1000.0
                );
            }
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("bench failed: {}", error.0);
            std::process::ExitCode::FAILURE
        }
    }
}
