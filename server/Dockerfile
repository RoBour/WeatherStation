# Időjárás-állomás szerver konténer-image-ként (az InternetMonitor Agent mintájára).
#
# Építés a server mappából (vagy: scripts/docker-image.ps1):
#   docker build --build-arg VERSION=0.1.0 -t weatherstation-server:latest .
#
# A szerver statikus program, így az image semmi mást nem tartalmaz: nincs shell,
# csomagkezelő, C-könyvtár. Nem root felhasználóként fut (UID 65532).

FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p ws-server \
 && mkdir -p /rootfs/data \
 && cp target/release/ws-server /rootfs/ws-server \
 && chown 65532:65532 /rootfs/data

FROM scratch
ARG VERSION=dev
LABEL org.opencontainers.image.title="Időjárás-állomás szerver" \
      org.opencontainers.image.description="Fogadja az ESP32 állomás méréseit, és webes felületen mutatja." \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.source="https://github.com/RoBour/WeatherStation"
COPY --from=build /rootfs/ /
ENV WS_DATA_DIR=/data \
    WS_BIND=0.0.0.0:8090
USER 65532:65532
VOLUME ["/data"]
EXPOSE 8090
ENTRYPOINT ["/ws-server"]
