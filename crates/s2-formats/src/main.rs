use s2_formats::{MAX_BLOCK_BYTES, inspect};
use std::{fs::File, io::Read, path::PathBuf, process::ExitCode};
fn run(path: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let mut data = Vec::new();
    File::open(&path)?
        .take(MAX_BLOCK_BYTES as u64 + 1)
        .read_to_end(&mut data)?;
    let text = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"));
    println!("{}", inspect(&data, text)?.0);
    Ok(())
}
fn main() -> ExitCode {
    let mut paths = std::env::args_os().skip(1).peekable();
    if paths.peek().is_none() {
        eprintln!("s2-inspect DATEI [DATEI …] (LBM, BBM, TXT)");
        return ExitCode::FAILURE;
    }
    let mut status = ExitCode::SUCCESS;
    for (i, path) in paths.enumerate() {
        if let Err(e) = run(path.into()) {
            eprintln!("Datei {}: {e}", i + 1);
            status = ExitCode::FAILURE;
        }
    }
    status
}
