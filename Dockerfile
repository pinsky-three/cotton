FROM rust:1.100.0-bookworm AS build
RUN rustup target add wasm32-unknown-unknown
WORKDIR /cotton
COPY web/Cargo.toml web/Cargo.lock web/
COPY src/ src/
COPY web/*.rs web/
RUN cargo build --manifest-path web/Cargo.toml --locked --release --target wasm32-unknown-unknown

FROM caddy:2-alpine
COPY Caddyfile /etc/caddy/Caddyfile
COPY --from=build /cotton/web/target/wasm32-unknown-unknown/release/cotton_web.wasm /srv/cotton.wasm
COPY src/gpu/cotton.wgsl src/gpu/works/print.wgsl LICENSE LICENSES.md /srv/
COPY web/static/ /srv/
ENV XDG_DATA_HOME=/tmp
USER 10001:10001
EXPOSE 8080
