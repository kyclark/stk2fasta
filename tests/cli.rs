use anyhow::Result;
use assert_cmd::Command;
use flate2::read::MultiGzDecoder;
use pretty_assertions::assert_eq;
use rand::{distr::Alphanumeric, Rng};
use std::{fs, io::Read, path::Path};
use tempfile::tempdir;

const PRG: &str = "stk2fasta";
const VALID_STK: &str = "tests/inputs/test.stk";
const INVALID_STK: &str = "tests/inputs/bad.stk";
const DUP_STK: &str = "tests/inputs/dup.stk";
const NO_ID_EOF_STK: &str = "tests/inputs/no_id_eof.stk";
const LATIN1_STK: &str = "tests/inputs/latin1.stk";
const GZ_STK: &str = "tests/inputs/test.stk.gz";
const UNSAFE_STK: &str = "tests/inputs/unsafe_ids.stk";
const TP_FIRST_STK: &str = "tests/inputs/tp_first.stk";
const IDS_TXT: &str = "tests/inputs/ids.txt";
const IDS_PARTIAL_TXT: &str = "tests/inputs/ids_partial.txt";
const FAMILIES: [&str; 3] = ["Charlie1-L_tua", "Chompy-2a_tua", "Chompy-2b-tua"];

// --------------------------------------------------
#[test]
fn dies_invalid_file() -> Result<()> {
    let bad = gen_bad_file();
    let output = Command::cargo_bin(PRG)?.arg(&bad).output().expect("fail");
    assert!(!output.status.success());

    let err = String::from_utf8(output.stderr)?;
    assert_not_found(&err, &bad);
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
    assert_eq!(
        err,
        format!("{NO_ID_EOF_STK}: final record has no '#=GF ID'\n")
    );
    Ok(())
}

// --------------------------------------------------
#[test]
fn dies_bad_regex() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args([
            "-o",
            &outdir.path().display().to_string(),
            "-f",
            "(",
            VALID_STK,
        ])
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
        .args([
            "-o",
            &outdir.path().display().to_string(),
            "-f",
            "nomatch",
            VALID_STK,
        ])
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
        &[
            "Charlie1-L_tua.fa",
            "Charlie1-L_tua_2.fa",
            "Chompy-2b-tua.fa"
        ]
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
#[test]
fn gzip_input() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string(), GZ_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());
    check_outputs(outdir.path(), "tests/expected/gapped")
}

// --------------------------------------------------
#[test]
fn gzip_stdin() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string()])
        .pipe_stdin(GZ_STK)?
        .output()
        .expect("fail");
    assert!(output.status.success());
    check_outputs(outdir.path(), "tests/expected/gapped")
}

// --------------------------------------------------
#[test]
fn gzip_output() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-z", "-o", &outdir.path().display().to_string(), VALID_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());

    let names: Vec<String> = FAMILIES.iter().map(|f| format!("{f}.fa.gz")).collect();
    assert_eq!(out_files(outdir.path())?, names);
    for family in FAMILIES {
        let actual = gunzip(&outdir.path().join(format!("{family}.fa.gz")))?;
        let expected =
            fs::read_to_string(format!("tests/expected/gapped/{family}.fa"))?;
        assert_eq!(actual, expected);
    }
    Ok(())
}

// --------------------------------------------------
#[test]
fn single_file() -> Result<()> {
    let outdir = tempdir()?;
    let outfile = outdir.path().join("all.fa");
    let output = Command::cargo_bin(PRG)?
        .args(["-s", &outfile.display().to_string(), VALID_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());
    assert_eq!(fs::read_to_string(&outfile)?, single_expected()?);
    Ok(())
}

// --------------------------------------------------
#[test]
fn single_stdout() -> Result<()> {
    let output = Command::cargo_bin(PRG)?
        .args(["-s", "-", VALID_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout)?, single_expected()?);
    assert!(String::from_utf8(output.stderr)?.contains("inspected 3, took 3"));
    Ok(())
}

// --------------------------------------------------
#[test]
fn single_gzip() -> Result<()> {
    let outdir = tempdir()?;
    let outfile = outdir.path().join("all.fa.gz");
    let output = Command::cargo_bin(PRG)?
        .args(["-z", "-s", &outfile.display().to_string(), GZ_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());
    assert_eq!(gunzip(&outfile)?, single_expected()?);
    Ok(())
}

// --------------------------------------------------
#[test]
fn single_filtered() -> Result<()> {
    let output = Command::cargo_bin(PRG)?
        .args(["-s", "-", "-f", "2b", VALID_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    let headers: Vec<&str> = stdout.lines().filter(|l| l.starts_with('>')).collect();
    assert!(!headers.is_empty());
    assert!(headers.iter().all(|h| h.starts_with(">Chompy-2b-tua|")));
    Ok(())
}

// --------------------------------------------------
#[test]
fn wrap_width() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args([
            "-w",
            "60",
            "-o",
            &outdir.path().display().to_string(),
            VALID_STK,
        ])
        .output()
        .expect("fail");
    assert!(output.status.success());

    for family in FAMILIES {
        let name = format!("{family}.fa");
        let actual = fs::read_to_string(outdir.path().join(&name))?;
        assert!(actual
            .lines()
            .filter(|l| !l.starts_with('>'))
            .all(|l| !l.is_empty() && l.len() <= 60));

        // Joining the wrapped lines gives back the unwrapped output
        let expected =
            fs::read_to_string(Path::new("tests/expected/gapped").join(&name))?;
        assert_eq!(unwrap_fasta(&actual), unwrap_fasta(&expected));
        assert_ne!(actual, expected);
    }
    Ok(())
}

// --------------------------------------------------
#[test]
fn wrap_wider_than_sequence() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args([
            "-w",
            "100000",
            "-o",
            &outdir.path().display().to_string(),
            VALID_STK,
        ])
        .output()
        .expect("fail");
    assert!(output.status.success());
    check_outputs(outdir.path(), "tests/expected/gapped")
}

// --------------------------------------------------
#[test]
fn unsafe_ids() -> Result<()> {
    let parent = tempdir()?;
    let outdir = parent.path().join("out");
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.display().to_string(), UNSAFE_STK])
        .output()
        .expect("fail");
    assert!(output.status.success());

    // Everything stays inside the output directory as plain files
    assert_eq!(out_files(&outdir)?, &["__.fa", "___evil.fa", "a_b.fa"]);
    assert_eq!(out_files(parent.path())?, &["out"]);
    assert_eq!(fs::read_to_string(outdir.join("a_b.fa"))?, ">seq3\nTTAA\n");

    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains(r#"ID "a/b" written as "a_b""#));
    assert!(stderr.contains(r#"ID "../evil" written as "___evil""#));
    assert!(stderr.contains(r#"ID ".." written as "__""#));
    Ok(())
}

// --------------------------------------------------
#[test]
fn where_regex() -> Result<()> {
    filter_run(&["--where", "TP~hAT"], &["Charlie1-L_tua.fa"])
}

// --------------------------------------------------
#[test]
fn where_exact() -> Result<()> {
    filter_run(
        &["--where", "TP=Interspersed_Repeat;Unknown"],
        &["Chompy-2a_tua.fa", "Chompy-2b-tua.fa"],
    )
}

// --------------------------------------------------
#[test]
fn where_exact_is_not_substring() -> Result<()> {
    filter_run(&["--where", "TP=Unknown"], &[])
}

// --------------------------------------------------
#[test]
fn where_case_insensitive() -> Result<()> {
    filter_run(&["--where", "tp~HAT"], &["Charlie1-L_tua.fa"])
}

// --------------------------------------------------
#[test]
fn where_same_field_is_or() -> Result<()> {
    filter_run(
        &[
            "--where",
            "TP~hAT",
            "--where",
            "TP=Interspersed_Repeat;Unknown",
        ],
        &["Charlie1-L_tua.fa", "Chompy-2a_tua.fa", "Chompy-2b-tua.fa"],
    )
}

// --------------------------------------------------
#[test]
fn where_different_fields_is_and() -> Result<()> {
    filter_run(
        &["-f", "2a", "--where", "TP~unknown"],
        &["Chompy-2a_tua.fa"],
    )?;
    filter_run(&["-f", "charlie", "--where", "TP~unknown"], &[])
}

// --------------------------------------------------
#[test]
fn filter_or_where_id() -> Result<()> {
    // -f is the same as --where ID~, so both test the ID field
    filter_run(
        &["-f", "charlie", "--where", "ID~2b"],
        &["Charlie1-L_tua.fa", "Chompy-2b-tua.fa"],
    )
}

// --------------------------------------------------
#[test]
fn where_missing_field() -> Result<()> {
    filter_run(&["--where", "XX~."], &[])
}

// --------------------------------------------------
#[test]
fn where_field_before_id() -> Result<()> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args([
            "-o",
            &outdir.path().display().to_string(),
            "--where",
            "TP=LTR",
        ])
        .arg(TP_FIRST_STK)
        .output()
        .expect("fail");
    assert!(output.status.success());
    assert_eq!(out_files(outdir.path())?, &["Late_id.fa"]);
    assert_eq!(
        fs::read_to_string(outdir.path().join("Late_id.fa"))?,
        ">seq1\nACGT\n"
    );
    Ok(())
}

// --------------------------------------------------
#[test]
fn dies_bad_where() -> Result<()> {
    for (cond, msg) in [
        ("TPhAT", "expected FIELD~REGEX or FIELD=VALUE"),
        ("~hAT", "expected FIELD~REGEX or FIELD=VALUE"),
        ("TP~(", "Invalid --where \"TP~(\""),
    ] {
        let outdir = tempdir()?;
        let output = Command::cargo_bin(PRG)?
            .args(["-o", &outdir.path().display().to_string(), "--where", cond])
            .arg(VALID_STK)
            .output()
            .expect("fail");
        assert!(!output.status.success(), "{cond} should fail");
        let err = String::from_utf8(output.stderr)?;
        assert!(err.contains(msg), "{cond}: {err}");
    }
    Ok(())
}

// --------------------------------------------------
/// Run on `input` with `extra` args; return (status ok, files, stdout, stderr)
fn run_with(
    input: &str,
    extra: &[&str],
) -> Result<(bool, Vec<String>, String, String)> {
    let outdir = tempdir()?;
    let output = Command::cargo_bin(PRG)?
        .args(["-o", &outdir.path().display().to_string()])
        .args(extra)
        .arg(input)
        .output()
        .expect("fail");
    Ok((
        output.status.success(),
        out_files(outdir.path())?,
        String::from_utf8(output.stdout)?,
        String::from_utf8(output.stderr)?,
    ))
}

// --------------------------------------------------
#[test]
fn ids_file() -> Result<()> {
    // Case-insensitive, trimmed, blank lines/comments/repeats ignored
    filter_run(
        &["--ids", IDS_TXT],
        &["Charlie1-L_tua.fa", "Chompy-2b-tua.fa"],
    )
}

// --------------------------------------------------
#[test]
fn ids_file_reports_missing() -> Result<()> {
    let (ok, _, _, stderr) = run_with(VALID_STK, &["--ids", IDS_TXT])?;
    assert!(ok);
    assert!(
        stderr
            .contains("Warning: 1 ID from tests/inputs/ids.txt not found: Missing_one"),
        "{stderr}"
    );
    Ok(())
}

// --------------------------------------------------
#[test]
fn ids_file_is_exact() -> Result<()> {
    filter_run(&["--ids", IDS_PARTIAL_TXT], &[])
}

// --------------------------------------------------
#[test]
fn ids_file_or_filter() -> Result<()> {
    filter_run(
        &["--ids", IDS_TXT, "-f", "2a"],
        &["Charlie1-L_tua.fa", "Chompy-2a_tua.fa", "Chompy-2b-tua.fa"],
    )
}

// --------------------------------------------------
#[test]
fn ids_file_and_where() -> Result<()> {
    filter_run(
        &["--ids", IDS_TXT, "--where", "TP~unknown"],
        &["Chompy-2b-tua.fa"],
    )
}

// --------------------------------------------------
#[test]
fn dies_missing_ids_file() -> Result<()> {
    let bad = gen_bad_file();
    let (ok, _, _, stderr) = run_with(VALID_STK, &["--ids", &bad])?;
    assert!(!ok);
    assert_not_found(&stderr, &bad);
    Ok(())
}

// --------------------------------------------------
#[test]
fn skip_invalid() -> Result<()> {
    let (ok, files, stdout, stderr) = run_with(INVALID_STK, &["--skip-invalid"])?;
    assert!(ok);
    assert_eq!(files, &["Charlie1-L_tua.fa", "Chompy-2b-tua.fa"]);
    assert!(
        stdout.contains("inspected 3, took 2, skipped 1."),
        "{stdout}"
    );
    assert!(stderr.contains(&format!(
        "Warning: {INVALID_STK}: sequence at line 22 appears before '#=GF ID'; skipped record"
    )));
    // Only one warning for the bad record
    assert_eq!(stderr.matches("Warning").count(), 1);
    Ok(())
}

// --------------------------------------------------
#[test]
fn skip_invalid_at_eof() -> Result<()> {
    let (ok, files, stdout, stderr) = run_with(NO_ID_EOF_STK, &["--skip-invalid"])?;
    assert!(ok);
    assert_eq!(files, &["Okay_tua.fa"]);
    assert!(
        stdout.contains("inspected 2, took 1, skipped 1."),
        "{stdout}"
    );
    assert!(stderr.contains("final record has no '#=GF ID'; skipped record"));
    Ok(())
}

// --------------------------------------------------
#[test]
fn skip_invalid_with_filter() -> Result<()> {
    let (ok, files, stdout, _) =
        run_with(INVALID_STK, &["--skip-invalid", "-f", "2b"])?;
    assert!(ok);
    assert_eq!(files, &["Chompy-2b-tua.fa"]);
    assert!(
        stdout.contains("inspected 3, took 1, skipped 1."),
        "{stdout}"
    );
    Ok(())
}

// --------------------------------------------------
#[test]
fn valid_input_has_no_skip_count() -> Result<()> {
    let (ok, _, stdout, _) = run_with(VALID_STK, &["--skip-invalid"])?;
    assert!(ok);
    assert!(stdout.contains("inspected 3, took 3."), "{stdout}");
    Ok(())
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
/// The gapped expected output as one file, with ">ID|name" headers
fn single_expected() -> Result<String> {
    let mut all = String::new();
    for family in FAMILIES {
        let text = fs::read_to_string(format!("tests/expected/gapped/{family}.fa"))?;
        for line in text.lines() {
            match line.strip_prefix('>') {
                Some(name) => all.push_str(&format!(">{family}|{name}\n")),
                None => all.push_str(&format!("{line}\n")),
            }
        }
    }
    Ok(all)
}

// --------------------------------------------------
fn gunzip(path: &Path) -> Result<String> {
    let mut text = String::new();
    MultiGzDecoder::new(fs::File::open(path)?).read_to_string(&mut text)?;
    Ok(text)
}

// --------------------------------------------------
/// Join each record's sequence lines into one line
fn unwrap_fasta(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if line.starts_with('>') {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line);
            out.push('\n');
        } else {
            out.push_str(line);
        }
    }
    out
}

// --------------------------------------------------
/// The OS's "not found" error for `path`; the wording differs on Windows
fn assert_not_found(err: &str, path: &str) {
    assert!(err.starts_with(&format!("{path}: ")), "{err}");
    assert!(err.ends_with("(os error 2)\n"), "{err}");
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
