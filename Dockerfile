FROM rust:1.101-bookworm

RUN apt-get update \
    && apt-get install -y --no-install-recommends gcc-mingw-w64-x86-64 zip \
    && rm -rf /var/lib/apt/lists/*

RUN rustup component add rustfmt clippy \
    && rustup target add x86_64-pc-windows-gnu \
    && cargo install cargo-llvm-cov --locked

WORKDIR /workspace
