# rust:1.99 with rustfmt and clippy, for run.sh.
FROM rust:1.99
RUN rustup component add rustfmt clippy
