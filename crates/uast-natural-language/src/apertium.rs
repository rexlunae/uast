//! Adapter for locally installed Apertium rule-based language pairs.
//!
//! Apertium is an external runtime: its executable and language-pair data
//! must be installed separately. The adapter discovers installed modes with
//! `apertium -l` and invokes the selected mode without a shell.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::io::Write as _;
use std::process::{Command, Stdio};

use isolang::Language as IsoLanguage;

use uast_core::{LanguageError, LanguageTag};

/// Apertium with the language-pair modes installed on this machine.
#[derive(Debug, Clone)]
pub struct Apertium {
    program: OsString,
    modes: BTreeSet<String>,
}

impl Apertium {
    /// Discovers the `apertium` executable on `PATH` and its installed modes.
    pub fn discover() -> Result<Self, LanguageError> {
        Self::with_program("apertium")
    }

    /// Discovers installed modes using `program` instead of `apertium`.
    ///
    /// This is useful when Apertium is installed outside `PATH`.
    pub fn with_program(program: impl AsRef<OsStr>) -> Result<Self, LanguageError> {
        let program = program.as_ref().to_os_string();
        let output = Command::new(&program)
            .arg("-l")
            .output()
            .map_err(|error| engine_error(program.to_string_lossy(), error))?;
        if !output.status.success() {
            return Err(engine_error(
                program.to_string_lossy(),
                format!(
                    "{} ({})",
                    String::from_utf8_lossy(&output.stderr).trim(),
                    output.status
                ),
            ));
        }
        let listing = String::from_utf8(output.stdout)
            .map_err(|error| engine_error(program.to_string_lossy(), error))?;
        let modes: BTreeSet<_> = listing.split_whitespace().filter_map(valid_mode).collect();
        if modes.is_empty() {
            return Err(engine_error(
                program.to_string_lossy(),
                "no installed language-pair modes were listed",
            ));
        }
        Ok(Self { program, modes })
    }

    /// Whether an installed Apertium mode translates `from` to `into`.
    pub fn supports(&self, from: &LanguageTag, into: &LanguageTag) -> bool {
        self.mode(from, into).is_some()
    }

    /// Translates `text` when a matching installed pair exists.
    ///
    /// `Ok(None)` means no installed mode covers this direction. A process
    /// failure is returned as an error rather than treated as unchanged text.
    pub fn translate(
        &self,
        text: &str,
        from: &LanguageTag,
        into: &LanguageTag,
    ) -> Result<Option<String>, LanguageError> {
        let Some(mode) = self.mode(from, into) else {
            return Ok(None);
        };
        let mut child = Command::new(&self.program)
            .arg("-u")
            .arg(mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| engine_error(mode, error))?;
        let mut input = text.as_bytes().to_vec();
        let appended_linefeed = !text.ends_with('\n');
        if appended_linefeed {
            input.push(b'\n');
        }
        let mut stdin = child.stdin.take().expect("stdin was configured as a pipe");
        // Drain output while feeding input: either pipe may exceed its OS buffer.
        let (output, written) = std::thread::scope(|scope| {
            let writer = scope.spawn(move || stdin.write_all(&input));
            let output = child.wait_with_output();
            (output, writer.join())
        });
        let output = output.map_err(|error| engine_error(mode, error))?;
        if !output.status.success() {
            return Err(engine_error(
                mode,
                format!(
                    "{} ({})",
                    String::from_utf8_lossy(&output.stderr).trim(),
                    output.status
                ),
            ));
        }
        written
            .map_err(|_| engine_error(mode, "input writer panicked"))?
            .map_err(|error| engine_error(mode, error))?;
        let mut translated =
            String::from_utf8(output.stdout).map_err(|error| engine_error(mode, error))?;
        if appended_linefeed {
            translated = translated
                .strip_suffix("\r\n")
                .or_else(|| translated.strip_suffix('\n'))
                .unwrap_or(&translated)
                .to_string();
        }
        Ok(Some(translated))
    }

    fn mode(&self, from: &LanguageTag, into: &LanguageTag) -> Option<&str> {
        let from = aliases(from);
        let into = aliases(into);
        self.modes
            .iter()
            .filter_map(|mode| {
                let (source, target) = mode.split_once('-')?;
                let source_rank = from.iter().find(|(alias, _)| alias == source)?.1;
                let target_rank = into.iter().find(|(alias, _)| alias == target)?.1;
                Some((
                    (source_rank + target_rank, source_rank, target_rank),
                    mode.as_str(),
                ))
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, mode)| mode)
    }
}

fn valid_mode(line: &str) -> Option<String> {
    let mode = line.trim();
    let (source, target) = mode.split_once('-')?;
    if source.is_empty()
        || target.is_empty()
        || target.contains('-')
        || !source.split('_').all(valid_code)
        || !target.split('_').all(valid_code)
    {
        return None;
    }
    Some(mode.to_string())
}

fn engine_error(what: impl std::fmt::Display, reason: impl std::fmt::Display) -> LanguageError {
    LanguageError::new(format!("{what}: {reason}"))
}

fn valid_code(code: &str) -> bool {
    !code.is_empty() && code.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn aliases(language: &LanguageTag) -> Vec<(String, usize)> {
    let code = language
        .as_str()
        .split('-')
        .next()
        .unwrap_or(language.as_str())
        .to_lowercase();
    let mut aliases = vec![code.clone()];
    if let Some(iso) = IsoLanguage::from_639_1(&code) {
        aliases.push(iso.to_639_3().to_string());
    }
    if let Some(iso) = IsoLanguage::from_639_3(&code)
        && let Some(two_letter) = iso.to_639_1()
    {
        aliases.push(two_letter.to_string());
    }
    let mut ranked = Vec::new();
    if let Some(region) = language.region() {
        ranked.extend(
            aliases
                .iter()
                .map(|alias| (format!("{alias}_{}", region.to_uppercase()), 0)),
        );
    }
    let fallback_rank = usize::from(language.region().is_some());
    ranked.extend(aliases.into_iter().map(|alias| (alias, fallback_rank)));
    ranked
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::Apertium;

    fn fake_apertium(script: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let program = directory.path().join("apertium");
        std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).expect("write script");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
            .expect("make executable");
        (directory, program)
    }

    #[test]
    fn discovers_installed_iso_639_3_modes() {
        let (_directory, program) =
            fake_apertium("test \"$1\" = -l && printf 'rus-eng eng-spa\\n'");
        let engine = Apertium::with_program(program).expect("a mode list");
        let russian: uast_core::LanguageTag = "ru".parse().expect("Russian");
        let english: uast_core::LanguageTag = "en".parse().expect("English");
        let spanish: uast_core::LanguageTag = "es".parse().expect("Spanish");
        assert!(engine.supports(&russian, &english));
        assert!(engine.supports(&english, &spanish));
    }

    #[test]
    fn runs_the_selected_mode_and_removes_only_the_added_linefeed() {
        let (_directory, program) = fake_apertium(
            "if [ \"$1\" = -l ]; then printf 'rus-eng\\n'; else cat >/dev/null; printf 'Translated\\n'; fi",
        );
        let engine = Apertium::with_program(program).expect("a mode list");
        let russian: uast_core::LanguageTag = "ru".parse().expect("Russian");
        let english: uast_core::LanguageTag = "en".parse().expect("English");
        assert_eq!(
            engine
                .translate("Текст.", &russian, &english)
                .expect("translation"),
            Some("Translated".to_string())
        );
    }

    #[test]
    fn does_not_infer_a_reverse_or_missing_pair() {
        let (_directory, program) = fake_apertium("test \"$1\" = -l && printf 'rus-eng\\n'");
        let engine = Apertium::with_program(program).expect("a mode list");
        let russian: uast_core::LanguageTag = "ru".parse().expect("Russian");
        let spanish: uast_core::LanguageTag = "es".parse().expect("Spanish");
        assert_eq!(
            engine
                .translate("Текст.", &russian, &spanish)
                .expect("an unsupported pair is not an engine failure"),
            None
        );
    }

    #[test]
    fn streams_large_inputs_while_draining_engine_output() {
        let (_directory, program) =
            fake_apertium("if [ \"$1\" = -l ]; then printf 'eng-spa\\n'; else cat; fi");
        let engine = Apertium::with_program(program).expect("a mode list");
        let text = "a".repeat(256 * 1024);
        assert_eq!(
            engine
                .translate(&text, &"en".parse().unwrap(), &"es".parse().unwrap())
                .unwrap(),
            Some(text),
        );
    }

    #[test]
    fn reports_engine_exit_failures() {
        let (_directory, program) = fake_apertium(
            "if [ \"$1\" = -l ]; then printf 'eng-spa\\n'; else cat >/dev/null; printf 'failed' >&2; exit 2; fi",
        );
        let engine = Apertium::with_program(program).expect("a mode list");
        let error = engine
            .translate("Text", &"en".parse().unwrap(), &"es".parse().unwrap())
            .unwrap_err();
        assert!(error.to_string().contains("failed"));
        assert!(error.to_string().contains('2'));
    }

    #[test]
    fn prefers_regional_modes_and_falls_back_to_unqualified_modes() {
        let (_directory, program) = fake_apertium(
            "if [ \"$1\" = -l ]; then printf 'spa-eng spa-eng_US eng-spa eng_US-spa\\n'; else test \"$1\" = -u || exit 9; cat >/dev/null; printf '%s\\n' \"$2\"; fi",
        );
        let engine = Apertium::with_program(program).expect("a mode list");
        for (from, into, mode) in [
            ("es", "en-US", "spa-eng_US"),
            ("es", "en", "spa-eng"),
            ("es", "en-GB", "spa-eng"),
            ("en-US", "es", "eng_US-spa"),
        ] {
            assert_eq!(
                engine
                    .translate("Text", &from.parse().unwrap(), &into.parse().unwrap())
                    .unwrap()
                    .as_deref(),
                Some(mode),
            );
        }
    }

    #[test]
    fn suppresses_unknown_word_markers_without_claiming_a_change() {
        let (_directory, program) = fake_apertium(
            "if [ \"$1\" = -l ]; then printf 'eng-spa\\n'; elif [ \"$1\" = -u ]; then cat; else sed 's/^/*/'; fi",
        );
        let engine = Apertium::with_program(program).expect("a mode list");
        assert_eq!(
            engine
                .translate("qzxwv", &"en".parse().unwrap(), &"es".parse().unwrap())
                .unwrap()
                .as_deref(),
            Some("qzxwv"),
        );
    }
}
