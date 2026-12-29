//! Exercise managed preprocessing and import resolution before code generation.
use mikasa_syntax::{comptime, config, program};
use std::{env, fs, path::Path};

#[path = "PREP_PATH"]
mod prep;

fn check(path: &Path) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let target = config::ConfigTarget::new("windows", "x86_64", "windows", "native");
    let filtered = config::filter_source(&raw, target).map_err(|e| e.to_string())?;
    let lowered = comptime::lower_source(&filtered).map_err(|e| e.to_string())?;
    let dir = path.parent().unwrap();
    let src = prep::prepare(&lowered, dir)?;
    let p = program::parse_managed_program(&src);
    if let Some(e) = p.errors.first() {
        let line = src.get(..e.span.start as usize).map_or(0, |s| s.lines().count());
        return Err(format!("prepared line {line}: {}", e.message));
    }
    for item in p.items {
        if let program::Item::Import { path, .. } = item {
            if !program::MANAGED_LIBRARIES.contains(&path.as_str())
                && !dir.join(path.trim_matches('"')).is_file()
            {
                return Err(format!("unresolved import {path}"));
            }
        }
    }
    Ok(())
}

fn main() {
    let mut failed = false;
    for file in env::args_os().skip(1) {
        let path = Path::new(&file);
        match check(path) {
            Ok(()) => println!("{}: ok", path.display()),
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                failed = true;
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
