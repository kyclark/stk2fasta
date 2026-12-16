# Releasing stk2fasta

stk2fasta is published on crates.io (`cargo install stk2fasta`), with prebuilt
binaries on each GitHub release for people without Rust. Pushing a
`vX.Y.Z` tag runs `.github/workflows/release.yml`, which:

1. checks that the tag matches the version in `Cargo.toml` and that
   `CHANGELOG.md` has an entry for it (`.github/check-version.sh`),
2. runs CI (`ci.yml`: formatting, tests, clippy, and `cargo install
   --locked` on Linux and Windows; macOS is left out here because its
   runners are often scarce, but CI tests it on every push and pull
   request, so check that `main` passed on macOS before tagging),
3. publishes to crates.io,
4. creates the GitHub release, with notes copied from `CHANGELOG.md`,
   and attaches binaries for Linux (x86_64), macOS (Intel and Apple
   Silicon), and Windows (x86_64).

Each step runs only if the ones before it succeed, so a failed check
or test publishes nothing. Commits to `main` publish nothing.

## One-time setup: crates.io trusted publishing

The first version (0.1.0) must be published by hand, because trusted
publishing is configured on the crate's crates.io page, which doesn't
exist until the crate does:

1. Tag and push: `git tag -a v0.1.0 -m "Release stk2fasta version 0.1.0"`
   and `git push origin main v0.1.0`. This starts `release.yml`. Its
   check and CI jobs show whether the release is sound, but its publish
   job fails (no crate or trusted publisher yet). That failure is
   expected, and nothing is published.
2. When the CI jobs pass, publish from a clean checkout of the tag with
   your own crates.io API token: `cargo publish --locked`.
3. Add the trusted publisher below.
4. Make the GitHub release and binaries:
   `gh workflow run github-release.yml -f tag=v0.1.0`.

Later versions follow the release steps below.

The workflow has no stored crates.io token. It uses trusted publishing:
crates.io accepts a short-lived token from GitHub for this repository
and workflow only. On crates.io, open stk2fasta → Settings → Trusted
Publishing, and add a GitHub publisher with:

- Repository owner: `kyclark`
- Repository name: `stk2fasta`
- Workflow filename: `release.yml`
- Environment: `release`

Renaming the workflow file or the environment breaks publishing until
this entry is updated.

## Release steps

1. Make sure CI passed on `main`.
2. Bump `version` in `Cargo.toml` (e.g., `0.1.1`), then run `cargo build`
   so `Cargo.lock` picks up the new version. `Cargo.lock` is committed
   and published, so `cargo install stk2fasta` uses exactly the tested
   dependency versions.
3. Add a `## [0.1.1] - YYYY-MM-DD` section to the top of `CHANGELOG.md`.
4. Check, commit, tag, and push:
   ```
   .github/check-version.sh 0.1.1
   git commit -am "Bump version to 0.1.1"
   git tag -a v0.1.1 -m "Release stk2fasta version 0.1.1"
   git push origin main v0.1.1
   ```
   Or make the version bump in a pull request, merge it, and then tag
   `main`.
5. Watch the run at https://github.com/kyclark/stk2fasta/actions (or
   `gh run list`). When it succeeds, https://crates.io/crates/stk2fasta shows
   the new version, and the GitHub release has four binaries attached.
6. Check what users get: `cargo install stk2fasta` and `stk2fasta --version`.

## A tag without a GitHub release

`github-release.yml` creates the GitHub release and attaches the
binaries; `release.yml` runs it for each new tag. For a tag that has no
GitHub release (such as v0.1.0, published by hand), run it by hand. It
builds from the tag and takes the notes from that tag's `CHANGELOG.md`:

```
gh workflow run github-release.yml -f tag=v0.1.0
```

It fails if the release already exists; delete that release first to
remake it.

## If something goes wrong

- **A version can never be re-uploaded to crates.io**, even if yanked.
  Fix the problem and release the next version. A broken version can
  be yanked (`cargo yank --version X.Y.Z`, or on crates.io under the
  crate's versions) so new installs skip it. `cargo yank` needs an API
  token with the yank scope; a publish-only token is refused.
- **The check fails** (tag does not match): delete the tag, fix
  `Cargo.toml` or `CHANGELOG.md`, and tag again. Nothing was published.
  ```
  git tag -d v0.1.1 && git push origin :refs/tags/v0.1.1
  ```
- **macOS jobs cancelled with "not acquired by Runner ... capacity
  constraints"**: GitHub had no macOS runner free. Re-run only the
  failed jobs; the rest continues once they pass:
  ```
  gh run rerun <run-id> --failed
  ```
- **Publishing fails with an authentication error**: check the trusted
  publisher entry above.
- **Publishing succeeded but the GitHub release or a binary failed**:
  re-run the failed jobs.
- **Publishing by hand**: `cargo publish` still works from a clean
  checkout of the tag, with your own crates.io token. The publish job
  skips a version that is already on crates.io, so re-running the
  release afterward (`gh run rerun <run-id> --failed`) still makes the
  GitHub release.
