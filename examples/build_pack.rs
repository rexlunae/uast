//! Compiles open-license linguistic datasets (Open Multilingual Wordnet `.tab`,
//! UniMorph TSV, Universal Dependencies CoNLL-U, and concept TSV) into a
//! reusable JSON [`LanguagePack`] that `PackStore` and `translate` load
//! automatically.
//!
//! ```sh
//! cargo run --no-default-features --features natural-language --example build_pack -- \
//!     --lang ja \
//!     --name "Japanese Open Pack" \
//!     --license "MIT / CC-BY-SA-4.0" \
//!     --omw wn-data-jpn.tab \
//!     --unimorph jpn \
//!     --conllu ja_gsd-ud-train.conllu \
//!     --out ~/.local/share/translate/packs/ja.json
//! ```
//!
//! Dataset licenses travel with the compiled pack in [`PackMetadata::license`]:
//! check upstream licensing terms before redistributing generated packs.

use std::fs;
use std::path::PathBuf;

use uast_core::LanguageTag;
use uast_natural_language::{LanguagePack, PackMetadata};

fn usage() -> &'static str {
    "usage: build_pack --lang <TAG> --out <PATH> [--name <NAME>] [--version <VER>] \
     [--license <LICENSE>] [--source <SOURCE>] [--omw <TAB>]... [--unimorph <TSV>]... \
     [--conllu <CONLLU>]... [--concepts <TSV>]..."
}

fn next_value(
    args: &mut impl Iterator<Item = String>,
    flag: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    args.next()
        .ok_or_else(|| format!("missing value for {flag}\n{}", usage()).into())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut lang: Option<LanguageTag> = None;
    let mut out: Option<PathBuf> = None;
    let mut name: Option<String> = None;
    let mut version = "0.1.0".to_string();
    let mut license = "UNKNOWN".to_string();
    let mut source: Option<String> = None;
    let mut omw_files: Vec<PathBuf> = Vec::new();
    let mut unimorph_files: Vec<PathBuf> = Vec::new();
    let mut conllu_files: Vec<PathBuf> = Vec::new();
    let mut concept_files: Vec<PathBuf> = Vec::new();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--lang" => {
                lang = Some(next_value(&mut args, "--lang")?.parse()?);
            }
            "--out" | "-o" => {
                out = Some(PathBuf::from(next_value(&mut args, &arg)?));
            }
            "--name" => {
                name = Some(next_value(&mut args, "--name")?);
            }
            "--version" => {
                version = next_value(&mut args, "--version")?;
            }
            "--license" => {
                license = next_value(&mut args, "--license")?;
            }
            "--source" => {
                source = Some(next_value(&mut args, "--source")?);
            }
            "--omw" => {
                omw_files.push(PathBuf::from(next_value(&mut args, "--omw")?));
            }
            "--unimorph" => {
                unimorph_files.push(PathBuf::from(next_value(&mut args, "--unimorph")?));
            }
            "--conllu" => {
                conllu_files.push(PathBuf::from(next_value(&mut args, "--conllu")?));
            }
            "--concepts" => {
                concept_files.push(PathBuf::from(next_value(&mut args, "--concepts")?));
            }
            "--help" | "-h" => {
                println!("{}", usage());
                return Ok(());
            }
            other => {
                return Err(format!("unrecognized argument: {other}\n{}", usage()).into());
            }
        }
    }

    let language = lang.ok_or_else(|| format!("--lang is required\n{}", usage()))?;
    let output = out.ok_or_else(|| format!("--out is required\n{}", usage()))?;
    let pack_name = name.unwrap_or_else(|| format!("{language} language pack"));

    let mut pack = LanguagePack::new(PackMetadata {
        name: pack_name,
        language: language.clone(),
        version,
        license,
        source,
    });

    let mut omw_count = 0usize;
    for path in &omw_files {
        let content = fs::read_to_string(path)?;
        omw_count += pack.import_omw_tab(&content)?;
    }

    let mut unimorph_count = 0usize;
    for path in &unimorph_files {
        let content = fs::read_to_string(path)?;
        unimorph_count += pack.import_unimorph(&content)?;
    }

    let mut conllu_count = 0usize;
    for path in &conllu_files {
        let content = fs::read_to_string(path)?;
        conllu_count += pack.import_conllu(&content)?;
    }

    let mut concept_count = 0usize;
    for path in &concept_files {
        let content = fs::read_to_string(path)?;
        concept_count += pack.import_concept_tsv(&content)?;
    }

    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    pack.write_file(&output)?;
    println!(
        "{}: wrote {} lexemes for {} (omw={}, unimorph={}, conllu={}, concepts={})",
        output.display(),
        pack.catalog.lexicon.len(),
        language,
        omw_count,
        unimorph_count,
        conllu_count,
        concept_count
    );
    Ok(())
}
