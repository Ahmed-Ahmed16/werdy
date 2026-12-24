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
            match werdy_bench::quran_log_sizes(scale.days) {
                Ok(sizes) => println!(
                    "{} Quran logs add {} bytes: records {}, checkpoint records {}, sync state {}",
                    sizes.logs,
                    sizes.total(),
                    sizes.records,
                    sizes.checkpoint_records,
                    sizes.engine
                ),
                Err(error) => {
                    eprintln!("bench failed: {}", error.0);
                    return std::process::ExitCode::FAILURE;
                }
            }
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("bench failed: {}", error.0);
            std::process::ExitCode::FAILURE
        }
    }
}
