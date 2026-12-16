use anyhow::Result;
use assert_cmd::Command;
use pretty_assertions::assert_eq;
use rand::{distr::Alphanumeric, Rng};
use std::{
    fs,
    path::Path,
};
use tempfile::tempdir;

const PRG: &str = "stk2fasta";
const VALID_STK: &str = "tests/inputs/test.stk";
const INVALID_STK: &str = "tests/inputs/bad.stk";
const DUP_STK: &str = "tests/inputs/dup.stk";
const NO_ID_EOF_STK: &str = "tests/inputs/no_id_eof.stk";
const LATIN1_STK: &str = "tests/inputs/latin1.stk";

// --------------------------------------------------
#[test]
fn dies_invalid_file() -> Result<()> {
    let bad = gen_bad_file();
    let output = Command::cargo_bin(PRG)?.arg(&bad).output().expect("fail");
    assert!(!output.status.success());

    let err = String::from_utf8(output.stderr)?;
    assert_eq!(err, format!("{bad}: No such file or directory (os error 2)\n"));
    Ok(())
}

// --------------------------------------------------
#[test]
fn dies_missing_id() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string(), INVALID_STK])
        .output()
        .expect("fail");
    assert!(!output.status.success());

    let err = String::from_utf8(output.stderr)?;
    assert_eq!(
        err,
        format!("{INVALID_STK}: sequence at line 22 appears before '#=GF ID'\n")
    );
    Ok(())
}

// --------------------------------------------------
#[test]
fn dies_missing_id_at_eof() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string(), NO_ID_EOF_STK])
        .output()
        .expect("fail");
    assert!(!output.status.success());

    let err = String::from_utf8(output.stderr)?;
    assert_eq!(err, format!("{NO_ID_EOF_STK}: final record has no '#=GF ID'\n"));
    Ok(())
}

// --------------------------------------------------
#[test]
fn dies_bad_regex() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string(), "-f", "(", VALID_STK])
        .output()
        .expect("fail");
    assert!(!output.status.success());

    let err = String::from_utf8(output.stderr)?;
    assert!(err.starts_with("Invalid filter \"(\""), "stderr: {err}");
    assert!(!err.contains("panicked"));
    Ok(())
}

// --------------------------------------------------
#[test]
fn filter_single() -> Result<()> {
    filter_run(&["-f", "chompy"], &["Chompy-2a_tua.fa", "Chompy-2b-tua.fa"])
}

// --------------------------------------------------
#[test]
fn filter_multiple() -> Result<()> {
    filter_run(
        &["-f", "charlie", "-f", "2b"],
        &["Charlie1-L_tua.fa", "Chompy-2b-tua.fa"],
    )
}

// --------------------------------------------------
#[test]
fn filter_case_insensitive() -> Result<()> {
    filter_run(&["-f", "CHOMPY"], &["Chompy-2a_tua.fa", "Chompy-2b-tua.fa"])
}

// --------------------------------------------------
#[test]
fn filter_regex_class() -> Result<()> {
    // `\D` must not be lowercased to `\d`
    filter_run(&["-f", r"\D-tua$"], &["Chompy-2b-tua.fa"])
}

// --------------------------------------------------
#[test]
fn filter_no_match() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string(), "-f", "nomatch", VALID_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout)?.contains("inspected 3, took 0"));
    assert!(out_files(outdir.path())?.is_empty());
    Ok(())
}

// --------------------------------------------------
#[test]
fn summary_output() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string(), VALID_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout)?.contains("inspected 3, took 3"));
    Ok(())
}

// --------------------------------------------------
#[test]
fn stdin_input() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string()])
        .pipe_stdin(VALID_STK)?
        .output()
        .expect("fail");
    assert!(output.status.success());
    check_outputs(outdir.path(), "tests/expected/gapped")
}

// --------------------------------------------------
#[test]
fn latin1_input() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string(), LATIN1_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());
    let actual = fs::read_to_string(outdir.path().join("Latin1_tua.fa"))?;
    assert_eq!(actual, ">seq1\nAC--GT\n");
    Ok(())
}

// --------------------------------------------------
#[test]
fn duplicate_ids() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string(), DUP_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());
    assert_eq!(
        out_files(outdir.path())?,
        &["Charlie1-L_tua.fa", "Charlie1-L_tua_2.fa", "Chompy-2b-tua.fa"]
    );

    // Both copies of the repeated record hold the full output
    let expected = fs::read_to_string("tests/expected/gapped/Charlie1-L_tua.fa")?;
    for name in ["Charlie1-L_tua.fa", "Charlie1-L_tua_2.fa"] {
        assert_eq!(fs::read_to_string(outdir.path().join(name))?, expected);
    }
    Ok(())
}

// --------------------------------------------------
#[test]
fn run_no_gap() -> Result<()> {
    run(false)
}

// --------------------------------------------------
#[test]
fn run_gapped() -> Result<()> {
    run(true)
}

// --------------------------------------------------
fn run(gapped: bool) -> Result<()> {
    let outdir = tempdir()?;
    let mut args = vec![
        "-o".to_string(),
        outdir.path().display().to_string(),
        VALID_STK.to_string(),
    ];

    if !gapped {
        args.push("-n".to_string());
    }

    let output = Command::cargo_bin(PRG)?.args(&args).output().expect("fail");
    assert!(output.status.success());

    let expected_dir = if gapped {
        "tests/expected/gapped"
    } else {
        "tests/expected/no_gap"
    };
    check_outputs(outdir.path(), expected_dir)
}

// --------------------------------------------------
fn filter_run(filter_args: &[&str], expected: &[&str]) -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string()])
        .args(filter_args)
        .arg(VALID_STK)
        .output()
        .expect("fail");
    assert!(output.status.success());
    assert_eq!(out_files(outdir.path())?, expected);

    for name in expected {
        let actual = fs::read_to_string(outdir.path().join(name))?;
        let wanted = fs::read_to_string(Path::new("tests/expected/gapped").join(name))?;
        assert_eq!(actual, wanted);
    }
    Ok(())
}

// --------------------------------------------------
/// Sorted names of the files in `dir`
fn out_files(dir: &Path) -> Result<Vec<String>> {
    let mut names: Vec<String> = fs::read_dir(dir)?
        .map_while(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    Ok(names)
}

// --------------------------------------------------
/// `dir` holds the three expected files, each matching `expected_dir`
fn check_outputs(dir: &Path, expected_dir: &str) -> Result<()> {
    let names = out_files(dir)?;
    assert_eq!(
        names,
        &["Charlie1-L_tua.fa", "Chompy-2a_tua.fa", "Chompy-2b-tua.fa"]
    );
    for name in names {
        let actual = fs::read_to_string(dir.join(&name))?;
        let expected = fs::read_to_string(Path::new(expected_dir).join(&name))?;
        assert_eq!(actual, expected);
    }
    Ok(())
}

// --------------------------------------------------
fn random_string() -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(7)
        .map(char::from)
        .collect()
}

// --------------------------------------------------
fn gen_bad_file() -> String {
    loop {
        let filename = random_string();
        if fs::metadata(&filename).is_err() {
            return filename;
        }
    }
}
