# Tinta

Editor LaTeX **local, colaborativo y open source**. Es un único programa para Windows y macOS que:

- abre un editor en el navegador (`http://127.0.0.1:4646`) con resaltado de LaTeX y vista previa del PDF;
- compila con [Tectonic](https://tectonic-typesetting.github.io) cada vez que guardas, sin instalar una distribución TeX completa;
- te deja **invitar a otra persona** con un enlace temporal: los dos editáis a la vez y veis el cursor del otro;
- guarda todo en carpetas normales de tu disco, así que puedes editar los mismos archivos con otras herramientas (VS Code, Claude Code, git…) y Tinta incorpora los cambios sin perder lo que estéis escribiendo.

Tus documentos no salen de tu ordenador salvo mientras haya una invitación activa, y en ese caso solo el proyecto al que invitaste.

---

## Requisitos

| Programa | Para qué | Windows | macOS |
|---|---|---|---|
| **tectonic** | compilar el LaTeX (obligatorio) | `scoop install tectonic` o `winget install TectonicTypesetting.Tectonic` | `brew install tectonic` |
| **cloudflared** | invitar a otra persona (opcional) | `winget install Cloudflare.cloudflared` o `scoop install cloudflared` | `brew install cloudflared` |

Al arrancar, Tinta comprueba que estén en el `PATH` y, si falta alguno, te dice cómo instalarlo. Sin `cloudflared` todo funciona salvo el botón **Invitar**.

La primera compilación tarda un poco más: Tectonic descarga una sola vez los paquetes de LaTeX que necesita y los guarda en caché.

## Instalación

Tinta viene de dos formas, con exactamente el mismo editor:

- **App de escritorio**, recomendada: se abre en su propia ventana, sin navegador ni terminal. Al cerrar la ventana se guarda todo y se cierran el túnel y las invitaciones.
- **Programa de terminal** (`tinta`): abre el editor en tu navegador y se cierra con Ctrl+C. Es útil para scripts o si prefieres el navegador.

### App de escritorio

Descarga el instalador de tu sistema desde **Releases**, o desde los artefactos de *Actions*:

- **Windows:** `Tinta_x.y.z_x64-setup.exe`, que se instala solo para tu usuario y sin permisos de administrador (también hay un `.msi`).
- **macOS:** `Tinta_macos-arm64.dmg` (Apple Silicon) o `Tinta_macos-x64.dmg` (Intel). Arrastra **Tinta** a *Aplicaciones* y, como la app no está firmada, ejecuta una vez:

  ```sh
  xattr -dr com.apple.quarantine /Applications/Tinta.app
  ```

La app no lleva un navegador dentro: usa el motor web del sistema, que es **WebView2** en Windows (ya viene con Windows 10 y 11) y **WebKit** en macOS. Por eso el instalador ocupa unos 4 MB.

Sigue necesitando `tectonic`, y `cloudflared` para invitar (ver *Requisitos*). En macOS, la app los busca también en las carpetas de Homebrew (`/opt/homebrew/bin` y `/usr/local/bin`).

- **Si abres la app dos veces,** se enfoca la ventana que ya estaba abierta.
- **Si el puerto 4646 está ocupado** (por ejemplo, porque `tinta` está abierto en una terminal), la app usa el siguiente puerto libre.
- **El botón de descargar** guarda el PDF en tu carpeta *Descargas* y lo abre.

### Programa de terminal: binario ya compilado

Descarga el paquete de tu sistema desde la página **Releases** del repositorio (o, si aún no hay release, desde los artefactos de la última ejecución de *Actions*):

- `tinta-windows-x64.zip`
- `tinta-macos-arm64.tar.gz` (Mac con Apple Silicon: M1, M2, M3…)
- `tinta-macos-x64.tar.gz` (Mac con Intel)

**Windows.** Descomprime el zip y pon `tinta.exe` en una carpeta que esté en el `PATH`; por ejemplo, `%USERPROFILE%\bin`. Si Windows SmartScreen avisa, pulsa *Más información* → *Ejecutar de todas formas*: el binario no está firmado.

**macOS.**

```sh
tar -xzf tinta-macos-arm64.tar.gz
cd tinta-macos-arm64
xattr -d com.apple.quarantine tinta   # el binario no está firmado; sin esto, Gatekeeper lo bloquea
sudo mv tinta /usr/local/bin/
```

### Compilar desde el código

Necesitas Rust estable (<https://rustup.rs>) y Node.js 20 o superior.

```sh
cd web && npm ci && npm run build && cd ..
cargo build --release
# el binario queda en target/release/tinta (o tinta.exe en Windows)

# App de escritorio e instaladores (en target/release/bundle/)
cd desktop && ../web/node_modules/.bin/tauri build
```

En macOS, la app de escritorio necesita las herramientas de línea de comandos de Xcode (`xcode-select --install`).

El frontend (CodeMirror, Yjs, PDF.js) se empaqueta dentro del binario: no se usa ningún CDN en tiempo de ejecución.

## Uso

```sh
tinta                  # igual que «tinta open»: arranca y abre el navegador
tinta open --no-browser
tinta new tesis        # crea ~/Tinta/tesis/main.tex con una plantilla
tinta list             # lista los proyectos
tinta config           # muestra la configuración efectiva y dónde está su archivo
tinta --dir D:\Latex --port 5000 open
```

Cada proyecto es una subcarpeta de `~/Tinta` (en Windows, `C:\Users\<tú>\Tinta`). El archivo principal es `main.tex`; si no existe, Tinta usa el primer `.tex` de la raíz (por orden alfabético) que contenga `\documentclass`.

En la pantalla de proyectos, pasa el ratón por una tarjeta para **renombrar** o **eliminar** el proyecto. Al eliminarlo, se mueve a la Papelera del sistema y puedes recuperarlo desde ahí. No se puede renombrar ni eliminar un proyecto mientras esté abierto en otra ventana o lo use un invitado; además, al hacerlo se revocan sus invitaciones.

Para **importar** un proyecto, pulsa *Importar* en la pantalla de proyectos (o arrastra los archivos a la página). Puedes elegir:

- un `.tex` suelto, junto con sus imágenes o su `.bib` si los seleccionas a la vez;
- un `.zip` con el proyecto entero, que es como exportan Overleaf y Prism (*Menú → Download → Source*). Si todo está dentro de una carpeta, se quita ese nivel.

Al importar un `.zip` se ignoran los archivos ocultos y se rechazan las rutas que intenten salir de la carpeta. Además, hay un límite de 5.000 archivos y 500 MB descomprimidos. El tamaño del archivo subido está limitado por `max_upload_mb`.

En la app de escritorio instalada, al pie de la pantalla de proyectos está **Desinstalar Tinta**. En Windows abre el desinstalador; en macOS mueve la app a la Papelera. Tus proyectos no se borran.

Pulsa **Ctrl+C** en la terminal (o cierra la ventana, en la app de escritorio) para cerrar Tinta. Al cerrarlo se guarda todo, se cierra el túnel y dejan de funcionar todos los enlaces de invitación.

### En el editor

| Acción | Cómo |
|---|---|
| Compilar ya | **Ctrl/Cmd+S** o el botón *Compilar* (también compila solo, poco después de dejar de escribir) |
| Ir del código al PDF | **Alt+Enter**, o el botón de la diana encima del PDF |
| Ir del PDF al código | **doble clic** en el PDF |
| Ir a un error | clic en el error, en el panel de debajo del PDF |
| Nueva carpeta | botón de carpeta del panel *Archivos* (p. ej. `figuras`); queda como **destino** |
| Elegir carpeta destino | clic en una carpeta: lo que crees o subas irá ahí (× para volver a la raíz) |
| Nuevo archivo | botón ➕ del panel *Archivos* (se crea en la carpeta destino) |
| Subir imágenes | botón ⬆ o arrastrarlas al panel *Archivos* (PNG, JPG, PDF, EPS); soltarlas **sobre una carpeta** las mete en ella |
| Citar o referenciar | escribe `\ref{` o `\cite{` y elige de la lista (etiquetas `\label` del proyecto y entradas de los `.bib`) |
| Moverse por el documento | panel *Esquema*: secciones en orden de lectura (sigue `\input`/`\include`); clic para saltar |
| Contar palabras | encima del PDF, junto al número de páginas (cuenta el texto del PDF compilado) |
| Ver el PDF en otra ventana | botón ↗ encima del PDF: lectura continua o **presentación** (una página a pantalla completa; ← → o clic para pasar, **P** cambia de modo, **F** pantalla completa). Se actualiza sola al compilar |
| Ocultar advertencias | *Ocultar advertencias* en el panel de debajo del PDF (los errores se siguen viendo; se recuerda) |
| Descargar el PDF | botón ⬇ encima del PDF |
| Cambiar tu nombre visible | clic en tu avatar (arriba a la derecha) |

Borrar o renombrar archivos se hace en el explorador o Finder: Tinta detecta el cambio.

### Herramientas (barra encima del código)

Las tres insertan su resultado **en el cursor** del archivo `.tex` abierto y, si hace falta, añaden el `\usepackage` necesario al preámbulo del archivo principal.

- **∑ Fórmula.** Paleta de plantillas (fracciones, raíces, sumatorias, integrales, matrices, casos…), letras griegas, operadores, conjuntos y ejemplos completos. Se escribe en LaTeX con **vista previa al momento** (KaTeX) y se inserta en línea (`$…# Tinta

Editor LaTeX **local, colaborativo y open source**. Es un único programa para Windows y macOS que:

- abre un editor en el navegador (`http://127.0.0.1:4646`) con resaltado de LaTeX y vista previa del PDF;
- compila con [Tectonic](https://tectonic-typesetting.github.io) cada vez que guardas, sin instalar una distribución TeX completa;
- te deja **invitar a otra persona** con un enlace temporal: los dos editáis a la vez y veis el cursor del otro;
- guarda todo en carpetas normales de tu disco, así que puedes editar los mismos archivos con otras herramientas (VS Code, Claude Code, git…) y Tinta incorpora los cambios sin perder lo que estéis escribiendo.

Tus documentos no salen de tu ordenador salvo mientras haya una invitación activa, y en ese caso solo el proyecto al que invitaste.

---

## Requisitos

| Programa | Para qué | Windows | macOS |
|---|---|---|---|
| **tectonic** | compilar el LaTeX (obligatorio) | `scoop install tectonic` o `winget install TectonicTypesetting.Tectonic` | `brew install tectonic` |
| **cloudflared** | invitar a otra persona (opcional) | `winget install Cloudflare.cloudflared` o `scoop install cloudflared` | `brew install cloudflared` |

Al arrancar, Tinta comprueba que estén en el `PATH` y, si falta alguno, te dice cómo instalarlo. Sin `cloudflared` todo funciona salvo el botón **Invitar**.

La primera compilación tarda un poco más: Tectonic descarga una sola vez los paquetes de LaTeX que necesita y los guarda en caché.

## Instalación

Tinta viene de dos formas, con exactamente el mismo editor:

- **App de escritorio**, recomendada: se abre en su propia ventana, sin navegador ni terminal. Al cerrar la ventana se guarda todo y se cierran el túnel y las invitaciones.
- **Programa de terminal** (`tinta`): abre el editor en tu navegador y se cierra con Ctrl+C. Es útil para scripts o si prefieres el navegador.

### App de escritorio

Descarga el instalador de tu sistema desde **Releases**, o desde los artefactos de *Actions*:

- **Windows:** `Tinta_x.y.z_x64-setup.exe`, que se instala solo para tu usuario y sin permisos de administrador (también hay un `.msi`).
- **macOS:** `Tinta_macos-arm64.dmg` (Apple Silicon) o `Tinta_macos-x64.dmg` (Intel). Arrastra **Tinta** a *Aplicaciones* y, como la app no está firmada, ejecuta una vez:

  ```sh
  xattr -dr com.apple.quarantine /Applications/Tinta.app
  ```

La app no lleva un navegador dentro: usa el motor web del sistema, que es **WebView2** en Windows (ya viene con Windows 10 y 11) y **WebKit** en macOS. Por eso el instalador ocupa unos 4 MB.

Sigue necesitando `tectonic`, y `cloudflared` para invitar (ver *Requisitos*). En macOS, la app los busca también en las carpetas de Homebrew (`/opt/homebrew/bin` y `/usr/local/bin`).

- **Si abres la app dos veces,** se enfoca la ventana que ya estaba abierta.
- **Si el puerto 4646 está ocupado** (por ejemplo, porque `tinta` está abierto en una terminal), la app usa el siguiente puerto libre.
- **El botón de descargar** guarda el PDF en tu carpeta *Descargas* y lo abre.

### Programa de terminal: binario ya compilado

Descarga el paquete de tu sistema desde la página **Releases** del repositorio (o, si aún no hay release, desde los artefactos de la última ejecución de *Actions*):

- `tinta-windows-x64.zip`
- `tinta-macos-arm64.tar.gz` (Mac con Apple Silicon: M1, M2, M3…)
- `tinta-macos-x64.tar.gz` (Mac con Intel)

**Windows.** Descomprime el zip y pon `tinta.exe` en una carpeta que esté en el `PATH`; por ejemplo, `%USERPROFILE%\bin`. Si Windows SmartScreen avisa, pulsa *Más información* → *Ejecutar de todas formas*: el binario no está firmado.

**macOS.**

```sh
tar -xzf tinta-macos-arm64.tar.gz
cd tinta-macos-arm64
xattr -d com.apple.quarantine tinta   # el binario no está firmado; sin esto, Gatekeeper lo bloquea
sudo mv tinta /usr/local/bin/
```

### Compilar desde el código

Necesitas Rust estable (<https://rustup.rs>) y Node.js 20 o superior.

```sh
cd web && npm ci && npm run build && cd ..
cargo build --release
# el binario queda en target/release/tinta (o tinta.exe en Windows)

# App de escritorio e instaladores (en target/release/bundle/)
cd desktop && ../web/node_modules/.bin/tauri build
```

En macOS, la app de escritorio necesita las herramientas de línea de comandos de Xcode (`xcode-select --install`).

El frontend (CodeMirror, Yjs, PDF.js) se empaqueta dentro del binario: no se usa ningún CDN en tiempo de ejecución.

## Uso

```sh
tinta                  # igual que «tinta open»: arranca y abre el navegador
tinta open --no-browser
tinta new tesis        # crea ~/Tinta/tesis/main.tex con una plantilla
tinta list             # lista los proyectos
tinta config           # muestra la configuración efectiva y dónde está su archivo
tinta --dir D:\Latex --port 5000 open
```

Cada proyecto es una subcarpeta de `~/Tinta` (en Windows, `C:\Users\<tú>\Tinta`). El archivo principal es `main.tex`; si no existe, Tinta usa el primer `.tex` de la raíz (por orden alfabético) que contenga `\documentclass`.

En la pantalla de proyectos, pasa el ratón por una tarjeta para **renombrar** o **eliminar** el proyecto. Al eliminarlo, se mueve a la Papelera del sistema y puedes recuperarlo desde ahí. No se puede renombrar ni eliminar un proyecto mientras esté abierto en otra ventana o lo use un invitado; además, al hacerlo se revocan sus invitaciones.

Para **importar** un proyecto, pulsa *Importar* en la pantalla de proyectos (o arrastra los archivos a la página). Puedes elegir:

- un `.tex` suelto, junto con sus imágenes o su `.bib` si los seleccionas a la vez;
- un `.zip` con el proyecto entero, que es como exportan Overleaf y Prism (*Menú → Download → Source*). Si todo está dentro de una carpeta, se quita ese nivel.

Al importar un `.zip` se ignoran los archivos ocultos y se rechazan las rutas que intenten salir de la carpeta. Además, hay un límite de 5.000 archivos y 500 MB descomprimidos. El tamaño del archivo subido está limitado por `max_upload_mb`.

En la app de escritorio instalada, al pie de la pantalla de proyectos está **Desinstalar Tinta**. En Windows abre el desinstalador; en macOS mueve la app a la Papelera. Tus proyectos no se borran.

Pulsa **Ctrl+C** en la terminal (o cierra la ventana, en la app de escritorio) para cerrar Tinta. Al cerrarlo se guarda todo, se cierra el túnel y dejan de funcionar todos los enlaces de invitación.

### En el editor

| Acción | Cómo |
|---|---|
| Compilar ya | **Ctrl/Cmd+S** o el botón *Compilar* (también compila solo, poco después de dejar de escribir) |
| Ir del código al PDF | **Alt+Enter**, o el botón de la diana encima del PDF |
| Ir del PDF al código | **doble clic** en el PDF |
| Ir a un error | clic en el error, en el panel de debajo del PDF |
| Nueva carpeta | botón de carpeta del panel *Archivos* (p. ej. `figuras`); queda como **destino** |
| Elegir carpeta destino | clic en una carpeta: lo que crees o subas irá ahí (× para volver a la raíz) |
| Nuevo archivo | botón ➕ del panel *Archivos* (se crea en la carpeta destino) |
| Subir imágenes | botón ⬆ o arrastrarlas al panel *Archivos* (PNG, JPG, PDF, EPS); soltarlas **sobre una carpeta** las mete en ella |
| Citar o referenciar | escribe `\ref{` o `\cite{` y elige de la lista (etiquetas `\label` del proyecto y entradas de los `.bib`) |
| Moverse por el documento | panel *Esquema*: secciones en orden de lectura (sigue `\input`/`\include`); clic para saltar |
| Contar palabras | encima del PDF, junto al número de páginas (cuenta el texto del PDF compilado) |
| Ver el PDF en otra ventana | botón ↗ encima del PDF: lectura continua o **presentación** (una página a pantalla completa; ← → o clic para pasar, **P** cambia de modo, **F** pantalla completa). Se actualiza sola al compilar |
| Ocultar advertencias | *Ocultar advertencias* en el panel de debajo del PDF (los errores se siguen viendo; se recuerda) |
| Descargar el PDF | botón ⬇ encima del PDF |
| Cambiar tu nombre visible | clic en tu avatar (arriba a la derecha) |

), centrada (`\[…\]`) o numerada (`equation` con `\label` para citarla). Si seleccionas una fórmula antes de abrirla, la carga para editarla. **Ctrl+Enter** inserta.
- **▥ Gráfica.** Un «mini Power BI»: sube un **CSV/TSV, JSON, Excel (.xlsx) o Parquet** (se guarda en `datos/`), elige un molde (barras, barras horizontales, líneas, área, dispersión o pastel), qué columna va en el eje X y qué columnas son los valores, y si agrupar (sumar, promediar o contar por cada X) u ordenar. La vista previa se actualiza al momento. Se guarda en `figuras/<nombre>.tex` como **código PGFPlots** (vectorial, con la tipografía del documento) dentro de una figura con `\caption` y `\label`. Los CSV con `;` se leen con coma decimal (como los exporta Excel en español). Clic en un archivo de datos del panel *Archivos* abre la herramienta con él.
- **◇ Diagrama.** Diagramas de flujo, secuencia, estados, clases, entidad-relación, Gantt, mapas mentales, líneas de tiempo… escritos con la sintaxis de [Mermaid](https://mermaid.js.org) y con vista previa al momento. Hay plantillas para empezar. Se guarda como `figuras/<nombre>.mmd` (el texto) y `figuras/<nombre>.png` (imagen a 3×, nítida al imprimir), y se inserta con `\includegraphics`. Para cambiarlo, haz clic en el `.mmd` en *Archivos*: al guardar se regenera el PNG y el documento no cambia.

Las librerías de estas herramientas (KaTeX, Mermaid, lectores de Excel y Parquet) solo se descargan cuando abres la herramienta, así que no hacen más lento el editor.


### Configuración

`tinta config` te dice dónde está el archivo (en Windows, `%APPDATA%\Tinta\config\config.toml`; en macOS, dentro de `~/Library/Application Support/`). Todas las claves son opcionales:

```toml
dir = "D:/Documentos/Latex"   # carpeta raíz de los proyectos
port = 4646                   # puerto local
compile_timeout_secs = 60     # tiempo máximo de compilación; después se mata a Tectonic
max_upload_mb = 20            # tamaño máximo de un archivo subido o editado
tex_check = true              # comprobación de seguridad del código antes de compilar (ver abajo)
```

El orden de prioridad es:
1. `--dir` y `--port` en la línea de comandos.
2. Las variables de entorno `TINTA_DIR` y `TINTA_PORT`, que también valen para la app de escritorio.
3. El archivo de configuración.

## Invitar a alguien

1. Abre el proyecto y pulsa **Invitar** → **Crear enlace de invitación**. Tinta abre un túnel de Cloudflare (tarda unos segundos) y te da un enlace del tipo `https://palabras-al-azar.trycloudflare.com/join/…`.
2. Envíaselo a la otra persona por un canal privado. No necesita instalar nada: lo abre en su navegador, escribe su nombre y entra directamente al proyecto.
3. En la misma ventana ves los enlaces activos y cuántas personas usan cada uno, y puedes **Revocar** cada enlace o **Cerrar túnel**. Quien estuviera dentro se desconecta en el acto y ve el aviso «La sesión terminó».

Cada enlace nuevo es distinto. El invitado solo ve y edita **ese proyecto**: no puede ver tus otros proyectos, crear proyectos, invitar a otros ni tocar el túnel. Lo que escribe se guarda en tu disco.

## Seguridad

Lo que se ha hecho:

- **Solo `127.0.0.1`.** El servidor no escucha en la red local. Desde fuera solo se entra por el túnel de Cloudflare, y solo mientras esté abierto.
- **Local frente a invitado, por socket y no por cabeceras.** Tinta abre dos puertos, ambos en `127.0.0.1`: el tuyo y otro, aleatorio, al que solo se conecta `cloudflared`. Que una petición sea de invitado lo decide el puerto por el que llega, no una cabecera que se pueda falsificar. Además:
  - en tu puerto se comprueba `Host` (contra *DNS rebinding*) y `Origin` (contra CSRF y conexiones WebSocket desde otras webs);
  - en el del túnel se exige el `Host` y el `Origin` del túnel.
- **Tokens de invitación.** Son 256 bits del generador aleatorio del sistema operativo, y en memoria solo se guarda su hash SHA-256. El token se canjea una vez por una cookie de sesión `__Host-`, `HttpOnly`, `Secure` y `SameSite=Lax`, y desaparece de la barra de direcciones. Cada sesión vale solo para el proyecto invitado: hay una lista blanca de rutas por proyecto.
- **Revocación inmediata.** Revocar un enlace o cerrar el túnel invalida las sesiones y cierra los WebSocket abiertos.
- **`cloudflared` no queda huérfano.** Se mata al cerrar el túnel o con Ctrl+C. En Windows, además, va dentro de un *Job Object*, así que muere aunque Tinta se cierre de golpe.
- **Rutas.**
  - Todos los nombres se validan: nada de `..`, rutas absolutas, archivos ocultos, caracteres raros ni nombres reservados de Windows.
  - Las rutas se canonicalizan y se comprueba que quedan dentro del proyecto, también a través de enlaces simbólicos y *junctions*.
  - Los archivos ocultos y la carpeta interna `.tinta` no son accesibles.
  - Subir un archivo nunca pisa uno existente sin confirmación explícita.
- **Compilación aislada.**
  - Tectonic se ejecuta con `--untrusted` (sin `\write18` ni shell-escape).
  - Se compila sobre una **copia del proyecto** en la carpeta temporal del sistema, sin enlaces simbólicos ni archivos ocultos.
  - Una sola compilación a la vez por proyecto, con tiempo máximo.
- **Límites.** Hay tamaño máximo de subida y de documento editable, y tiempo máximo de compilación.
- **Cabeceras.** Se envían CSP, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer` y `nosniff`. La CSP solo admite scripts propios; incluye `'wasm-unsafe-eval'`, que permite compilar WebAssembly (los descompresores de Parquet, que van dentro del propio Tinta) pero sigue prohibiendo `eval` de JavaScript.

### Limitaciones conocidas

- **TeX puede leer archivos fuera del proyecto, y Tectonic no lo impide.** Se comprobó con Tectonic 0.17: incluso con `--untrusted`, `\input{../../secreto}` o una ruta absoluta funcionan. Tinta lo mitiga de dos formas:
  1. **Compila sobre una copia aislada**, de modo que las rutas relativas no llegan a tu proyecto real.
  2. **Analiza el código antes de compilar** (`tex_check`):
     - Exige que `\input`, `\include`, `\includegraphics`, `\usepackage`, `\bibliography`, `\import`, `\lstinputlisting` y similares lleven una ruta relativa literal sin `..`.
     - Rechaza cualquier ruta absoluta (`/…`, `C:\…`, `~/…`).
     - Impide que `\input`, `\include`, `\lstinputlisting`, los lectores de tablas y similares lean **archivos binarios** (`.png`, `.pdf`, `.zip`…): esos archivos no se analizan, así que un texto TeX escondido dentro de ellos podría esquivar el filtro. Usarlos como imagen (`\includegraphics`) sigue permitido.
     - Los fuentes de los diagramas (`.mmd`) no se copian a la compilación: TeX solo ve el `.png`.
     - Prohíbe las primitivas que permiten leer archivos o construir nombres de comandos dinámicamente: `\openin`, `\read`, `\csname`, `\catcode`, `\scantokens`, `^^`, `\ExplSyntaxOn`, `\directlua`, etc.

  Aun así, **TeX es un lenguaje Turing-completo** y un filtro estático no puede garantizar que no exista una forma de esquivarlo. Por eso, invita solo a personas de confianza. El riesgo concreto es que un invitado malicioso consiga que el PDF incluya el contenido de un archivo de tu disco legible por tu usuario.

  Si desactivas `tex_check` (por ejemplo, para usar paquetes que lo necesiten), ese riesgo aumenta.
- **El enlace da acceso a cualquiera que lo tenga** hasta que lo revoques: no hay contraseña adicional. Envíalo por un canal privado.
- **El túnel lo opera Cloudflare.** El tráfico va cifrado (HTTPS) hasta Cloudflare, que lo termina y lo reenvía a tu equipo, así que Cloudflare técnicamente puede verlo. Las URL `trycloudflare.com` son aleatorias, pero no son secretas frente a Cloudflare.
- **macOS:** si Tinta muere de forma brusca (no con Ctrl+C, por ejemplo por `kill -9`), `cloudflared` podría seguir vivo hasta que lo cierres. Tus enlaces seguirían sin funcionar, porque las sesiones viven en la memoria de Tinta, pero el túnel quedaría abierto hacia un puerto vacío.
- **Sincronización con el disco:**
  - Entre leer y escribir un archivo hay una ventana mínima (milisegundos) en la que un cambio externo podría quedar fusionado en el siguiente ciclo en vez de en el actual. No se pierde texto, porque la fusión es a tres bandas, pero el orden puede variar.
  - Si borras en el disco un archivo que alguien tiene abierto, Tinta lo vuelve a crear con el contenido del editor la próxima vez que se escriba en él.
  - Para archivos muy grandes, el cálculo de diferencias tiene un tiempo máximo. Si se supera, el cambio se aplica por bloques más gruesos (correcto, pero menos fino al fusionar con lo que se esté escribiendo).
- **SyncTeX** usa la última compilación: si acabas de escribir y aún no ha recompilado, el salto puede desviarse unas líneas.

## Arquitectura (resumen)

- **Backend:** Rust (`axum`, `tokio`).
  - Documentos colaborativos con CRDT `yrs`, a los que el navegador se conecta mediante el protocolo de `y-websocket`.
  - `notify` vigila el disco; los cambios externos se convierten en operaciones del CRDT con `similar`, con una fusión a tres bandas contra el último estado guardado.
  - Tectonic y `cloudflared` se ejecutan como procesos hijos.
- **App de escritorio** (`desktop/`): Tauri 2. Arranca el mismo servidor dentro del proceso y lo muestra en una ventana con el WebView del sistema; la ventana solo puede navegar a `127.0.0.1` (los enlaces externos se abren en tu navegador) y no recibe ningún permiso de Tauri.
- **Frontend:** TypeScript sin framework (CodeMirror 6, Yjs, `y-codemirror.next`, PDF.js; y, cargadas solo al usarlas, KaTeX, Mermaid, `read-excel-file` y `hyparquet`), empaquetado con esbuild e incrustado en el binario con `rust-embed`.
- **Pruebas:** `cargo test` cubre las rutas de la API, los tokens y sesiones de invitado, el *path traversal*, el filtro de LaTeX, la sincronización con el disco (escribir mientras el archivo cambia en el disco sin perder texto), la compilación y SyncTeX. Las pruebas que necesitan Tectonic se omiten si no está instalado.

## Licencia

[MIT](LICENSE)
