# Plan 005: CI checks the minimum Rust version without running every test twice

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat f1a2ec2..HEAD -- .github/workflows/ci.yml CLAUDE.md CONTRIBUTING.md`
> If any in-scope file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: dx
- **Planned at**: commit `f1a2ec2`, 2026-12-15

## Why this matters

Every push runs the full Rust test suite twice: once on stable in the `rust` job and again on Rust 1.91 (the minimum supported version) in the `msrv` job, each with its own cache and a full compile of bundled SQLite. The MSRV job exists to prove the code *builds* on 1.91; behaviour differences between compiler versions are very unlikely. `cargo check` with all targets proves that in a fraction of the time.

## Current state

`.github/workflows/ci.yml:40-41` (in job `rust`):

```yaml
      - name: Test
        run: cargo test --workspace --locked
```

`.github/workflows/ci.yml:49-61`:

```yaml
  msrv:
    name: Minimum supported Rust (1.91)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v6

      - uses: dtolnay/rust-toolchain@1.91

      - uses: Swatinem/rust-cache@v2

      - name: Test on 1.91
        run: cargo test --workspace --locked
```

`CLAUDE.md` lists `cargo +1.91 test --workspace    # same tests on the minimum Rust version` under Commands; local runs can stay as they are.

## Commands you will need

| Purpose | Command | Expected |
|---|---|---|
| Check locally on 1.91 | `cargo +1.91 check --workspace --all-targets --locked` | exit 0 (if 1.91 is installed; otherwise skip and say so) |
| YAML sanity | `python3 -c "import yaml,sys; yaml.safe_load(open('.github/workflows/ci.yml'))"` | no output, exit 0 |

## Scope

**In scope**: `.github/workflows/ci.yml` (the `msrv` job only), and `docs/SYSTEMS.md` line 68 only (it says CI runs "tests on stable and 1.91"; `CLAUDE.md` requires SYSTEMS.md to follow build changes).

**Out of scope**: the `rust`, `android` and release jobs; `CLAUDE.md` (local developers may still run the full suite on 1.91).

## Git workflow

- Branch: `advisor/005-lighter-msrv-ci-job`
- Commit: `ci: check the minimum Rust version instead of testing twice`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Replace the test step

Change the last step of the `msrv` job to:

```yaml
      # Proves the code builds on 1.91; the tests run once, on stable.
      - name: Check on 1.91
        run: cargo check --workspace --all-targets --locked
```

**Verify**: the YAML sanity command exits 0; `grep -n "cargo test" .github/workflows/ci.yml` → exactly one match (the `rust` job).

### Step 2: Update the build description

In `docs/SYSTEMS.md:68`, change "tests on stable and 1.91" to "tests on stable, a build check on 1.91". Change nothing else in that file.

**Verify**: `grep -n "1.91" docs/SYSTEMS.md` → line 68 reads "tests on stable, a build check on 1.91".

## Test plan

None locally beyond the commands above. After the operator pushes, the "Minimum supported Rust (1.91)" job must be green and noticeably shorter than the `rust` job.

## Done criteria

- [ ] YAML parses
- [ ] `grep -c "cargo test --workspace" .github/workflows/ci.yml` → `1`
- [ ] `grep -n "cargo check --workspace --all-targets --locked" .github/workflows/ci.yml` → one match in the `msrv` job
- [ ] `git status --short` lists only `ci.yml` and `docs/SYSTEMS.md` (and `plans/README.md`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- The `msrv` job has other steps than shown (the file changed).
- A doc other than `docs/SYSTEMS.md:68` promises that tests run on 1.91 in CI (`grep -rn "1.91" README.md CONTRIBUTING.md docs/`) — report the lines instead of editing them.

## Maintenance notes

- If a test ever depends on compiler behaviour (e.g. float formatting), run the MSRV tests on a schedule instead of every push.
