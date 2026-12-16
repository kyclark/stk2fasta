# TODO

## Ideas

### Keep only consensus columns (`--match-only` and/or `--a2m`)

Each Dfam record has a `#=GC RF` line the width of the alignment: `x` marks
a match (consensus) column, `.` an insert column.

- `--match-only`: keep only `x` columns. Every sequence comes out the length
  of the model, and column *i* is model position *i*. Lossy: residues in
  insert columns are dropped (31 across Charlie1-L_tua's 5 sequences in
  `tests/inputs/test.stk`). Gaps in match columns (deletions) stay as `-`.
- `--a2m`: lossless alternative using HMMER's A2M convention. Match columns
  stay uppercase with `-` for gaps; insert residues become lowercase and
  insert-column gaps are dropped. Removing `-` and uppercasing gives back
  the `-n` output.
- Make these exclusive with `-n`: dropping inserts and deletions gives
  neither the real sequence nor an alignment.
- Dfam seeds use `.` for every gap and uppercase residues everywhere, so
  `RF` is the only way to tell match and insert columns apart.
- In Dfam seeds `RF` comes before the sequences, so sequences can be
  trimmed as they're read. If `RF` comes after the sequences (allowed by
  Stockholm), stop with a clear error rather than holding the record in
  memory.
- New errors: no `RF` line, or `RF` length differs from the sequences. Both
  should respect `--skip-invalid`.
- Tests: check output lengths against the match counts (Charlie1-L_tua
  1,308 of 2,548 columns; Chompy-2a_tua 79 of 316; Chompy-2b-tua 70 of
  143), compare one sequence by hand, and check that the A2M output
  round-trips to the `-n` output.
- Open question: `--match-only`, `--a2m`, or both?

### Drop columns that are all gaps

After filtering or subsampling, many columns can be gaps in every kept
sequence (most insert columns in `test.stk`, which keeps 5 of each seed's
500 sequences). Needs the whole record in memory, since a column can't be
judged until every sequence is read. Fits naturally with the
consensus-columns work above.

### Limit sequences per family (`--max-seqs N`)

Dfam seeds have up to 500 sequences each. Keep the first N, or a random N
(would need a `--seed` for repeatable output). Taking the first N can be
done while reading; a random N needs reservoir sampling or buffering.

### Write each record's metadata to a table (`--meta families.tsv`)

One row per record: ID, TP (classification), sequence count, the `**`
source line, and whether it was kept. Handy for seeing which `TP` values
exist before choosing `--where` conditions. Can be written while reading.

### Windows-safe file names

IDs are made safe for file names by replacing `/`, `\`, control
characters, and leading dots. Windows also forbids `: * ? " < > |` and
reserved names such as `CON` and `NUL`, so an ID containing those would
fail to write there. Replace them too, on every platform so output names
don't depend on the OS.

## Rejected

### Interleaved (multi-block) Stockholm input

Stockholm allows one alignment to be split into blocks separated by blank
lines, with each sequence's row continued in each block. The tool writes
each block's line as its own FASTA entry, so such input gives fragmented
output with a 0 exit status.

Not supported because it's an edge case that knowledgeable users can fix
beforehand. Dfam seeds are one line per sequence. The likely source of
blocked files is HMMER's own output: `hmmalign` (HMMER 3.4) writes
200-column blocks by default, and that output also has no `#=GF ID`, so
the tool rejects it anyway. Convert such files first with:

```
esl-reformat pfam in.stk > out.stk
```

and add a `#=GF ID` line.
