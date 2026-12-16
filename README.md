# Split Stockholm format into FASTA

## Install

With Cargo:

```
$ cargo install stk2fasta
```

Or, without a Rust toolchain, download a prebuilt binary for Linux,
macOS, or Windows from the
[GitHub releases](https://github.com/kyclark/stk2fasta/releases).

## Usage

```
$ cargo run -- -h
Split Stockholm multiple sequence alignments (e.g., Dfam seeds) into FASTA

Usage: stk2fasta [OPTIONS] [FILENAME]

Arguments:
  [FILENAME]  Input file, plain or gzipped [default: -]

Options:
  -o, --outdir <OUTDIR>  Output directory, one file per record [default: out]
  -s, --single <FILE>    Write all records to one file ("-" for STDOUT) instead of one file per record; headers become ">ID|name"
  -z, --gzip             Gzip the output
  -w, --width <WIDTH>    Wrap sequence lines at this width (0 = no wrapping) [default: 0]
  -n, --no-gap           Strip gap characters (./-)
  -f, --filter <REGEX>   Match ID names (regex, case-insensitive; repeat for more). Same as --where ID~REGEX
      --where <COND>     Match a #=GF field: FIELD~REGEX or FIELD=VALUE (case-insensitive). Repeats of one field are ORed; different fields are ANDed
      --ids <FILE>       File of IDs to keep, one per line (exact, case-insensitive; blank lines and "#" comments ignored). ORed with -f
      --skip-invalid     Warn about and skip invalid records instead of stopping
  -h, --help             Print help
  -V, --version          Print version
```

## Examples

Write one FASTA file per family into `out/`, named from each record's
`#=GF ID`. Input can be plain or gzipped (detected from the file's
contents) and is read from STDIN when no file is given. Input in
ISO-8859 (Latin-1) is read without errors.

```
$ stk2fasta Dfam_curatedonly.stk.gz
$ gzip -dc Dfam_curatedonly.stk.gz | stk2fasta -o families
```

Gaps (`.` or `-` in the alignment) are written as `-`. Use `-n` to remove
them and get the unaligned sequences, and `-z` to gzip the output files
(`ID.fa.gz`):

```
$ stk2fasta -n -z -o families Dfam.stk.gz
```

Keep only hAT transposons, writing everything to STDOUT wrapped at 60 columns:

```
$ stk2fasta --where TP~hAT -s - -w 60 Dfam.stk.gz > hat.fa
```

Select families by name and class. Conditions on the same field are ORed,
different fields are ANDed, and `-f X` is the same as `--where ID~X`:

```
$ stk2fasta -f chompy -f charlie --where 'TP=Interspersed_Repeat;Unknown' in.stk
```

Keep the families listed in a file, one ID per line (exact match, case
ignored; blank lines and `#` comments skipped). IDs that never appear in the
input are listed in a warning at the end:

```
$ stk2fasta --ids families.txt Dfam.stk.gz
```

By default a record with no `#=GF ID` line stops the run. With
`--skip-invalid`, it is skipped with a warning and the count appears in the
summary (`Done, inspected 3, took 2, skipped 1.`).

Repeated IDs are written to `ID.fa`, `ID_2.fa`, `ID_3.fa`, and so on.
Characters in an ID that can't appear in a file name (`/`, `\`, control
characters) and any leading dots, which would make a hidden file, are
replaced with `_`, with a warning.

Cf `make run` for an example.

## Author

Ken Youens-Clark <kyclark@arizona.edu>
