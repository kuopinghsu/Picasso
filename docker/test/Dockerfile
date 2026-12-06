# Ubuntu 22.04 with the libraries the Linux test job in
# .github/workflows/ci.yml installs, so `make docker-test` runs the tests
# on Linux with only Docker. The hosted runner already has a C compiler
# and git; this image installs those too.
FROM ubuntu:22.04

ARG DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential ca-certificates curl git pkg-config \
        libasound2-dev libxkbcommon-dev libgl1-mesa-dev \
    && rm -rf /var/lib/apt/lists/*

# Rust RUST_VERSION, readable by any user, since on Linux the tests run as
# the person who started them. It has no default here, so the version lives
# only in the Makefile, which passes it and tags the image with it; a cached
# image never keeps an older toolchain. CARGO_HOME is set again at run time
# to a folder the build can write (the registry cache); the tools stay here
# on PATH.
ARG RUST_VERSION
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH
RUN test -n "$RUST_VERSION" || { echo "Pass --build-arg RUST_VERSION=..., as make docker-test does" >&2; exit 1; } \
    && curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain "$RUST_VERSION" --no-modify-path \
    && chmod -R a+rX /usr/local/rustup /usr/local/cargo \
    && rustc --version

# build.rs asks git for the commit; the mounted checkout belongs to another user.
RUN git config --system --add safe.directory '*'

WORKDIR /work
