//! Run the same scope check on a hosted runner with only its installed rustc.

#[path = "../src/ci_scope.rs"]
mod ci_scope;

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [base] => ci_scope::run(base, None),
        [base, head] => ci_scope::run(base, Some(head)),
        _ => Err("expected a base and optional PR head".into()),
    }
}
