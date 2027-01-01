FROM rust:1.93-bookworm

RUN rustup component add rustfmt clippy \
    && cargo install cargo-llvm-cov --locked

WORKDIR /workspace
