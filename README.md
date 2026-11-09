# Tinta

Editor LaTeX local, colaborativo y open source. Un solo binario (Windows y macOS) que sirve
un editor web en `http://127.0.0.1:4646`, compila con [Tectonic](https://tectonic-typesetting.github.io)
y permite invitar a otra persona mediante un Cloudflare Quick Tunnel.

> Estado: en desarrollo (fase 1 de 5). La documentación completa llegará con las fases siguientes.

## Compilar desde el código

```sh
cd web && npm ci && npm run build && cd ..
cargo build --release
./target/release/tinta open
```

Requisitos: Rust estable, Node 20+, `tectonic` en el PATH (`scoop install tectonic` / `brew install tectonic`).

## Licencia

MIT
