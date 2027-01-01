# Build Tooling

All build and development commands must run through `make`. Do not invoke
`cargo`, `rustfmt`, or `clippy` directly on the host.

## Prerequisites

- Docker with permission to build images and run containers.
- Make.

## Build image

The `Dockerfile` defines the Rust 1.101 toolchain on Debian Trixie with
binutils 2.44 and installs `rustfmt`, `clippy`, `cargo-llvm-cov`, the Windows
GNU target, MinGW, and `zip`. The
repository is mounted at `/workspace` when a container runs; source files are
not copied into the image.

Create the image with:

```bash
make image
```

## Commands

| Command | Purpose |
| --- | --- |
| `make build` | Compile the project in Docker. |
| `make test` | Run the Rust tests in Docker. |
| `make coverage` | Generate the HTML code coverage report in `target/llvm-cov/html`. |
| `make fmt` | Check Rust formatting without changing files. |
| `make format` | Apply Rust formatting in Docker. |
| `make clippy` | Run Clippy with warnings treated as errors. |
| `make build-windows` | Cross-compile the release executable for Windows x86_64. |
| `make package-windows` | Build and package the Windows x86_64 ZIP archive. |
| `make clean` | Remove Cargo build artifacts in the mounted workspace. |
| `make shell` | Open a shell in the build environment. |

## Rules

- Use `make format` to apply formatting and `make fmt` to verify it.
- Run `make test` and `make clippy` before submitting changes.
- Generated Cargo artifacts are stored in `target/` and must not be committed.
- The systray application targets Windows. Docker validation covers compilation
  and tests on Linux; systray behavior must also be tested on Windows.

## Windows packages

Run `make package-windows` to create `target/lmu-highlights-windows-x86_64.zip`.
The archive contains `lmu-highlights.exe`, `README.md`, `LICENSE`, and
`config.toml.example`. It does not contain `config.toml`, so unpacking it does
not overwrite an existing configuration.

## GitHub Actions

The CI workflow runs on pull requests. It executes the following command on
`ubuntu-26.04`:

```bash
make build test clippy fmt
```

This uses the same Dockerfile and Make targets as local development. The workflow
checks compilation, tests, Clippy with warnings treated as errors, and formatting.
