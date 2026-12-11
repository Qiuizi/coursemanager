use coursemanager_core::{scan_legacy, Store};
use std::{fs, fs::OpenOptions, path::PathBuf, process::ExitCode};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("Provide the old and new library paths. Close CourseManager first.".into());
    }
    let old = PathBuf::from(&args[0]);
    let dest = PathBuf::from(&args[1]);
    let plan = scan_legacy(&old)?;
    fs::create_dir_all(&dest)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dest.join("coursemanager.lock"))?;
    lock.try_lock()?;
    let mut store = Store::open(&dest)?;
    let linked = store.connect_legacy(plan)?;
    let courses: usize = linked.semesters.iter().map(|s| s.courses.len()).sum();
    println!(
        "Linked {} semesters, {courses} courses, {} files; skipped {} internal or link entries.",
        linked.semesters.len(),
        linked.files,
        linked.skipped
    );
    let reopened = Store::open(&dest)?.snapshot();
    if reopened
        .materials
        .iter()
        .filter(|m| m.legacy_location.is_some())
        .count()
        != linked.files
    {
        return Err("Reopened catalog did not match preview".into());
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Could not connect the workspace: {e}");
            ExitCode::FAILURE
        }
    }
}
