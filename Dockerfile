FROM node:24-alpine AS web
WORKDIR /web
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY frontend/ ./
RUN npm run build

FROM rust:1-slim-bookworm AS server
WORKDIR /app
# Build dependencies in their own layer so code changes rebuild quickly.
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release --locked
COPY backend/ ./
RUN touch src/main.rs && cargo build --release --locked

FROM debian:bookworm-slim
COPY --from=server /app/target/release/tienlen /usr/local/bin/tienlen
COPY --from=web /web/dist /srv/web
ENV STATIC_DIR=/srv/web
USER nobody
EXPOSE 3000
CMD ["tienlen"]
