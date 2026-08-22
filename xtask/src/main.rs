use clap::{CommandFactory, Parser};
use flate2::read::GzDecoder;
use glob::glob;
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};
use tar::Archive;

mod color {
    pub const RESET: &str = "\x1b[0m";
    pub const BOLD: &str = "\x1b[1m";
    pub const DIM: &str = "\x1b[2m";
    pub const GREEN: &str = "\x1b[32m";
    pub const YELLOW: &str = "\x1b[33m";
    pub const CYAN: &str = "\x1b[36m";
}
use color::*;

#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    /// If the user wants to update the Tree-sitter engine
    #[arg(long)]
    engine: bool,
    /// If the user wants to update the parser/scanner for a specific language(s)
    #[clap(short, long, value_delimiter = ' ', num_args = 1..)]
    lang: Option<Vec<String>>,
}

/// Constants
const TREE_SITTER_VERSION: &str = "0.26.12";

fn tree_sitter_url() -> String {
    format!(
        "https://github.com/tree-sitter/tree-sitter/archive/refs/tags/v{}.tar.gz",
        TREE_SITTER_VERSION
    )
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let mut cmd = Cli::command();

    // When no flag is provided
    // This is not a desirable case. We need atleast the --engine or --lang flag
    if !cli.engine && cli.lang.is_none() {
        cmd.print_help().unwrap();
        std::process::exit(1);
    }

    if cli.engine {
        run_sitter_updater()?;
    }

    if cli.lang.is_some() {
        let lang_names = cli.lang.unwrap();
        if lang_names.len() == 0 {
            println!("{YELLOW}{BOLD}⚠ no language provided{RESET}")
        } else {
            println!("{CYAN}{BOLD}→ languages:{RESET} {}", lang_names.join(", "));
        }
    }

    Ok(())
}

fn run_sitter_updater() -> anyhow::Result<()> {
    // get the current working dir
    let current_dir = env::current_dir()?;
    
    
    // construct the directory path for the downloaded treesitter files
    let tree_sitter_dir = format!("tree-sitter-{}", TREE_SITTER_VERSION);
    let vendor_dir = current_dir.join("vendor").join(&tree_sitter_dir);
    let parent_path: PathBuf = [
        current_dir.as_path(),
        "tmpts".as_ref(),
        tree_sitter_dir.as_ref(),
    ]
    .iter()
    .collect();

    // download and extract the treesitter source code
    println!(
        "{CYAN}{BOLD}→ downloading tree-sitter v{}{RESET}",
        TREE_SITTER_VERSION
    );
    download_and_extract_sitter(tree_sitter_url())?;

    let sitter_path: PathBuf = [
        parent_path.as_path(),
        "lib".as_ref(),
        "include".as_ref(),
        "tree_sitter".as_ref(),
    ]
    .iter()
    .collect();

    let src_path: PathBuf = [parent_path.as_path(), "lib".as_ref(), "src".as_ref()]
        .iter()
        .collect();

    let unicode_path: PathBuf = [
        parent_path.as_path(),
        "lib".as_ref(),
        "src".as_ref(),
        "unicode".as_ref(),
    ]
    .iter()
    .collect();

    let tmpts_path: PathBuf = current_dir.join(Path::new("tmpts"));

    copy_files(sitter_path, tmpts_path.clone(), "*.h".to_string())?;
    copy_files(src_path.clone(), tmpts_path.clone(), "*.c".to_string())?;
    copy_files(src_path, tmpts_path.clone(), "*.h".to_string())?;
    copy_files(unicode_path, tmpts_path, "*.h".to_string())?;

    fs::remove_dir_all(parent_path)?;

    modify_include_paths(current_dir.join("tmpts"))?;
    cleanup(current_dir.join("tmpts"))?;

    println!("{CYAN}{BOLD}→ syncing vendored files{RESET}");
    validate_files(current_dir.join("tmpts"), vendor_dir)?;

    fs::remove_dir_all(current_dir.join("tmpts"))?;

    println!("{GREEN}{BOLD}✓ Done.{RESET}");

    Ok(())
}

fn validate_files(src_dir: PathBuf, dst_dir: PathBuf) -> anyhow::Result<()> {
    for entry in walkdir::WalkDir::new(&src_dir) {
        let val = entry?;
        let path = val.path();
        if val.file_type().is_dir() {
            continue;
        }
        let rel_path = path.strip_prefix(&src_dir)?;
        let dst_filepath = dst_dir.join(rel_path);

        // check if file exists in destination
        let filename = dst_filepath
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default();

        let padded_name = format!("{:<39}", filename);
        if dst_filepath.exists() {
            println!("  {DIM}{padded_name}{RESET} {YELLOW}[replaced]{RESET}");
        } else {
            println!("  {padded_name} {GREEN}{BOLD}[new file]{RESET}");
        }

        if let Some(parent) = dst_filepath.parent() {
            fs::create_dir_all(parent)?;
        }

        // copy file to destination
        fs::copy(path, &dst_filepath)?;

    }
    Ok(())
}

fn download_and_extract_sitter(url: String) -> anyhow::Result<()> {
    let resp = reqwest::blocking::get(url)?;
    // create gzip reader
    let mut gzr = GzDecoder::new(resp);
    let mut decompressed = Vec::new();
    // read gzip file
    gzr.read_to_end(&mut decompressed)?;
    // create tar archive reader
    let mut tr = Archive::new(decompressed.as_slice());

    let src_prefix = format!("tree-sitter-{}/lib/src", TREE_SITTER_VERSION);
    let include_prefix = format!("tree-sitter-{}/lib/include", TREE_SITTER_VERSION);

    for entry in tr.entries()? {
        let mut header = entry?;
        let header_path = header.path()?;
        let name = header_path.to_str().unwrap();

        if !name.starts_with(&src_prefix) && !name.starts_with(&include_prefix) {
            continue;
        }

        // keep the "tree-sitter-<version>/" prefix so the extracted layout
        // matches what run_sitter_updater expects under "tmpts/"
        let target = Path::new("tmpts").join(name);

        if header.header().entry_type().is_dir() {
            fs::create_dir_all(&target)?;
        } else if header.header().entry_type().is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(&parent)?;
            }
            header.unpack(&target)?;
        }
    }

    Ok(())
}

fn copy_files(src_dir: PathBuf, dst_dir: PathBuf, pattern: String) -> anyhow::Result<()> {
    fs::create_dir_all(&dst_dir)?;

    let full_pattern = src_dir.join(&pattern);
    let full_pattern = full_pattern
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("pattern path is not valid UTF-8"))?;

    for entry in glob(full_pattern)? {
        let path = entry?;
        if !path.is_file() {
            continue;
        }
        let file_name = path
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("matched path has no file name: {}", path.display()))?;
        fs::copy(&path, dst_dir.join(file_name))?;
    }

    Ok(())
}

fn modify_include_paths(path: PathBuf) -> anyhow::Result<()> {
    for entry in walkdir::WalkDir::new(path) {
        let val = entry?;
        if val.file_type().is_dir() {
            continue;
        }
        if val.path().extension().unwrap() != "h" && val.path().extension().unwrap() != "c" {
            continue;
        }

        let contents = fs::read_to_string(val.path())?;
        let modified_contents = contents.replace("tree_sitter/", "\"\"");
        let modified_contents = modified_contents.replace("unicode/", "\"\"");
        fs::write(val.path(), modified_contents)?;
    }
    Ok(())
}

fn cleanup(path: PathBuf) -> anyhow::Result<()> {
    for entry in walkdir::WalkDir::new(path) {
        let val = entry?;
        if val.path().is_dir() {
            continue;
        }
        if (val.path().extension().unwrap() != "h" && val.path().extension().unwrap() != "c")
            || val.path().file_name().unwrap() == "lib.c"
        {
            fs::remove_file(val.path())?;
        }
    }
    Ok(())
}
