#!/bin/sh
# Runs a command in rust:1.99 with rustfmt and clippy (see Dockerfile), keeping the cargo cache in
# .cargo-docker. Pass database URLs with DATABASE_ENV="-e NAME=value ...".
docker build -q -t laravel-nestedset-dev "$(dirname "$0")" >/dev/null || exit 1
exec docker run --rm -u "$(id -u):$(id -g)" -v "$PWD":/app -w /app \
    -e CARGO_HOME=/app/.cargo-docker --network host \
    ${DATABASE_ENV:-} laravel-nestedset-dev "$@"
