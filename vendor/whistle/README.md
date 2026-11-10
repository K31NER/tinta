# Motor de Whistle (dictado por voz)

Los tres binarios son de la versión 3.1.0, sacados sin cambios de los paquetes oficiales (repositorio `Cactus-Compute/needle3` en Hugging Face, revisión `d6c7d6a2e9`, archivo `needle/libneedle3.*` de cada `.whl`):

| Archivo | Paquete | SHA-256 |
|---|---|---|
| `libneedle3-windows-x86_64.dll` | `win_amd64` | `de2e2c39cd311fbd9971fad4736abc329ed970653674c203e149c4ef27fd1c62` |
| `libneedle3-macos-arm64.dylib` | `macosx_11_0_arm64` | `6c3d79e04c48656b275feb9b4157b43fc20a6efbb5993d0aff9e6414eaef21be` |
| `libneedle3-macos-x86_64.dylib` | `macosx_11_0_x86_64` | `e5077b70576281ca39c08acd07e30e819ec61d74df4d3193b9a92c225e4f7cab` |

`libneedle3-windows-x86_64.dll` es el motor nativo de [Whistle](https://cactuscompute.com/blog/whistle)
de Cactus Compute, versión 3.1.0, sacado sin cambios del paquete oficial
`cactus_needle-3.1.0-py3-none-win_amd64.whl` (repositorio `Cactus-Compute/needle3` en Hugging Face,
revisión `d6c7d6a2e9`, archivo `needle/libneedle3.dll`). Licencia Apache-2.0 (ver `LICENSE`).

SHA-256: `de2e2c39cd311fbd9971fad4736abc329ed970653674c203e149c4ef27fd1c62`

Tinta lo lleva dentro del ejecutable y lo escribe en su carpeta de datos al dictar por primera vez.
Los pesos del modelo (`whistle.cact`, 17 MB) no se incluyen: se descargan la primera vez
(revisión fija y SHA-256 comprobado) o se reutilizan de `~/.cache/cactus-needle` si ya están.
