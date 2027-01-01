FROM rust:1.93-bookworm

RUN rustup component add rustfmt clippy

WORKDIR /workspace
