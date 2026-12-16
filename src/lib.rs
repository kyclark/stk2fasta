use anyhow::{anyhow, bail, Result};
use clap::Parser;
use regex::{Regex, RegexBuilder};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, BufRead, BufReader, Write},
    path::Path,
};

/// Split Stockholm format into FASTA
#[derive(Debug, Parser)]
#[command(author, version, about)]
pub struct Args {
    /// Input file
    #[arg(default_value = "-")]
    filename: String,

    /// Output directory
    #[arg(short, long, default_value = "out")]
    outdir: String,

    /// Strip gap characters (./-)
    #[arg(short, long)]
    no_gap: bool,

    /// Match ID names (regex, case-insensitive; repeat for more)
    #[arg(short, long, num_args = 1)]
    filter: Vec<String>,
}

// --------------------------------------------------
pub fn run(args: Args) -> Result<()> {
    let outdir = Path::new(&args.outdir);
    fs::create_dir_all(outdir)?;

    let mut outfile: Option<File> = None;
    let comment = Regex::new(r"^#\s").unwrap();
    let meta = Regex::new(r"^#=(\S{2})\s+(\S{2})\s+(.+)").unwrap();
    let sequence = Regex::new(r"^(\S+)\s+(\S+)$").unwrap();
    let delimiter = Regex::new(r"^[/]{2}$").unwrap();
    let filter = args
        .filter
        .iter()
        .map(|patt| {
            RegexBuilder::new(patt.trim())
                .case_insensitive(true)
                .build()
                .map_err(|e| anyhow!("Invalid filter \"{patt}\": {e}"))
        })
        .collect::<Result<Vec<_>>>()?;

    let mut file = open(&args.filename)?;
    let mut num_inspected = 0;
    let mut num_taken = 0;
    let mut line_num = 0;
    let mut has_id = false;
    let mut in_record = false;
    let mut used_names: HashSet<String> = HashSet::new();
    loop {
        let mut buf = vec![];
        let bytes = file.read_until(b'\n', &mut buf)?;
        if bytes == 0 {
            break;
        }
        line_num += 1;
        // Converts ISO-8859 to UTF-8
        let line: String = buf.iter().map(|&c| c as char).collect();
        let line = line.trim();

        if comment.is_match(line) {
            continue;
        } else if delimiter.is_match(line) {
            if !has_id {
                bail!(
                    "{}: record ending at line {line_num} has no '#=GF ID'",
                    args.filename
                );
            }
            // Reset output file and ID when we reach the end of a record
            outfile = None;
            has_id = false;
            in_record = false;
            num_inspected += 1;
        } else if let Some(cap) = meta.captures(line) {
            in_record = true;
            if &cap[1] == "GF" && &cap[2] == "ID" {
                let id = cap[3].trim();
                has_id = true;
                if !filter.is_empty() && !filter.iter().any(|re| re.is_match(id)) {
                    continue;
                }
                num_taken += 1;

                // Repeated IDs get a numeric suffix: ID.fa, ID_2.fa, ID_3.fa
                let mut name = format!("{id}.fa");
                let mut n = 1;
                while used_names.contains(&name) {
                    n += 1;
                    name = format!("{id}_{n}.fa");
                }
                used_names.insert(name.clone());
                outfile = Some(File::create(outdir.join(name))?);
            }
        } else if let Some(cap) = sequence.captures(line) {
            in_record = true;
            if !has_id {
                bail!(
                    "{}: sequence at line {line_num} appears before '#=GF ID'",
                    args.filename
                );
            }
            if let Some(ref mut fh) = outfile {
                let seq = cap[2].replace(".", "-");
                writeln!(
                    fh,
                    ">{}\n{}",
                    &cap[1],
                    if args.no_gap {
                        seq.replace("-", "")
                    } else {
                        seq
                    }
                )?;
            }
        }
    }

    // The last record may not end with "//"
    if in_record {
        if !has_id {
            bail!("{}: final record has no '#=GF ID'", args.filename);
        }
        num_inspected += 1;
    }

    println!(
        "Done, inspected {num_inspected}, took {num_taken}. See output in '{}'",
        outdir.display()
    );

    Ok(())
}

// --------------------------------------------------
fn open(filename: &str) -> Result<Box<dyn BufRead>> {
    match filename {
        "-" => Ok(Box::new(BufReader::new(io::stdin()))),
        _ => Ok(Box::new(BufReader::new(
            File::open(filename).map_err(|e| anyhow!("{filename}: {e}"))?,
        ))),
    }
}
