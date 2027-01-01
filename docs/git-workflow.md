# Git Workflow & Rules

This repository follows the [Conventional Commits v1.0.0](https://www.conventionalcommits.org/) specification.

## 1. Branch Naming

`main` is the single source of truth and must always remain in a deployable, "Done" state.

Create short-lived branches from `main` using `<type>/<short-description>`:

- `feat/<name>` - New feature (for example, `feat/event-detection`)
- `fix/<name>` - Bug fix (for example, `fix/replay-capture`)
- `docs/<name>` - Documentation changes only (for example, `docs/update-workflow`)
- `refactor/<name>` - Code restructuring without changing behavior
- `test/<name>` - Adding or updating tests
- `chore/<name>` - Tooling, dependencies, or CI configuration

Rules:

- Use lowercase letters and hyphens only (`kebab-case`).
- After the initial repository commit, never commit directly to `main`.
- Delete branches after they are merged into `main`.

## 2. Commit Message Format

Every commit message must follow this structure:

```text
<type>[optional scope]: <description>

[optional body]

[optional footer(s)]
```

## 3. Tagging Commands & Rules

Always use **annotated tags** (`-a`) so Git records who created the release, when, and why.
Use semantic versioning for release tags.

```bash
git tag -a v0.1.0 -m "Release v0.1.0"
git push origin v0.1.0
```

Tags matching `v*` trigger the release workflow. It runs the build, test,
Clippy, and formatting checks, then prepares and uploads the Windows x86_64
ZIP package.

## 4. Release Branch Lifecycle (`release/vX.Y.Z`)

Use a temporary release branch when a release candidate requires final QA validation or stabilization.

1. Create `release/vX.Y.Z` from `main`.
2. Apply only release fixes or validation changes on that branch.
3. Merge the release branch into `main` with a merge commit.
4. Create an annotated tag for the release.

## 5. Repository Protection & Merge Rules

- **No force push:** Never force-push (`git push --force` or `--force-with-lease`) to `main` or any shared/release branch.
- **No direct commits to `main`:** After the initial repository commit, all changes must go through a pull request from a work branch.
- **Merge with commit (`--no-ff`):** Always merge into `main` using a merge commit so the branch history and integration point remain visible.
