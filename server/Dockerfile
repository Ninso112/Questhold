# SPDX-FileCopyrightText: 2026 Questhold contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# Build stage: static musl binary.
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY .sqlx ./.sqlx
COPY migrations ./migrations
COPY locales ./locales
COPY prompts ./prompts
COPY styles ./styles
COPY src ./src
ENV SQLX_OFFLINE=true
RUN cargo build --release --locked && mkdir /data

# Runtime stage: no shell, no package manager, non-root user.
FROM gcr.io/distroless/static-debian12:nonroot
COPY --from=build /src/target/release/questhold-server /usr/local/bin/questhold-server
COPY --from=build --chown=65532:65532 /data /data
ENV QUESTHOLD_BIND=0.0.0.0:8080 \
    QUESTHOLD_DATABASE_URL=sqlite:///data/questhold.db
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/questhold-server"]
