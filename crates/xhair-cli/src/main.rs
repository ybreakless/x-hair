//! Headless tooling for X-Hair: validation, rendering, share codes and the
//! community index build used by the GitHub Pages workflow.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use xhair_core::{
    presets, share_code, validate_json, validate_spec, CrosshairSpec, GameTag, BUILTIN_SCHEMA,
};
use xhair_render::{export_png, export_svg};

const USAGE: &str = "\
xhair-cli — headless X-Hair tooling

USAGE:
    xhair-cli <command> [arguments]

COMMANDS:
    list [--game <tag>]                 List built-in crosshairs
    show <id|file>                      Print a crosshair as pretty JSON
    validate [path ...]                 Validate crosshair JSON files
    render-png <id|file> <out.png>      Render a crosshair to PNG
    render-svg <id|file> <out.svg>      Render a crosshair to SVG
    build-index <dir> <out-dir>         Build the community catalog and previews
    encode <id|file>                    Print an XHAIR1 share code
    decode <code|file> <out.json>       Decode a share code to JSON
    submission <id|file>                Print a prefilled GitHub submission URL
    schema                              Print the community JSON Schema
    version                             Print the version

A crosshair argument may be a built-in id (e.g. valorant-tenz), a JSON file,
or an XHAIR1 share code.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(command) = args.first().map(String::as_str) else {
        println!("{USAGE}");
        return Ok(());
    };
    let rest = &args[1..];
    match command {
        "help" | "-h" | "--help" => {
            println!("{USAGE}");
            Ok(())
        }
        "version" | "-V" | "--version" => {
            println!("x-hair {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "schema" => {
            println!("{BUILTIN_SCHEMA}");
            Ok(())
        }
        "list" => cmd_list(rest),
        "show" => {
            let spec = load_spec(rest.first().ok_or("usage: show <id|file>")?)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "validate" => cmd_validate(rest),
        "render-png" => {
            let (source, out) = two_args(rest, "render-png <id|file> <out.png>")?;
            let spec = load_spec(source)?;
            export_png(&spec, out).map_err(|e| e.to_string())?;
            println!("wrote {out}");
            Ok(())
        }
        "render-svg" => {
            let (source, out) = two_args(rest, "render-svg <id|file> <out.svg>")?;
            let spec = load_spec(source)?;
            export_svg(&spec, out).map_err(|e| e.to_string())?;
            println!("wrote {out}");
            Ok(())
        }
        "build-index" => {
            let (dir, out) = two_args(rest, "build-index <dir> <out-dir>")?;
            cmd_build_index(Path::new(dir), Path::new(out))
        }
        "encode" => {
            let spec = load_spec(rest.first().ok_or("usage: encode <id|file>")?)?;
            println!("{}", share_code::encode(&spec).map_err(|e| e.to_string())?);
            Ok(())
        }
        "decode" => {
            let (source, out) = two_args(rest, "decode <code|file> <out.json>")?;
            let spec = load_share_code(source)?;
            let json = serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?;
            if let Some(parent) = Path::new(out).parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            fs::write(out, json).map_err(|e| e.to_string())?;
            println!("wrote {out}");
            Ok(())
        }
        "submission" => {
            let spec = load_spec(rest.first().ok_or("usage: submission <id|file>")?)?;
            println!(
                "{}",
                xhair_community::submission_url(&spec).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        other => Err(format!("unknown command {other:?}\n\n{USAGE}")),
    }
}

fn two_args<'a>(args: &'a [String], usage: &str) -> Result<(&'a str, &'a str), String> {
    match args {
        [first, second, ..] => Ok((first, second)),
        _ => Err(format!("usage: {usage}")),
    }
}

fn cmd_list(args: &[String]) -> Result<(), String> {
    let mut filter: Option<GameTag> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--game" => {
                let value = args.get(index + 1).ok_or("--game needs a value")?;
                filter = Some(parse_game(value)?);
                index += 2;
            }
            other => return Err(format!("unknown list option {other:?}")),
        }
    }
    let mut all = presets::all_presets();
    all.sort_by(|a, b| {
        a.game
            .slug()
            .cmp(b.game.slug())
            .then_with(|| a.name.cmp(&b.name))
    });
    let mut current = "";
    for spec in all {
        if let Some(filter) = filter {
            if spec.game != filter {
                continue;
            }
        }
        if spec.game.slug() != current {
            current = spec.game.slug();
            println!("\n{}", spec.game.label());
        }
        println!("  {:<32} {}", spec.id, spec.name);
    }
    println!();
    Ok(())
}

fn parse_game(value: &str) -> Result<GameTag, String> {
    GameTag::ALL
        .into_iter()
        .find(|game| {
            game.slug().eq_ignore_ascii_case(value) || game.label().eq_ignore_ascii_case(value)
        })
        .ok_or_else(|| format!("unknown game {value:?}"))
}

fn cmd_validate(args: &[String]) -> Result<(), String> {
    let mut files = Vec::new();
    if args.is_empty() {
        let default = Path::new("community/crosshairs");
        if default.is_dir() {
            collect_json(default, &mut files)?;
        } else {
            let mut failures = 0usize;
            for spec in presets::all_presets() {
                if let Err(errors) = validate_spec(&spec) {
                    eprintln!("{}: {}", spec.id, errors);
                    failures += 1;
                }
            }
            if failures > 0 {
                return Err(format!("{failures} built-in preset(s) failed validation"));
            }
            println!(
                "{} built-in presets are valid",
                presets::all_presets().len()
            );
            return Ok(());
        }
    } else {
        for arg in args {
            let path = Path::new(arg);
            if path.is_dir() {
                collect_json(path, &mut files)?;
            } else {
                files.push(path.to_path_buf());
            }
        }
    }

    let mut failures = 0usize;
    for file in &files {
        match validate_file(file) {
            Ok(spec) => println!("ok    {} ({})", file.display(), spec.id),
            Err(error) => {
                failures += 1;
                eprintln!("FAIL  {}\n{error}", file.display());
            }
        }
    }
    println!("\n{} file(s) checked, {failures} failure(s)", files.len());
    if failures == 0 {
        Ok(())
    } else {
        Err(format!("{failures} file(s) failed validation"))
    }
}

fn validate_file(path: &Path) -> Result<CrosshairSpec, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    validate_json(BUILTIN_SCHEMA, &value).map_err(|errors| errors.to_string())?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}

fn collect_json(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut children: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    children.sort();
    for child in children {
        if child.is_dir() {
            collect_json(&child, out)?;
        } else if child.extension().is_some_and(|ext| ext == "json") {
            out.push(child);
        }
    }
    Ok(())
}

fn cmd_build_index(dir: &Path, out: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    collect_json(dir, &mut files)?;
    if files.is_empty() {
        return Err(format!(
            "no crosshair JSON files found in {}",
            dir.display()
        ));
    }

    let mut entries = Vec::with_capacity(files.len());
    let mut seen = std::collections::BTreeSet::new();
    for file in &files {
        let spec = validate_file(file)?;
        if !seen.insert(spec.id.clone()) {
            return Err(format!("duplicate crosshair id: {}", spec.id));
        }
        let preview = format!("previews/{}/{}.png", spec.game.slug(), spec.id);
        let preview_path = out.join(&preview);
        if let Some(parent) = preview_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        export_png(&spec, &preview_path).map_err(|e| e.to_string())?;
        let spec_path = out
            .join("crosshairs")
            .join(spec.game.slug())
            .join(format!("{}.json", spec.id));
        if let Some(parent) = spec_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(
            &spec_path,
            serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        entries.push(
            xhair_community::CatalogEntry::from_spec(&spec, Some(preview))
                .map_err(|e| e.to_string())?,
        );
    }
    entries.sort_by(|a, b| {
        a.game
            .slug()
            .cmp(b.game.slug())
            .then_with(|| a.id.cmp(&b.id))
    });
    let catalog = xhair_community::Catalog {
        schema_version: xhair_community::INDEX_SCHEMA_VERSION,
        generated_at: now_rfc3339(),
        entries,
    };
    catalog.validate().map_err(|e| e.to_string())?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    fs::write(
        out.join("index.json"),
        serde_json::to_vec_pretty(&catalog).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!(
        "indexed {} crosshair(s) into {}",
        catalog.entries.len(),
        out.join("index.json").display()
    );
    Ok(())
}

fn load_spec(source: &str) -> Result<CrosshairSpec, String> {
    if source.starts_with(share_code::PREFIX) {
        return load_share_code(source);
    }
    let path = Path::new(source);
    if source.ends_with(".json") || path.exists() {
        let text = fs::read_to_string(path).map_err(|e| format!("{source}: {e}"))?;
        let value: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("{source}: {e}"))?;
        if let Err(errors) = validate_json(BUILTIN_SCHEMA, &value) {
            return Err(format!("{source} failed schema validation:\n{errors}"));
        }
        return serde_json::from_value(value).map_err(|e| format!("{source}: {e}"));
    }
    presets::by_id(source).ok_or_else(|| {
        format!("{source} is not a built-in id, a JSON file or an XHAIR1 share code")
    })
}

fn load_share_code(source: &str) -> Result<CrosshairSpec, String> {
    let code = if source.starts_with(share_code::PREFIX) {
        source.to_string()
    } else {
        fs::read_to_string(source)
            .map_err(|e| format!("{source}: {e}"))?
            .trim()
            .to_string()
    };
    let spec = share_code::decode(&code).map_err(|e| e.to_string())?;
    validate_spec(&spec).map_err(|errors| errors.to_string())?;
    Ok(spec)
}

fn now_rfc3339() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let time = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3600,
        (time % 3600) / 60,
        time % 60
    )
}

// Howard Hinnant's days-to-civil algorithm.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_converted() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_000), (2022, 1, 8));
    }
}
