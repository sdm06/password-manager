#[cfg(unix)]
fn main() -> anyhow::Result<()> {
    pm::agent::run_cli()
}

#[cfg(not(unix))]
fn main() {
    eprintln!("pm-agent is only available on Unix systems");
    std::process::exit(1);
}
