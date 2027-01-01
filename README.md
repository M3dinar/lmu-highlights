# LMU Race Highlight Automation

This repository is intended to contain tools for automatically generating
highlight videos from Le Mans Ultimate (LMU) racing data.

## Status

The project is currently in the planning stage. The backend will be implemented
in **Rust**. Implementation details, dependencies, commands, and configuration
formats will be documented as they are defined.

## Planned workflow

1. **Event Detection**: Parse LMU event logs (DNF, crashes, battles, starts,
   finishes, etc.) to create a timeline of key moments.
2. **Timeline Construction**: Let the user review detected events and adjust a
   script defining which events appear in the final highlight video, including
   optional driver-focused snippets and camera angles.
3. **Video Capture and Processing**: Use the LMU replay system and OBS to record
   selected segments, then cut, merge, and encode them into a final clip.

## Repository Structure

The current repository layout is:

```text
.
|-- .github/
|   |-- ISSUE_TEMPLATE.md
|   |-- PULL_REQUEST_TEMPLATE.md
|   `-- rulesets/
|       `-- main.json
|-- docs/
|   `-- git-workflow.md
|-- .gitignore
|-- AGENTS.md
|-- CONTRIBUTING.md
|-- LICENSE
`-- README.md
```

- `.github/`: GitHub issue and pull request templates, plus the branch protection ruleset configuration.
- `docs/`: project documentation, including the Git workflow.
- `AGENTS.md`: conventions for coding agents working in this repository.
- `CONTRIBUTING.md`: contribution guidelines.
- `.gitignore`: files and directories excluded from Git.
- `LICENSE`: MIT license.

The Rust source layout will be added here when the implementation starts.

## License

This project is licensed under the [MIT License](LICENSE).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the
[Git workflow](docs/git-workflow.md).
