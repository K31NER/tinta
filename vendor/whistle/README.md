# Motor de Whistle (dictado por voz)

`libneedle3-windows-x86_64.dll` es el motor nativo de [Whistle](https://cactuscompute.com/blog/whistle)
de Cactus Compute, versión 3.1.0, sacado sin cambios del paquete oficial
`cactus_needle-3.1.0-py3-none-win_amd64.whl` (repositorio `Cactus-Compute/needle3` en Hugging Face,
revisión `d6c7d6a2e9`, archivo `needle/libneedle3.dll`). Licencia Apache-2.0 (ver `LICENSE`).

SHA-256: `de2e2c39cd311fbd9971fad4736abc329ed970653674c203e149c4ef27fd1c62`

Tinta lo lleva dentro del ejecutable y lo escribe en su carpeta de datos al dictar por primera vez.
Los pesos del modelo (`whistle.cact`, 17 MB) no se incluyen: se descargan la primera vez
(revisión fija y SHA-256 comprobado) o se reutilizan de `~/.cache/cactus-needle` si ya están.
