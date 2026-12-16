# Changelog

## [0.1.0] - 2026-12-16

First release.

### Added

- Split a Stockholm file into one FASTA file per record, named from
  `#=GF ID`, in the directory given by `-o`/`--outdir` (default `out`).
- `-s`/`--single FILE` writes every record to one file, or to STDOUT with
  `-`, with `>ID|name` headers.
- Gzipped input is detected automatically, from a file or STDIN.
  `-z`/`--gzip` compresses the output.
- `-n`/`--no-gap` strips gap characters; otherwise `.` gaps are written
  as `-`.
- `-w`/`--width N` wraps sequence lines.
- Record selection: `-f`/`--filter REGEX` on the ID, `--where FIELD~REGEX`
  or `--where FIELD=VALUE` on any `#=GF` field, and `--ids FILE` for a
  list of exact IDs. All are case-insensitive. Conditions on one field
  are ORed; conditions on different fields are ANDed.
- A record with no `#=GF ID` stops the run with an error naming the line;
  `--skip-invalid` warns and skips it instead.
- Repeated IDs are written to `ID.fa`, `ID_2.fa`, and so on. Path
  separators, control characters, and leading dots in IDs are replaced
  with `_` in file names.
- ISO-8859 (Latin-1) input is read without errors.
