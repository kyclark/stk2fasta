use anyhow::{anyhow, bail, Result};
use clap::Parser;
use flate2::{read::MultiGzDecoder, write::GzEncoder, Compression};
use regex::{Regex, RegexBuilder};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::PathBuf,
};

/// Split Stockholm format into FASTA
#[derive(Debug, Parser)]
#[command(author, version, about)]
pub struct Args {
    /// Input file, plain or gzipped
    #[arg(default_value = "-")]
    filename: String,

    /// Output directory, one file per record
    #[arg(short, long, default_value = "out")]
    outdir: String,

    /// Write all records to one file ("-" for STDOUT) instead of
    /// one file per record; headers become ">ID|name"
    #[arg(short, long, value_name = "FILE")]
    single: Option<String>,

    /// Gzip the output
    #[arg(short = 'z', long)]
    gzip: bool,

    /// Wrap sequence lines at this width (0 = no wrapping)
    #[arg(short, long, default_value_t = 0)]
    width: usize,

    /// Strip gap characters (./-)
    #[arg(short, long)]
    no_gap: bool,

    /// Match ID names (regex, case-insensitive; repeat for more).
    /// Same as --where ID~REGEX
    #[arg(short, long, num_args = 1, value_name = "REGEX")]
    filter: Vec<String>,

    /// Match a #=GF field: FIELD~REGEX or FIELD=VALUE (case-insensitive).
    /// Repeats of one field are ORed; different fields are ANDed
    #[arg(long = "where", num_args = 1, value_name = "COND")]
    conditions: Vec<String>,

    /// File of IDs to keep, one per line (exact, case-insensitive;
    /// blank lines and "#" comments ignored). ORed with -f
    #[arg(long, value_name = "FILE")]
    ids: Option<String>,

    /// Warn about and skip invalid records instead of stopping
    #[arg(long)]
    skip_invalid: bool,
}

/// One record-selection test on a #=GF field
#[derive(Debug)]
struct Condition {
    field: String,
    test: Test,
}

#[derive(Debug)]
enum Test {
    Regex(Regex),
    /// Exact, case-insensitive match against lowercased values
    OneOf(HashSet<String>),
}

impl Test {
    fn is_match(&self, value: &str) -> bool {
        match self {
            Test::Regex(re) => re.is_match(value),
            Test::OneOf(set) => set.contains(&value.to_lowercase()),
        }
    }
}

// --------------------------------------------------
pub fn run(args: Args) -> Result<()> {
    let comment = Regex::new(r"^#\s").unwrap();
    let meta = Regex::new(r"^#=(\S{2})\s+(\S{2})\s+(.+)").unwrap();
    let sequence = Regex::new(r"^(\S+)\s+(\S+)$").unwrap();
    let delimiter = Regex::new(r"^[/]{2}$").unwrap();

    let mut conditions = args
        .filter
        .iter()
        .map(|patt| {
            Ok(Condition {
                field: "ID".to_string(),
                test: Test::Regex(
                    build_regex(patt.trim())
                        .map_err(|e| anyhow!("Invalid filter \"{patt}\": {e}"))?,
                ),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    for cond in &args.conditions {
        conditions.push(parse_condition(cond)?);
    }
    let wanted_ids = match &args.ids {
        Some(path) => {
            let ids = read_ids(path)?;
            conditions.push(Condition {
                field: "ID".to_string(),
                test: Test::OneOf(ids.iter().map(|id| id.to_lowercase()).collect()),
            });
            ids
        }
        None => vec![],
    };
    let mut seen_ids: HashSet<String> = HashSet::new();

    let mut file = open(&args.filename)?;
    let to_stdout = args.single.as_deref() == Some("-");
    let mut writer = Writer::new(&args)?;

    let mut fields: HashMap<String, Vec<String>> = HashMap::new();
    let mut cur_id = String::new();
    let mut decided = false;
    let mut take = false;
    let mut num_inspected = 0;
    let mut line_num = 0;
    let mut in_record = false;
    let mut skipping = false;
    let mut num_skipped = 0;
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
            if !skipping && cur_id.is_empty() {
                let msg = format!(
                    "{}: record ending at line {line_num} has no '#=GF ID'",
                    args.filename
                );
                invalid(&msg, args.skip_invalid)?;
                skipping = true;
            }
            if skipping {
                num_skipped += 1;
            } else if !decided {
                writer.decide(&conditions, &fields, &cur_id)?;
            }
            // Close the output file and reset at the end of a record
            writer.end_record()?;
            fields.clear();
            cur_id.clear();
            decided = false;
            take = false;
            in_record = false;
            skipping = false;
            num_inspected += 1;
        } else if let Some(cap) = meta.captures(line) {
            in_record = true;
            if skipping {
                continue;
            }
            if &cap[1] == "GF" {
                let value = cap[3].trim().to_string();
                if &cap[2] == "ID" && cur_id.is_empty() {
                    cur_id = value.clone();
                    if !wanted_ids.is_empty() {
                        seen_ids.insert(value.to_lowercase());
                    }
                }
                fields.entry(cap[2].to_string()).or_default().push(value);
            }
        } else if let Some(cap) = sequence.captures(line) {
            in_record = true;
            if skipping {
                continue;
            }
            if cur_id.is_empty() {
                let msg = format!(
                    "{}: sequence at line {line_num} appears before '#=GF ID'",
                    args.filename
                );
                invalid(&msg, args.skip_invalid)?;
                skipping = true;
                continue;
            }
            // All #=GF lines come before the sequences, so decide now
            if !decided {
                take = writer.decide(&conditions, &fields, &cur_id)?;
                decided = true;
            }
            if !take {
                continue;
            }

            let mut seq = cap[2].replace('.', "-");
            if args.no_gap {
                seq = seq.replace('-', "");
            }
            writer.write(&cur_id, &cap[1], &seq, args.width)?;
        }
    }

    // The last record may not end with "//"
    if in_record {
        if !skipping && cur_id.is_empty() {
            let msg = format!("{}: final record has no '#=GF ID'", args.filename);
            invalid(&msg, args.skip_invalid)?;
            skipping = true;
        }
        if skipping {
            num_skipped += 1;
        } else if !decided {
            writer.decide(&conditions, &fields, &cur_id)?;
        }
        num_inspected += 1;
    }

    let num_taken = writer.num_taken;
    writer.finish()?;

    // Report IDs from --ids that never appeared in the input
    let missing: Vec<&String> = wanted_ids
        .iter()
        .filter(|id| !seen_ids.contains(&id.to_lowercase()))
        .collect();
    if !missing.is_empty() {
        let shown: Vec<&str> = missing.iter().take(10).map(|s| s.as_str()).collect();
        let more = if missing.len() > 10 { ", ..." } else { "" };
        eprintln!(
            "Warning: {} ID{} from {} not found: {}{more}",
            missing.len(),
            if missing.len() == 1 { "" } else { "s" },
            args.ids.as_deref().unwrap_or_default(),
            shown.join(", ")
        );
    }

    let mut summary = format!("Done, inspected {num_inspected}, took {num_taken}");
    if num_skipped > 0 {
        summary.push_str(&format!(", skipped {num_skipped}"));
    }
    if to_stdout {
        // Keep STDOUT clean for the FASTA
        eprintln!("{summary}.");
    } else {
        let dest = args.single.clone().unwrap_or_else(|| args.outdir.clone());
        println!("{summary}. See output in '{dest}'");
    }

    Ok(())
}

// --------------------------------------------------
/// Stop with `msg`, or with --skip-invalid just warn
fn invalid(msg: &str, skip: bool) -> Result<()> {
    if !skip {
        bail!("{msg}");
    }
    eprintln!("Warning: {msg}; skipped record");
    Ok(())
}

// --------------------------------------------------
/// Read IDs one per line, ignoring blank lines and "#" comments
fn read_ids(path: &str) -> Result<Vec<String>> {
    let text = fs::read_to_string(path).map_err(|e| anyhow!("{path}: {e}"))?;
    let mut seen = HashSet::new();
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|l| seen.insert(l.to_lowercase()))
        .map(String::from)
        .collect())
}

// --------------------------------------------------
fn build_regex(patt: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(patt).case_insensitive(true).build()
}

// --------------------------------------------------
/// Parse "FIELD~REGEX" or "FIELD=VALUE"; "=" is an exact match
fn parse_condition(cond: &str) -> Result<Condition> {
    let bad =
        || anyhow!("Invalid --where \"{cond}\": expected FIELD~REGEX or FIELD=VALUE");
    let pos = cond.find(['~', '=']).ok_or_else(bad)?;
    let (field, rest) = cond.split_at(pos);
    let field = field.trim();
    if field.is_empty() || field.contains(char::is_whitespace) {
        return Err(bad());
    }
    let value = rest[1..].trim();
    let patt = if rest.starts_with('=') {
        format!("^{}$", regex::escape(value))
    } else {
        value.to_string()
    };
    let regex =
        build_regex(&patt).map_err(|e| anyhow!("Invalid --where \"{cond}\": {e}"))?;
    Ok(Condition {
        field: field.to_uppercase(),
        test: Test::Regex(regex),
    })
}

// --------------------------------------------------
/// Conditions on the same field are ORed; different fields are ANDed.
/// A field the record lacks fails its conditions
fn matches(conditions: &[Condition], fields: &HashMap<String, Vec<String>>) -> bool {
    let wanted: HashSet<&str> = conditions.iter().map(|c| c.field.as_str()).collect();
    wanted.iter().all(|&field| {
        let values = fields.get(field).map(Vec::as_slice).unwrap_or_default();
        conditions
            .iter()
            .filter(|c| c.field == field)
            .any(|c| values.iter().any(|v| c.test.is_match(v)))
    })
}

// --------------------------------------------------
/// Where FASTA goes: one shared output (--single) or a file per record
struct Writer {
    single: Option<Output>,
    outfile: Option<Output>,
    outdir: PathBuf,
    gzip: bool,
    used_names: HashSet<String>,
    num_taken: usize,
}

impl Writer {
    fn new(args: &Args) -> Result<Self> {
        let single = match &args.single {
            Some(path) => Some(Output::create(path, args.gzip)?),
            None => {
                fs::create_dir_all(&args.outdir)?;
                None
            }
        };
        Ok(Writer {
            single,
            outfile: None,
            outdir: PathBuf::from(&args.outdir),
            gzip: args.gzip,
            used_names: HashSet::new(),
            num_taken: 0,
        })
    }

    /// Decide whether to take the current record and, if so, open its
    /// output file
    fn decide(
        &mut self,
        conditions: &[Condition],
        fields: &HashMap<String, Vec<String>>,
        id: &str,
    ) -> Result<bool> {
        if !matches(conditions, fields) {
            return Ok(false);
        }
        self.num_taken += 1;
        if self.single.is_some() {
            return Ok(true);
        }

        let safe = safe_name(id);
        if safe != id {
            eprintln!("Warning: ID \"{id}\" written as \"{safe}\"");
        }

        // Repeated IDs get a numeric suffix: ID.fa, ID_2.fa, ID_3.fa
        let ext = if self.gzip { "fa.gz" } else { "fa" };
        let mut name = format!("{safe}.{ext}");
        let mut n = 1;
        while self.used_names.contains(&name) {
            n += 1;
            name = format!("{safe}_{n}.{ext}");
        }
        self.used_names.insert(name.clone());

        self.end_record()?;
        let path = self.outdir.join(name);
        self.outfile = Some(Output::create(&path.to_string_lossy(), self.gzip)?);
        Ok(true)
    }

    fn write(&mut self, id: &str, name: &str, seq: &str, width: usize) -> Result<()> {
        match (self.single.as_mut(), self.outfile.as_mut()) {
            (Some(out), _) => write_fasta(out, &format!("{id}|{name}"), seq, width),
            (None, Some(out)) => write_fasta(out, name, seq, width),
            (None, None) => Ok(()),
        }
    }

    /// Close the current record's file, if any
    fn end_record(&mut self) -> Result<()> {
        if let Some(out) = self.outfile.take() {
            out.finish()?;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<()> {
        self.end_record()?;
        if let Some(out) = self.single.take() {
            out.finish()?;
        }
        Ok(())
    }
}

// --------------------------------------------------
/// Write one FASTA record, wrapping the sequence at `width` (0 = no wrap)
fn write_fasta(
    out: &mut impl Write,
    header: &str,
    seq: &str,
    width: usize,
) -> Result<()> {
    writeln!(out, ">{header}")?;
    if width == 0 || seq.len() <= width {
        writeln!(out, "{seq}")?;
    } else {
        for chunk in seq.as_bytes().chunks(width) {
            out.write_all(chunk)?;
            out.write_all(b"\n")?;
        }
    }
    Ok(())
}

// --------------------------------------------------
/// Make an ID safe to use as a file name: path separators, control
/// characters and leading dots (hidden files, "." and "..") become "_"
fn safe_name(id: &str) -> String {
    let mut leading = true;
    let name: String = id
        .chars()
        .map(|c| {
            leading &= c == '.';
            if leading || c == '/' || c == '\\' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();

    if name.is_empty() {
        "_".to_string()
    } else {
        name
    }
}

// --------------------------------------------------
/// A plain or gzipped output stream that must be closed with `finish`
enum Output {
    Plain(BufWriter<Box<dyn Write>>),
    Gz(GzEncoder<BufWriter<Box<dyn Write>>>),
}

impl Output {
    fn create(path: &str, gzip: bool) -> Result<Self> {
        let inner: Box<dyn Write> = if path == "-" {
            Box::new(io::stdout())
        } else {
            Box::new(File::create(path).map_err(|e| anyhow!("{path}: {e}"))?)
        };
        let buf = BufWriter::new(inner);
        Ok(if gzip {
            Output::Gz(GzEncoder::new(buf, Compression::default()))
        } else {
            Output::Plain(buf)
        })
    }

    /// Flush everything, including the gzip trailer
    fn finish(self) -> Result<()> {
        match self {
            Output::Plain(mut w) => w.flush()?,
            Output::Gz(gz) => gz.finish()?.flush()?,
        }
        Ok(())
    }
}

impl Write for Output {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Output::Plain(w) => w.write(buf),
            Output::Gz(w) => w.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Output::Plain(w) => w.flush(),
            Output::Gz(w) => w.flush(),
        }
    }
}

// --------------------------------------------------
/// Open a file or STDIN ("-"), decompressing gzip input when the
/// stream starts with the gzip magic bytes
fn open(filename: &str) -> Result<Box<dyn BufRead>> {
    let mut reader: Box<dyn BufRead> = match filename {
        "-" => Box::new(BufReader::new(io::stdin())),
        _ => Box::new(BufReader::new(
            File::open(filename).map_err(|e| anyhow!("{filename}: {e}"))?,
        )),
    };

    let is_gzip = reader.fill_buf()?.starts_with(&[0x1f, 0x8b]);
    Ok(if is_gzip {
        Box::new(BufReader::new(MultiGzDecoder::new(reader)))
    } else {
        reader
    })
}
