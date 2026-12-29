# Build environment for the SolidCraft plugin (wasm32 component).
# Versions follow SolidCraft's rust-toolchain.toml and its wit-component 0.254.
FROM rust:1.100.1-slim-bookworm
RUN rustup target add wasm32-unknown-unknown \
 && rustup component add clippy rustfmt \
 && cargo install wasm-tools --version 1.254.0 --locked \
 && rm -rf /usr/local/cargo/registry
WORKDIR /work
