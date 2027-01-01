# AGENTS.md

Rules and conventions for contributing to and maintaining this repository.

## Language

- All documentation, templates, commit messages, and notes must be written in **English**.

## Project Scope

- The project aims to generate highlight videos from Le Mans Ultimate (LMU) racing data.
- The backend has a minimal **Rust** prototype. The full highlight pipeline is not implemented yet.
- All build and development tooling must run through `make`. Build commands run in Docker as documented in [Build Tooling](docs/build.md).
- Keep documentation aligned with the actual implementation status.

## Documentation

- Follow the structure and conventions of the existing documents.
- Do not invent commands, dependencies, configuration formats, or behaviors that have not been validated.
- Update documentation when project behavior or conventions change.

## Git Workflow

- Follow [Git Workflow & Rules](docs/git-workflow.md).
- Use `main` as the source of truth and create short-lived work branches.
- Use Conventional Commits for commit messages.
- After the initial repository commit, do not commit directly to `main`; use a pull request and a merge commit.
- Never force-push to `main` or shared/release branches.

## Verification

- Run the relevant tests and checks before submitting changes.
