# LMU Race Highlight Automation

This repository is intended to contain tools for automatically generating
highlight videos from Le Mans Ultimate (LMU) racing data.

## Status

The repository contains a minimal **Rust** prototype with a systray icon, a
local HTTP server, a static page, `GET /api/v1/status`, and a replay browser.
The LMU event detection, timeline, OBS, and FFmpeg pipeline is not implemented
yet.

## Systray

The Windows executable runs without a console. The tray icon provides a
checkered-flag logo and a menu with **Open** to open the local web page,
**GitHub** to open the repository, and **Quit** to stop the application.

## Panic logs

Rust panics are appended to `lmu-highlights-panic.log` next to the executable.
Each entry contains the panic message, source location, and a captured
backtrace. If the executable path is unavailable, the log is written to the
current directory. The log file is ignored by Git.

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
|   |-- dependabot.yml
|   |-- rulesets/
|   |   `-- main.json
|   `-- workflows/
|       |-- ci.yml
|       `-- release.yml
|-- docs/
|   |-- build.md
|   `-- git-workflow.md
|-- src/
|   `-- main.rs
|-- static/
|   `-- index.html
|-- .dockerignore
|-- .gitignore
|-- AGENTS.md
|-- Cargo.lock
|-- Cargo.toml
|-- config.toml.example
|-- CONTRIBUTING.md
|-- Dockerfile
|-- LICENSE
|-- Makefile
`-- README.md
```

- `.github/`: GitHub issue and pull request templates, branch protection ruleset configuration, CI and release workflows, and Dependabot configuration.
- `docs/`: build tooling and Git workflow documentation.
- `src/`: Rust prototype entry point.
- `static/`: static web page served by the backend.
- `Makefile` and `Dockerfile`: Dockerized build tooling.
- `Cargo.toml` and `Cargo.lock`: Rust package manifest and lockfile.
- `config.toml.example`: example HTTP server configuration.
- `AGENTS.md`: conventions for coding agents working in this repository.
- `CONTRIBUTING.md`: contribution guidelines.
- `LICENSE`: MIT license.

## Development

All build and development commands run through `make` in Docker. See
[Build Tooling](docs/build.md) for the available commands and rules.

```bash
make build
make test
make coverage
make clippy
```

To generate the HTML coverage report, run `make coverage` and open
`target/llvm-cov/html/index.html`.

To prepare the Windows x86_64 package, run `make package-windows`. The archive
is created at `target/lmu-highlights-windows-x86_64.zip`.

## Configuration

The local HTTP server listens on `127.0.0.1` and uses port `43970` by default.
The optional `config.toml` file can override the local server and LMU connection:

```toml
port = 43970

[lmu]
host = "127.0.0.1"
port = 6397
```

For development, copy `config.toml.example` to `config.toml` in the repository
root to customize these values. For the Windows package, copy the example next to
`lmu-highlights.exe` if you want to override the defaults. The archive contains
only the example file and does not overwrite an existing `config.toml`. The
application looks next to the executable first, then in the current directory.
If no file is found, the default ports are used.

## LMU connection status

The backend checks `GET /navigation/state` on the LMU REST API every second.
The web page displays the connection status and the returned `navigationState`:

- **Red**: the LMU REST TCP connection is unavailable.
- **Orange**: the TCP connection works, but the navigation request fails or returns
  an unusable response.
- **Green**: the navigation request returns `200 OK` with a valid `navigationState`.

The current status is also available at `GET /api/v1/lmu/status`.

## Replay browser

The web page lists replays returned by LMU's `GET /rest/watch/replays` endpoint.
It can filter by circuit, session, and event type, and sort by date with the
newest first by default. Circuit names are mapped from replay `sceneDesc`
values to `properTrackName` values from `GET /rest/sessions/getTracksAll`;
the raw scene identifier is retained when a mapping is unavailable. Replays
with missing metadata are still listed with empty metadata fields.

The backend exposes `GET /api/v1/replays` with optional `circuit`, `session`,
`eventType`, and `sort` (`date_desc` or `date_asc`) query parameters. Selecting
a replay and choosing **Load selected replay in LMU** first checks the current
navigation state. If LMU is not on `NAV_MAIN_MENU`, a warning asks for
confirmation to quit the current session. The confirmed request uses
`POST /api/v1/replays/{id}/load?returnToMenu=true`; the backend calls
`POST /navigation/action/NAV_TO_MAIN_MENU` with a JSON `{}` body and waits for
`NAV_MAIN_MENU` with `GSTATE_SETUP` before calling LMU's
`GET /rest/watch/play/{id}`. If LMU is
already on the main menu, no navigation action is sent. The backend returns
`202 Accepted` with a `requested` status after requesting playback. The integer
returned by LMU is not interpreted as a proven playback-success code. The button
is disabled while the
backend polls `GET /api/v1/replays/status` once per second. Optional `track` and
`session` query parameters identify the requested replay. The status becomes
`ready` only when LMU reports an active replay, `GSTATE_DYN`,
`SETTING_REPLAY_PLAYBACK`, and non-empty session information matching that
replay. Loading progress is exposed through `loadingStatus.loading` and
`percentage`; transient LMU errors are retried, with a three-minute timeout in the
web interface. Returning to the main menu has its own 60-second backend timeout.

## License

This project is licensed under the [MIT License](LICENSE).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the
[Git workflow](docs/git-workflow.md).
