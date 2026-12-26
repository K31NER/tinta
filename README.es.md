<p align="center">
  <img src="desktop/icons/icon.png" width="112" alt="Logo de Tinta">
</p>

<h1 align="center">Tinta</h1>

<p align="center">Un editor LaTeX local, colaborativo y open source.</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

<p align="center">
  <a href="https://github.com/K31NER/tinta/releases/latest"><img alt="Última versión" src="https://img.shields.io/github/v/release/K31NER/tinta?style=flat&label=versi%C3%B3n"></a>
  <a href="LICENSE"><img alt="Licencia MIT" src="https://img.shields.io/badge/licencia-MIT-blue?style=flat"></a>
  <a href="#instalación"><img alt="Plataformas: Windows, macOS y Android (visor)" src="https://img.shields.io/badge/plataforma-Windows%20%7C%20macOS%20%7C%20Android%20(visor)-555555?style=flat"></a>
  <a href="#arquitectura"><img alt="Hecho con Rust" src="https://img.shields.io/badge/hecho%20con-Rust-b7410e?style=flat&logo=rust&logoColor=white"></a>
</p>

Tinta es un único programa para Windows y macOS que te deja escribir LaTeX con el PDF al lado, en tu propio equipo. Compila
cada vez que guardas, sin una distribución TeX completa, y te permite invitar a otra persona a editar contigo con un enlace
temporal. Una app para Android muestra los proyectos que respaldas en la nube.

Tus proyectos son carpetas normales de tu disco, y tus documentos no salen de tu equipo salvo que uses una función que lo
necesite: una invitación activa (solo el proyecto que compartiste), el [respaldo en la nube](#respaldo-en-la-nube) o el
[asistente de IA](#asistente-de-ia).

> La interfaz y los mensajes de la terminal están, por ahora, **solo en español**.

<p align="center">
  <a href="https://github.com/K31NER/tinta/releases/latest"><img alt="Descargar para Windows" src="https://img.shields.io/badge/Windows-Descargar-0078D6?style=for-the-badge&logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0id2hpdGUiPjxwYXRoIGQ9Ik0yIDMuNSAxMCAyLjR2OC4xSDJ6TTExIDIuMyAyMiAuOHY5LjdIMTF6TTIgMTEuNWg4djguMUwyIDE4LjV6TTExIDExLjVoMTF2OS43bC0xMS0xLjV6Ii8+PC9zdmc+"></a>
  <a href="https://github.com/K31NER/tinta/releases/latest/download/Tinta_macos-arm64.dmg"><img alt="Descargar para macOS con Apple Silicon" src="https://img.shields.io/badge/macOS-Apple%20Silicon-000000?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/K31NER/tinta/releases/latest/download/Tinta_macos-x64.dmg"><img alt="Descargar para macOS con Intel" src="https://img.shields.io/badge/macOS-Intel-555555?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/K31NER/tinta/releases/latest"><img alt="Descargar para Android" src="https://img.shields.io/badge/Android-APK-3DDC84?style=for-the-badge&logo=android&logoColor=white"></a>
</p>

<p align="center">
  <img src="capturas/editor.png" width="820" alt="El editor: archivos del proyecto a la izquierda, código LaTeX con el cursor de otra persona en el centro y el PDF compilado a la derecha">
</p>

## Qué hace

- **Código y PDF lado a lado**: resaltado de LaTeX, autocompletado, errores subrayados en el código y saltos del código al PDF
  y al revés.
- **Compila al guardar** con [Tectonic](https://tectonic-typesetting.github.io), sin instalar una distribución TeX completa.
- **[Colaboración en tiempo real](#invitar-a-alguien)**: los dos editan a la vez y cada uno ve el cursor del otro. La otra
  persona solo necesita un navegador.
- **[Modo Visual](#modo-visual)**: escribe sobre una hoja, como en Word o Google Docs, y Tinta guarda LaTeX normal.
- **[Herramientas de fórmulas, gráficas y diagramas](#herramientas-barra-encima-del-código)**: con vista previa al momento, y
  gráficas a partir de CSV, JSON, Excel o Parquet.
- **[Asistente de IA](#asistente-de-ia)**: edita el documento y repara errores de compilación con modelos gratuitos de
  OpenRouter.
- **[Dictado por voz](#dictado-por-voz)** en español, que corre en tu equipo.
- **[Biblioteca de papers](#biblioteca-de-papers)**: guarda papers y los traduce del inglés al español sin internet.
- **[Respaldo en la nube](#respaldo-en-la-nube)** en tu propio bucket S3 o carpeta WebDAV, con sincronización opcional entre
  equipos.
- **Carpetas normales**: edita los mismos archivos con otras herramientas (VS Code, Claude Code, git…) y Tinta incorpora los
  cambios sin perder lo que estés escribiendo.

| Proyectos | Modo Visual | Gráficas a partir de datos |
|---|---|---|
| ![Portada con miniaturas de los proyectos, favoritos y grupos](capturas/proyectos.png) | ![Un informe en edición sobre la hoja del modo Visual](capturas/visual.png) | ![Ventana que crea una gráfica de barras a partir de un CSV](capturas/grafica.png) |

## Instalación

1. Descarga el archivo de tu sistema desde [Releases](https://github.com/K31NER/tinta/releases/latest).
2. Instala [Tectonic](#requisitos), que compila el LaTeX.

Tinta viene de dos formas, con exactamente el mismo editor:

- **App de escritorio**, recomendada: se abre en su propia ventana, sin navegador ni terminal. Al cerrar la ventana se guarda
  todo y se cierran el túnel y las invitaciones.
- **Programa de terminal** (`tinta`): abre el editor en tu navegador y se cierra con Ctrl+C. Es útil para scripts o si
  prefieres el navegador.

### App de escritorio

- **Windows:** `Tinta_x.y.z_x64-setup.exe`, que se instala solo para tu usuario y sin permisos de administrador. También hay
  un `.msi` (`Tinta_x.y.z_x64_es-ES.msi`). El instalador no está firmado: si Windows SmartScreen avisa, pulsa *Más
  información* → *Ejecutar de todas formas*.
- **macOS:** `Tinta_macos-arm64.dmg` (Apple Silicon) o `Tinta_macos-x64.dmg` (Intel), para macOS 11 o superior. Arrastra
  **Tinta** a *Aplicaciones* y, como la app no está firmada, ejecuta una vez:

  ```sh
  xattr -dr com.apple.quarantine /Applications/Tinta.app
  ```

La app no lleva un navegador dentro. Usa el motor web del sistema: **WebView2** en Windows (ya viene con Windows 10 y 11) y
**WebKit** en macOS. Por eso los instaladores ocupan solo entre 8 y 12 MB.

- **Si abres la app dos veces,** se enfoca la ventana que ya estaba abierta.
- **Si el puerto 4646 está ocupado** (por ejemplo, porque `tinta` está abierto en una terminal), la app usa el siguiente
  puerto libre.
- **El botón de descargar** guarda el PDF en tu carpeta *Descargas* y lo abre. **Exportar** guarda ahí el `.zip` y lo señala en
  el Explorador o el Finder. Lo escribe Tinta directamente, sin pasar por la descarga del WebView.

### Requisitos

| Programa | Para qué | Windows | macOS |
|---|---|---|---|
| **tectonic** | compilar el LaTeX (obligatorio) | `scoop install tectonic` o `winget install TectonicTypesetting.Tectonic` | `brew install tectonic` |
| **cloudflared** | invitar a otra persona (opcional) | `winget install Cloudflare.cloudflared` o `scoop install cloudflared` | `brew install cloudflared` |

Al arrancar, Tinta comprueba que estén en el `PATH` y, si falta alguno, te dice cómo instalarlo. En macOS, la app los busca
también en las carpetas de Homebrew (`/opt/homebrew/bin` y `/usr/local/bin`). Sin `cloudflared` todo funciona salvo el botón
**Invitar**.

La primera compilación tarda un poco más: Tectonic descarga una sola vez los paquetes de LaTeX que necesita y los guarda en
caché.

### App para Android (solo ver)

**`Tinta_x.y.z_android-arm64.apk`** (unos 25 MB, teléfonos ARM64 con Android 8 o superior) sirve para **leer en el celular los
proyectos que respaldas en la nube** desde el PC. No compila ni edita. No necesita Tectonic, porque el PDF viene de la nube
con cada respaldo.

- **Instalarla:** abre el `.apk` en el teléfono y permite *instalar apps de origen desconocido* cuando Android lo pida.
- **Conectarla:** en la pestaña **Nube**, añade el mismo destino que usas en el PC (por ejemplo Backblaze B2, con su región,
  bucket y claves). Los proyectos se bajan solos al abrir la app, cada 15 minutos y con **Sincronizar**.
- **Proyectos:** hay un buscador y cada proyecto tiene dos pestañas. **PDF** ofrece zoom con dos dedos, buscar y
  **Compartir**, que abre el menú de Android para mandarlo o guardarlo en Archivos o Drive. **Archivos** muestra los `.tex`,
  `.bib` e imágenes, en solo lectura.
- **Solo baja:** el teléfono nunca sube cambios ni borra nada en la nube. Si borras un proyecto en el PC con «Borrarlo también
  de la nube», el teléfono quita su copia en la siguiente sincronización. Sin internet se siguen viendo las copias ya bajadas.
  Un proyecto que ya no está en la nube (por ejemplo, porque lo borraste a mano del bucket) muestra **Quitar del teléfono**.

### Programa de terminal

Descarga el paquete de tu sistema desde [Releases](https://github.com/K31NER/tinta/releases/latest):

- `tinta-windows-x64.zip`
- `tinta-macos-arm64.tar.gz` (Mac con Apple Silicon: M1, M2, M3…)
- `tinta-macos-x64.tar.gz` (Mac con Intel)

**Windows.** Descomprime el zip y pon `tinta.exe` en una carpeta que esté en el `PATH`; por ejemplo, `%USERPROFILE%\bin`. Si
Windows SmartScreen avisa, pulsa *Más información* → *Ejecutar de todas formas*: el binario no está firmado.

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

<details>
<summary><b>Compilar el APK de Android</b></summary>

Necesitas además el JDK 17, el SDK y el NDK de Android (`ANDROID_HOME` y `NDK_HOME`) y el destino de Rust
`aarch64-linux-android` (`rustup target add aarch64-linux-android`). Después:

```sh
mobile/build-apk.sh   # deja mobile/apk/Tinta_x.y.z_android-arm64.apk
```

El APK se firma con la clave de `~/.tinta-android/keystore.properties` (`storeFile`, `keyAlias`, `password`), que no va en el
repositorio. En Windows, si no está activado el *Modo de programador*, el script copia la biblioteca en vez de enlazarla.

</details>

## Uso

```sh
tinta                  # igual que «tinta open»: arranca y abre el navegador
tinta open --no-browser
tinta new tesis        # crea ~/Tinta/tesis/main.tex con una plantilla
tinta list             # lista los proyectos
tinta config           # muestra la configuración efectiva y dónde está su archivo
tinta --dir D:\Latex --port 5000 open
```

El editor se abre en `http://127.0.0.1:4646`. Cada proyecto es una subcarpeta de `~/Tinta` (en Windows,
`C:\Users\<tú>\Tinta`). El archivo principal es `main.tex`; si no existe, Tinta usa el primer `.tex` de la raíz (por orden
alfabético) que contenga `\documentclass`.

Para cerrar Tinta, pulsa **Ctrl+C** en la terminal o cierra la ventana en la app de escritorio. Se guarda todo, se cierra el
túnel y dejan de funcionar todos los enlaces de invitación.

### En la portada

- **Proyecto nuevo:** *Nuevo* pide el nombre y una **plantilla**: artículo, trabajo de clase (portada, índice, tabla y
  referencias), informe o tesis, presentación (Beamer), carta, currículum o en blanco.
- **Vista:** cuadrícula con la primera página del último PDF compilado de cada proyecto, o lista (ordenable por nombre o por
  fecha). El botón está junto al buscador y se recuerda. **/** o **Ctrl+K** llevan al buscador.
- **Miniaturas:** se guardan dentro de cada proyecto (`.tinta/thumb.jpg`) y se rehacen solas cuando cambia el PDF.
- **Barra lateral:** *Todos los proyectos* los muestra todos juntos; *Favoritos* y cada grupo filtran. Abajo están la carpeta
  de proyectos y **Configuración**.
- **Favoritos:** la estrella de cada proyecto. Los favoritos salen siempre los primeros de la lista.
- **Grupos:** el **+** junto a *Grupos* crea uno. Para meter o sacar un proyecto, abre su menú (**⋯** o clic derecho) →
  *Grupos…*; un proyecto puede estar en varios. Clic derecho o *⋯* en un grupo para renombrarlo o eliminarlo (eliminar un
  grupo no borra sus proyectos).
- **Menú del proyecto:** también tiene *Renombrar*, *Exportar en .zip* y *Eliminar*.
- Los favoritos y los grupos se guardan en `.tinta-inicio.json`, dentro de la carpeta de proyectos, y se mantienen al renombrar
  o borrar proyectos. Los invitados no tienen acceso.

**Renombrar y eliminar.** También puedes pasar el ratón por una tarjeta para **renombrar** o **eliminar** el proyecto. Al
eliminarlo, se mueve a la Papelera del sistema y puedes recuperarlo desde ahí. No se puede renombrar ni eliminar un proyecto
mientras esté abierto en otra ventana o lo use un invitado; además, al hacerlo se revocan sus invitaciones.

**Importar.** Pulsa *Importar* (o arrastra los archivos a la página). Puedes elegir:

- un `.tex` suelto, junto con sus imágenes o su `.bib` si los seleccionas a la vez;
- un `.zip` con el proyecto entero, que es como exportan Overleaf y Prism (*Menú → Download → Source*). Si todo está dentro de
  una carpeta, se quita ese nivel.

Al importar un `.zip` se ignoran los archivos ocultos y se rechazan las rutas que intenten salir de la carpeta. Hay un límite
de 5.000 archivos y 500 MB descomprimidos. El tamaño del archivo subido está limitado por `max_upload_mb`.

**Desinstalar.** En la app de escritorio instalada, **Desinstalar Tinta** está en **Configuración** (abajo, en *Aplicación*).
En Windows abre el desinstalador; en macOS mueve la app a la Papelera. Tus proyectos no se borran.

### Modo Visual

Para escribir como en Word o Google Docs sin ver LaTeX. Al crear un proyecto, elige **Visual** (se recuerda) y una de sus
plantillas: *En blanco*, *Trabajo de clase* o *Artículo*. En el editor, el interruptor **Visual | Código** junto al nombre
cambia de vista en cualquier momento. Es una preferencia de cada persona: una puede escribir en Visual y otra, a la vez, en
Código.

- **La hoja es el documento.** Lo que escribes se guarda al momento como LaTeX en `main.tex`, la única fuente: no hay otro
  formato escondido. La primera línea, `% !TINTA modo=visual`, hace que se abra en Visual.
- **Barra de herramientas:** deshacer y rehacer, estilo (texto normal, Título 1–3), negrita, cursiva, subrayado, color, enlace,
  alineación, listas, sangría, imagen, tabla, fórmula, gráfica, diagrama, nota al pie, salto de página, comentario y
  **Formato** (fuente, tamaño, márgenes, interlineado y papel del documento entero). **Alt+F10** lleva el foco a la barra; las
  flechas se mueven por ella y Escape vuelve a la hoja.
- **Atajos:** los de Word: **Ctrl+B/I/U**, **Ctrl+Alt+1/2/3** (títulos) y **Ctrl+Alt+0** (normal), **Ctrl+Mayús+8/7** (listas),
  **Tab/Mayús+Tab** (sangría, o celda siguiente en una tabla), **Ctrl+K** (enlace), **Ctrl+Enter** (salto de página),
  **Mayús+Enter** (salto de línea), **Ctrl+Alt+M** (comentario). Y al escribir: `# ` título, `- ` lista, `1. ` lista numerada,
  `> ` cita.
- **Imágenes:** botón, pegar o arrastrar; se suben a `figuras/`. El tirador del borde cambia el ancho y el pie se escribe
  debajo.
- **Tablas:** con cabecera. Al estar dentro, la barra muestra *+ Fila*, *+ Col*, *− Fila*, *− Col* y la alineación de la
  columna.
- **El PDF** va oculto para dejar sitio a la hoja. **Ver PDF** lo compila y lo muestra al lado; la × lo vuelve a ocultar. Si
  hay un error de LaTeX, una banda encima de la hoja ofrece *Autoreparar* o *Ver en Código*.
- **Lo que la hoja no sabe mostrar** (un paquete raro, un entorno propio…) aparece como un bloque gris «LaTeX» que se conserva
  tal cual; doble clic para editarlo. Al pasar a Visual un documento con partes así, Tinta avisa una vez.
- **El asistente de IA** sigue funcionando en Visual: edita el `.tex` y la hoja se actualiza sola.
- **Los invitados de solo lectura** ven la hoja sin barra y sin poder escribir.

**Fuera de esta versión** (para eso, modo Código): celdas combinadas y tablas largas que parten página, columnas, encabezados
y pies de página, numeración de páginas configurable, bibliografía con `.bib` y `\cite` (en Visual las referencias se escriben
como lista), varios archivos con `\input` (un proyecto Visual es un solo `main.tex`; un `\input` se ve como bloque LaTeX) y
paginación real en la hoja (la da el PDF). La fuente y el tamaño se eligen para todo el documento en *Formato*, no por tramos
de texto.

### En el editor

| Acción | Cómo |
|---|---|
| Compilar ya | **Ctrl/Cmd+S** o el botón *Compilar* (también compila solo, poco después de dejar de escribir) |
| Ir del código al PDF | **Alt+Enter** (una vez). Con el botón de la diana encima del PDF, Tinta *sigue el cursor*: la parte del PDF de la línea donde escribes queda marcada en azul |
| Ir del PDF al código | **doble clic** en el PDF |
| Ir a un error | clic en el error, en el panel de debajo del PDF. Los errores y advertencias del archivo abierto salen además **subrayados en el código**, con un punto en el margen; al pasar el ratón se ve el mensaje |
| Ocultar advertencias | *Ocultar advertencias* en el panel de debajo del PDF (los errores se siguen viendo; se recuerda) |
| Cambiar el tamaño de los paneles | arrastra el borde entre archivos, código y PDF (doble clic: tamaño por defecto). El botón de la izquierda de la barra de herramientas oculta el panel de archivos. Se recuerda |
| Nuevo archivo | botón ➕ del panel *Archivos* (se crea en la carpeta destino) |
| Nueva carpeta | botón de carpeta del panel *Archivos* (p. ej. `figuras`); queda como **destino** |
| Elegir carpeta destino | clic en una carpeta: lo que crees o subas irá ahí (× para volver a la raíz) |
| Renombrar o mover | clic derecho en un archivo o carpeta → *Renombrar o mover…* y escribe la ruta nueva (p. ej. `capitulos/intro.tex`). No pisa nada: si ya existe, avisa |
| Eliminar un archivo o carpeta | botón de papelera al pasar el ratón, o clic derecho → *Eliminar*. Va a la Papelera del sistema (se puede recuperar). No se puede borrar lo que alguien está editando |
| Ir a un archivo | **Ctrl/Cmd+P** (o la lupa de la barra de herramientas): escribe parte del nombre y Enter |
| Buscar en todo el proyecto | **Ctrl/Cmd+Mayús+F**: busca en todos los archivos de texto; Enter salta a la coincidencia. **Tab** cambia entre archivos y búsqueda |
| Subir imágenes | botón ⬆ o arrastrarlas al panel *Archivos* (PNG, JPG, PDF, EPS); soltarlas **sobre una carpeta** las mete en ella |
| Citar o referenciar | escribe `\ref{` o `\cite{` y elige de la lista (etiquetas `\label` del proyecto y entradas de los `.bib`) |
| Moverse por el documento | panel *Esquema*: secciones en orden de lectura (sigue `\input`/`\include`); clic para saltar |
| Contar palabras | encima del PDF, junto al número de páginas (cuenta el texto del PDF compilado) |
| Ver el PDF en otra ventana | botón ↗ encima del PDF: lectura continua o **presentación** (una página a pantalla completa; ← → o clic para pasar, **P** cambia de modo, **F** pantalla completa). Se actualiza sola al compilar. Mientras está abierta, el editor oculta su vista previa y el código ocupa ese espacio (botón *PDF en otra ventana* arriba para verla igualmente); al cerrarla, vuelve |
| Acercar o alejar el PDF | **Ctrl/Cmd + rueda**, pellizco en el touchpad, **Ctrl/Cmd con + − 0** (con el puntero sobre el PDF) o el control de zoom de la barra. El zoom se centra en el puntero |
| Buscar en el PDF | botón 🔍 encima del PDF o **Ctrl/Cmd+F** (fuera del código). No distingue mayúsculas ni tildes; **Enter** y **Mayús+Enter** pasan de una coincidencia a otra |
| Copiar texto del PDF | selecciónalo con el ratón, como en cualquier visor |
| Descargar el PDF | botón ⬇ encima del PDF |
| Exportar el proyecto en `.zip` | **Exportar** en la barra superior, o *Exportar en .zip* en el menú ⋯ del proyecto en la portada |
| Cambiar tu nombre visible | clic en tu avatar (arriba a la derecha) |

También puedes renombrar o mover archivos en el Explorador o el Finder: Tinta detecta el cambio.

#### Más ayudas al escribir

- **Autocompletado.** Al escribir un comando (`\sec…`) salen los habituales con una breve descripción. `\begin{` ofrece los
  entornos y escribe también su `\end{…}` y lo de dentro (una figura con su `\caption`, una tabla con `booktabs`…).
  `\includegraphics{`, `\input{` y `\bibliography{` ofrecen los archivos del proyecto. **Tab** pasa de un hueco al siguiente y
  **Ctrl+Espacio** lo abre a mano.
- **Pegar imágenes.** Pega una captura (Ctrl+V) o suelta una imagen sobre el código: se sube a `figuras/`, se inserta su
  `\includegraphics` y, si falta, se añade `graphicx`.
- **Comentarios.** El botón del bocadillo (o **Ctrl+Alt+M**) deja una nota sobre la línea del cursor. Es una línea del propio
  documento, `% NOTA [autor · fecha]: texto`: LaTeX la ignora, la ven al instante todos los que editan y viaja con el archivo.
  El panel *Comentarios* las lista; ✓ la resuelve (la borra).
- **Corrector ortográfico.** El botón *A✓* activa el corrector del sistema (el de Windows o macOS, en español). Subraya también
  algunos comandos de LaTeX: es el corrector del navegador, no uno hecho para LaTeX.
- **Historial de versiones.** El botón del reloj muestra las copias del archivo abierto. Tinta guarda una al abrirlo y,
  mientras se edita, una cada 5 minutos como mucho (hasta 120 por archivo, en `.tinta/history` dentro del proyecto). Al elegir
  una se ve qué ha cambiado desde entonces y se puede restaurar (Ctrl+Z lo deshace). Es solo para ti: los invitados no tienen
  acceso.

### Herramientas (barra encima del código)

Las tres insertan su resultado **en el cursor** del archivo `.tex` abierto y, si hace falta, añaden el `\usepackage` necesario
al preámbulo del archivo principal.

- **∑ Fórmula.** Paleta de plantillas (fracciones, raíces, sumatorias, integrales, matrices, casos…), letras griegas,
  operadores, conjuntos y ejemplos completos. Se escribe en LaTeX con **vista previa al momento** (KaTeX) y se inserta en línea
  (`$…$`), centrada (`\[…\]`) o numerada (`equation` con `\label` para citarla). Si seleccionas una fórmula antes de abrirla, la
  carga para editarla. **Ctrl+Enter** inserta.
- **▥ Gráfica.** Un «mini Power BI»: sube un **CSV/TSV, JSON, Excel (.xlsx) o Parquet** (se guarda en `datos/`), elige un molde
  (barras, barras horizontales, líneas, área, dispersión o pastel), qué columna va en el eje X y qué columnas son los valores,
  y si agrupar (sumar, promediar o contar por cada X) u ordenar. La vista previa se actualiza al momento. Se guarda en
  `figuras/<nombre>.tex` como **código PGFPlots** (vectorial, con la tipografía del documento) dentro de una figura con
  `\caption` y `\label`. Los CSV con `;` se leen con coma decimal (como los exporta Excel en español). Clic en un archivo de
  datos del panel *Archivos* abre la herramienta con él.
- **◇ Diagrama.** Diagramas de flujo, secuencia, estados, clases, entidad-relación, Gantt, mapas mentales, líneas de tiempo…
  escritos con la sintaxis de [Mermaid](https://mermaid.js.org), con vista previa al momento y plantillas para empezar. Se
  guarda como `figuras/<nombre>.mmd` (el texto) y `figuras/<nombre>.png` (imagen a 3×, nítida al imprimir), y se inserta con
  `\includegraphics`. Para cambiarlo, haz clic en el `.mmd` en *Archivos*: al guardar se regenera el PNG y el documento no
  cambia.

Las librerías de estas herramientas (KaTeX, Mermaid, lectores de Excel y Parquet) solo se cargan cuando abres la herramienta,
así que no hacen más lento el editor.

Fórmula y Diagrama tienen arriba una fila **Generar**: describes lo que quieres con palabras (p. ej. «fórmula general de la
cuadrática» o «proceso de compra con decisión si hay stock») y el asistente escribe el código. Antes de mostrarlo se comprueba
con KaTeX o con Mermaid; si tiene un error, se le pide al modelo que lo corrija una vez.

### Asistente de IA

Barra de chat bajo el código (solo en tu equipo; los invitados no la ven). Funciona como un colaborador más: lee el archivo
abierto, la lista de archivos del proyecto y los errores de la última compilación, y edita el documento directamente.

- Pídele cosas como «cambia el título», «añade un resumen al inicio», «haz una tabla con estos datos» o «pon aquí la foto
  `tienda.png` que está en *figuras*». Lo nuevo se inserta donde está el cursor.
- **Selección.** Si seleccionas un trozo antes de escribir, aparece arriba como *Selección* y el asistente modifica solo eso.
  La ✕ la descarta.
- **Revisar antes de aplicar.** El ojo de la cabecera del asistente cambia el modo. Activado, el asistente enseña los cambios
  (en rojo lo que quita, en verde lo que pone) y no toca el documento hasta que pulsas *Aplicar*. Desactivado, los aplica
  directamente y *Ver los cambios* los muestra después.
- Cada respuesta muestra cuántos cambios aplicó y en qué archivo, con **Deshacer** (y luego Rehacer). Solo deshace lo que hizo
  el asistente; lo que escribiste tú se queda. Si usa `\includegraphics`, `booktabs`, `amsmath`… y falta el paquete, añade el
  `\usepackage` al preámbulo y lo dice.
- **Autoreparar.** Cuando la compilación tiene errores o advertencias, el panel de problemas muestra este botón. El asistente
  abre el archivo donde está el problema, lo corrige con cambios mínimos y Tinta recompila sola. Las advertencias que no
  conviene forzar (una caja un poco ancha, por ejemplo) solo las comenta.
- **Ctrl+I** lleva al chat. **Enter** envía, **Mayús+Enter** hace salto de línea, **Esc** detiene la respuesta. La conversación
  de cada proyecto se guarda en este navegador; **+** empieza una nueva.

Usa modelos **gratuitos de [OpenRouter](https://openrouter.ai)**. En la portada, abre **Configuración** (el engranaje):

1. Tu nombre (el que ven los invitados).
2. Tu API key de OpenRouter. Se guarda solo en tu equipo, en `ajustes.json` junto a `config.toml`, y nunca vuelve al navegador
   (solo se muestran sus últimos 4 caracteres).
3. Los modelos que quieres usar, en orden. La lista solo muestra los gratuitos (precio 0). Si uno está saturado o llegó a su
   límite, Tinta pasa al siguiente y te lo indica; al final siempre prueba `openrouter/free`. *Probar* manda una pregunta corta
   para comprobar que la key y los modelos funcionan.

Los modelos gratuitos tienen límites de uso por día y a veces fallan o responden despacio. El texto del documento se envía a
OpenRouter y al proveedor del modelo: no lo uses con documentos confidenciales.

#### Dictado por voz

El botón 🎤 de la barra del asistente dicta en español con [Whistle](https://cactuscompute.com/blog/whistle), un modelo de voz a
texto de 17 MB que corre en tu equipo (el audio no sale de él). Clic para empezar a hablar y clic otra vez para terminar
(máximo 2 minutos). El texto aparece en la caja del chat para que lo revises antes de enviarlo.

El modelo **solo se carga la primera vez que pulsas el micrófono** (tarda menos de 1 s) y **se descarga de la memoria al salir
del proyecto**. Si dejas el proyecto abierto sin dictar, también se descarga a los 10 minutos. Cargado ocupa unos 45 MB.

No necesitas instalar nada: el motor de Whistle (1,5 MB, licencia Apache-2.0, ver `vendor/whistle`) va dentro de Tinta. El
modelo (17 MB) se descarga de Hugging Face **la primera vez que dictas** y se guarda en la carpeta `whistle` junto a
`config.toml`. Tinta comprueba su SHA-256 antes de usarlo. Si ya lo tienes porque instalaste el paquete de Python
`cactus-needle`, lo reutiliza sin descargar. Funciona en Windows x64 y en macOS (Apple Silicon e Intel; la primera vez macOS
pide permiso para el micrófono). En Linux el botón no aparece.

### Velocidad de compilación

Para que recompilar sea rápido, Tinta usa dos atajos en su copia aislada (nunca toca tus archivos):

- **Imágenes PNG.** Al generar el PDF, el compilador volvía a comprimir cada PNG en cada compilación (una foto de 2 MB costaba
  unos 2,5 s). Ahora Tinta convierte cada PNG a PDF una sola vez y solo lo repite si la imagen cambia. Se ve igual, pero el PDF
  final puede pesar un poco más (en una prueba, 2,4 MB en vez de 2,1 MB). Los PNG entrelazados o con transparencia de tipo
  `tRNS` no se convierten. Si el proyecto tiene uno de esos, o trae su propio `graphics.cfg`, todas las imágenes se usan tal
  cual.
- **Pasadas de LaTeX.** Tinta reutiliza los `.aux`, `.toc`, etc. de la última compilación correcta, de modo que normalmente
  basta una pasada en vez de dos. Esos archivos pasan la misma comprobación de seguridad que tu código. Si con ellos la
  compilación falla, Tinta repite sin ellos, así que el resultado es el mismo que sin el atajo.

En un documento de 4 páginas con una foto de 2,2 MB, recompilar bajó de unos 3,8 s a 0,9 s.

### Biblioteca de papers

En la portada, **Biblioteca** guarda los papers que te interesan, separados de tus proyectos:

- **Añadir paper:** eliges o arrastras el PDF y escribes el título (si el PDF lo trae en sus datos, se rellena solo) y el tema.
  La URL y la cita son opcionales. Los temas salen como etiquetas para filtrar, y puedes buscar por título.
- **Traducir al español:** traduce el paper en tu equipo, sin internet y sin que el texto salga de él. La primera vez descarga
  el traductor (unos 370 MB, una sola vez) y comprueba su SHA-256. Un paper de 15 páginas tarda alrededor de 1,5 minutos. La
  traducción sigue aunque cierres la ventana y, si se corta, continúa donde se quedó.
- **Lado a lado:** el original a la izquierda y la traducción a la derecha, con el desplazamiento sincronizado. También puedes
  ver solo uno de los dos. **Aparte** abre solo la traducción en otra ventana, para ponerla en otra pantalla.
- La traducción se guarda como un segundo PDF, que puedes descargar desde el menú ⋯ junto con el original.

**Qué no se traduce:** figuras, fórmulas, tablas de números y la bibliografía (desde «References») se quedan como en el
original. Si al traducir una frase se pierde algún símbolo, número o referencia (`[27]`, `√dk`, `α = 0.6`…), esa frase se queda
en inglés: es preferible a una traducción que cambie la fórmula.

Los papers se guardan en la carpeta oculta `.biblioteca` dentro de tu carpeta de proyectos. Nada de la biblioteca se ve desde
los enlaces de invitación.

### Respaldo en la nube

En la portada, **Nube** copia tus proyectos a un almacenamiento tuyo (un bucket o una carpeta WebDAV) para tener una copia
fuera del equipo y, si quieres, traer los cambios hechos desde otro. Tinta no ofrece almacenamiento propio: el servicio y la
cuenta son tuyos.

**Proveedores.** Eliges uno, rellenas el formulario y pulsas *Probar*. Cada uno enlaza su guía de «¿Dónde consigo las claves?»:

| Proveedor | Tipo | Dónde se consiguen las claves |
|---|---|---|
| Backblaze B2 | S3 | <https://www.backblaze.com/docs/cloud-storage-create-and-manage-app-keys> |
| Cloudflare R2 | S3 | <https://developers.cloudflare.com/r2/api/tokens/> |
| Amazon S3 | S3 | <https://docs.aws.amazon.com/IAM/latest/UserGuide/id_credentials_access-keys.html> |
| Wasabi | S3 | <https://docs.wasabi.com/docs/creating-a-new-access-key> |
| Otro S3 (MinIO…) | S3 | endpoint, región (opcional), bucket y claves de tu servidor |
| Koofr | WebDAV | <https://koofr.eu/help/koofr_with_webdav/> |
| Nextcloud | WebDAV | <https://docs.nextcloud.com/server/latest/user_manual/en/files/access_webdav.html> |
| Otro WebDAV | WebDAV | URL de la carpeta, usuario y contraseña de tu servidor |

Solo se admite HTTPS (y `http://localhost` o `http://127.0.0.1` para pruebas). En WebDAV usa una **contraseña de aplicación**,
no la de tu cuenta.

> **Backblaze B2:** crea una *application key* limitada a **un solo bucket** y úsala en Tinta. No uses la *master application
> key*: si se filtrara, daría acceso a toda tu cuenta, mientras que la clave de un bucket solo da acceso a ese.

**Varios destinos y el principal.** Puedes configurar más de un destino; Tinta sube a todos. Uno es el **principal**: es el que
se lee para traer cambios, detectar borrados y unir versiones. Los demás reciben lo mismo como copia adicional, y uno que
estuvo caído se pone al día en el siguiente respaldo. Puedes cambiar de principal cuando quieras.

**Cuándo se respalda.**

- **Al guardar:** sube tras 60 s sin guardados, como máximo una vez por minuto.
- **Cada N minutos:** 5, 15, 30 o 60.
- **Solo manual:** únicamente con **Respaldar ahora**.
- Además, al arrancar Tinta y, con *Sincronizar* activo, al abrir un proyecto. Sin red se reintenta con espera creciente y el
  destino queda como «Pendiente».
- Cada proyecto tiene la casilla *No respaldar este proyecto* (solo afecta a este equipo).

**Sincronizar.** Si lo activas, antes de subir Tinta trae los cambios que otro equipo subió al destino principal y los une con
los tuyos (a tres bandas, por líneas). Los proyectos que existen en la nube y no en este equipo se descargan solos. Con
*Sincronizar* desactivado, Tinta solo sube.

**Conflictos.** Si tú y otro equipo cambiaron las mismas líneas de un archivo (o un archivo binario distinto, o uno borrado en
un lado y cambiado en el otro), Tinta **no sobrescribe nada**: el proyecto queda marcado con un aviso (también en el editor) y
deja de subir hasta que lo resuelvas. La vista de conflictos muestra cada trozo en disputa con tu versión y la de la nube, y por
cada uno eliges **Usar la mía**, **Usar la de la nube** o **Las dos**. En un archivo binario, *Las dos* guarda la de la nube
como una copia con otro nombre. Si algo cambió mientras decidías, Tinta te pide revisar de nuevo antes de aplicar.

**Borrar un proyecto.** Al eliminar desde la portada un proyecto respaldado, aparece la casilla **Borrarlo también de la
nube**.

- Si la marcas, el proyecto se marca como borrado en los destinos. En su siguiente sincronización, los demás equipos lo mueven
  a su Papelera si no tenían cambios sin subir. Si los tenían, **no lo tocan**, dejan de sincronizarlo y muestran un aviso.
- Si no la marcas, la copia en la nube se queda.
- En los dos casos, los commits y archivos del proyecto **siguen en la nube** hasta que los borres a mano desde tu proveedor (la
  carpeta `tinta/proyectos/<proyecto>/`; los objetos de `tinta/objetos/` pueden compartirse con otros proyectos). La limpieza
  automática solo actúa sobre los proyectos que siguen subiendo.
- Si un proyecto está abierto en el editor cuando llega la marca de borrado, no se mueve a la Papelera: se conserva con el
  aviso, como si tuviera cambios sin subir.

**Renombrar un proyecto.** El nombre nuevo viaja con los commits siguientes (lo verás en la lista de proyectos de la nube),
pero los demás equipos **conservan su nombre de carpeta**: el proyecto se reconoce por su id, no por el nombre. La casilla *No
respaldar* sigue al proyecto renombrado.

**Qué se sube y qué no.**

- Se sube todo el contenido del proyecto (fuentes, imágenes, bibliografía…), archivo por archivo; un archivo idéntico se sube
  una sola vez.
- No se sube nada oculto (lo que empieza por `.`): ni `.tinta/` (historial, estado local y salida de compilación) ni
  `.biblioteca/`. **La excepción** es el último PDF compilado, que viaja con el respaldo (hasta 100 MB) para poder verlo sin
  compilar, por ejemplo desde el móvil. Al traer cambios, Tinta **no** escribe ese PDF en tu disco: compilas el tuyo.
- Los archivos o carpetas cuyo nombre no es admitido no se respaldan; Tinta los lista en la tarjeta del proyecto para que los
  renombres.

**Seguridad de lo subido.** Las credenciales se guardan en tu equipo, en el archivo `nube.json` junto a los demás ajustes de
Tinta (con permisos privados), y nunca se muestran enteras: la interfaz solo enseña los últimos 4 caracteres. **Tinta no cifra
lo que sube**: los archivos y el PDF quedan en el almacenamiento tal cual, y su protección depende de tu proveedor y de tus
claves (cifrado en reposo del servicio, acceso restringido al bucket). No los subas a un destino en el que no confíes.

Si quieres escribir otro cliente, mira el [formato en la nube](#formato-en-la-nube).

### Apariencia

En la portada, **Configuración → Apariencia**: tema (el del sistema, claro u oscuro), tamaño de la letra del código y *PDF en
oscuro* (invierte los colores del PDF en pantalla cuando el tema es oscuro; el archivo no cambia). Se guarda en el navegador y
se aplica al momento.

### Configuración

`tinta config` te dice dónde está el archivo (en Windows, `%APPDATA%\Tinta\config\config.toml`; en macOS, dentro de
`~/Library/Application Support/`). Todas las claves son opcionales:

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

1. Abre el proyecto, pulsa **Invitar**, elige los **permisos del enlace** y pulsa **Crear enlace de invitación**. Tinta abre un
   túnel de Cloudflare (tarda unos segundos) y te da un enlace del tipo `https://palabras-al-azar.trycloudflare.com/join/…`.
2. Envíaselo a la otra persona por un canal privado. No necesita instalar nada: lo abre en su navegador, escribe su nombre y
   entra directamente al proyecto.
3. En la misma ventana ves los enlaces activos y quién entró con cada uno. Puedes **cambiar sus permisos** (se aplica al
   instante, incluso a quien ya está dentro), **Revocar** cada enlace o **Cerrar túnel**. Quien estuviera dentro se desconecta
   en el acto y ve el aviso «La sesión terminó».

Hay tres niveles de permisos:

| Permiso | Qué puede hacer el invitado |
|---|---|
| **Solo ver** | Ver el código y el PDF. No puede escribir, subir, borrar ni compilar (el servidor rechaza sus cambios aunque los intente enviar). |
| **Editor** | Ver, editar, subir imágenes y compilar. Es el nivel por defecto. |
| **Completo** | Lo mismo que editor y, además, **Clonar**: descargar una copia del proyecto en `.zip`, que puede importar en su propio Tinta o en Overleaf. |

Cada enlace nuevo es distinto. El invitado solo accede a **ese proyecto**: no puede ver tus otros proyectos, crear proyectos,
invitar a otros ni tocar el túnel. Lo que escribe se guarda en tu disco.

### Entrar desde la app de Tinta

Si el invitado tiene la app de escritorio, puede entrar sin pasar por el navegador: en la portada pulsa **Unirse**, pega el
enlace de invitación y escribe el nombre con el que va a entrar. El proyecto se abre en una ventana de Tinta y, si el enlace
tiene permiso **Completo**, **Clonar** copia el proyecto directamente en sus proyectos (con otro nombre si ya tiene uno igual) y
le ofrece abrirlo. El mismo enlace sigue sirviendo en el navegador para quien no tenga la app.

Esa ventana solo abre enlaces de invitación de Tinta (`https://….trycloudflare.com/join/…`) y no sale de esa página: cualquier
otro enlace se abre en el navegador.

## Seguridad

Lo que se ha hecho:

- **Solo `127.0.0.1`.** El servidor no escucha en la red local. Desde fuera solo se entra por el túnel de Cloudflare, y solo
  mientras esté abierto.
- **Local frente a invitado, por socket y no por cabeceras.** Tinta abre dos puertos, ambos en `127.0.0.1`: el tuyo y otro,
  aleatorio, al que solo se conecta `cloudflared`. Que una petición sea de invitado lo decide el puerto por el que llega, no una
  cabecera que se pueda falsificar. Además:
  - en tu puerto se comprueba `Host` (contra *DNS rebinding*) y `Origin` (contra CSRF y conexiones WebSocket desde otras webs);
  - en el del túnel se exige el `Host` y el `Origin` del túnel.
- **Tokens de invitación.** Son 256 bits del generador aleatorio del sistema operativo, y en memoria solo se guarda su hash
  SHA-256. El token se canjea una vez por una cookie de sesión `__Host-`, `HttpOnly`, `Secure` y `SameSite=Lax`, y desaparece de
  la barra de direcciones. Cada sesión vale solo para el proyecto invitado: hay una lista blanca de rutas por proyecto.
- **Revocación inmediata.** Revocar un enlace o cerrar el túnel invalida las sesiones y cierra los WebSocket abiertos.
- **`cloudflared` no queda huérfano.** Se mata al cerrar el túnel o con Ctrl+C. En Windows, además, va dentro de un *Job
  Object*, así que muere aunque Tinta se cierre de golpe.
- **Rutas.**
  - Todos los nombres se validan: nada de `..`, rutas absolutas, archivos ocultos, caracteres raros ni nombres reservados de
    Windows.
  - Las rutas se canonicalizan y se comprueba que quedan dentro del proyecto, también a través de enlaces simbólicos y
    *junctions*.
  - Los archivos ocultos y la carpeta interna `.tinta` no son accesibles.
  - Subir un archivo nunca pisa uno existente sin confirmación explícita.
- **Compilación aislada.**
  - Tectonic se ejecuta con `--untrusted` (sin `\write18` ni shell-escape).
  - Se compila sobre una **copia del proyecto** en la carpeta temporal del sistema, sin enlaces simbólicos ni archivos ocultos.
  - Una sola compilación a la vez por proyecto, con tiempo máximo.
- **Límites.** Hay tamaño máximo de subida y de documento editable, y tiempo máximo de compilación.
- **Cabeceras.** Se envían CSP, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer` y `nosniff`. La CSP solo admite scripts
  propios. Incluye `'wasm-unsafe-eval'`, que permite compilar WebAssembly (los descompresores de Parquet, que van dentro del
  propio Tinta) pero sigue prohibiendo `eval` de JavaScript.

### Limitaciones conocidas

- **TeX puede leer archivos fuera del proyecto, y Tectonic no lo impide.** Se comprobó con Tectonic 0.17: incluso con
  `--untrusted`, `\input{../../secreto}` o una ruta absoluta funcionan. Tinta lo mitiga de dos formas:
  1. **Compila sobre una copia aislada**, de modo que las rutas relativas no llegan a tu proyecto real.
  2. **Analiza el código antes de compilar** (`tex_check`):
     - Exige que `\input`, `\include`, `\includegraphics`, `\usepackage`, `\bibliography`, `\import`, `\lstinputlisting` y
       similares lleven una ruta relativa literal sin `..`.
     - Rechaza cualquier ruta absoluta (`/…`, `C:\…`, `~/…`).
     - Impide que `\input`, `\include`, `\lstinputlisting`, los lectores de tablas y similares lean **archivos binarios**
       (`.png`, `.pdf`, `.zip`…): esos archivos no se analizan, así que un texto TeX escondido dentro de ellos podría esquivar el
       filtro. Usarlos como imagen (`\includegraphics`) sigue permitido.
     - Los fuentes de los diagramas (`.mmd`) no se copian a la compilación: TeX solo ve el `.png`.
     - Prohíbe las primitivas que permiten leer archivos o construir nombres de comandos dinámicamente: `\openin`, `\read`,
       `\csname`, `\catcode`, `\scantokens`, `^^`, `\ExplSyntaxOn`, `\directlua`, etc.
     - **Plantillas de revistas.** Las clases y estilos oficiales (`sn-jnl.cls`, `sn-nature.bst`, `elsarticle.cls`…) usan
       `\csname` y `\catcode`, así que se bloquean. Si eres el usuario local, el panel de problemas muestra **Confiar en …**:
       Tinta guarda el SHA-256 del archivo en `.tinta/confianza.json` (los invitados no pueden tocar esa carpeta) y deja de
       analizarlo mientras su contenido no cambie. Si cambia, por ejemplo porque un invitado lo edita o sube otro con el mismo
       nombre, se vuelve a analizar. Solo se pueden aceptar archivos de apoyo (`.cls`, `.sty`, `.bst`, `.clo`, `.cfg`, `.def`,
       `.bbx`, `.cbx`, `.lbx`, `.dbx`), nunca un `.tex`.

  Aun así, **TeX es un lenguaje Turing-completo** y un filtro estático no puede garantizar que no exista una forma de
  esquivarlo. Por eso, invita solo a personas de confianza. El riesgo concreto es que un invitado malicioso consiga que el PDF
  incluya el contenido de un archivo de tu disco legible por tu usuario.

  Si desactivas `tex_check` (por ejemplo, para usar paquetes que lo necesiten), ese riesgo aumenta.
- **El enlace da acceso a cualquiera que lo tenga** hasta que lo revoques: no hay contraseña adicional. Envíalo por un canal
  privado.
- **El túnel lo opera Cloudflare.** El tráfico va cifrado (HTTPS) hasta Cloudflare, que lo termina y lo reenvía a tu equipo, así
  que Cloudflare técnicamente puede verlo. Las URL `trycloudflare.com` son aleatorias, pero no son secretas frente a Cloudflare.
- **macOS:** si Tinta muere de forma brusca (no con Ctrl+C, por ejemplo por `kill -9`), `cloudflared` podría seguir vivo hasta
  que lo cierres. Tus enlaces seguirían sin funcionar, porque las sesiones viven en la memoria de Tinta, pero el túnel quedaría
  abierto hacia un puerto vacío.
- **Sincronización con el disco:**
  - Entre leer y escribir un archivo hay una ventana mínima (milisegundos) en la que un cambio externo podría quedar fusionado
    en el siguiente ciclo en vez de en el actual. No se pierde texto, porque la fusión es a tres bandas, pero el orden puede
    variar.
  - Si borras en el disco un archivo que alguien tiene abierto, Tinta lo vuelve a crear con el contenido del editor la próxima
    vez que se escriba en él.
  - Para archivos muy grandes, el cálculo de diferencias tiene un tiempo máximo. Si se supera, el cambio se aplica por bloques
    más gruesos (correcto, pero menos fino al fusionar con lo que se esté escribiendo).
- **Biblioteca:** la traducción es automática y puede equivocarse, sobre todo con nombres propios y títulos cortos. El texto
  traducido se escribe con Times (o Helvetica) en la caja del párrafo original y, si no cabe, con letra más pequeña: la negrita,
  la cursiva y la letra de las fórmulas en línea no se conservan. Las notas al pie con fórmulas pueden quedar desordenadas. Los
  PDF escaneados (sin texto seleccionable) no se pueden traducir.
- **SyncTeX** usa la última compilación: si acabas de escribir y aún no ha recompilado, el salto puede desviarse unas líneas.

## Arquitectura

- **Backend:** Rust (`axum`, `tokio`).
  - Documentos colaborativos con CRDT `yrs`, a los que el navegador se conecta mediante el protocolo de `y-websocket`.
  - `notify` vigila el disco. Los cambios externos se convierten en operaciones del CRDT con `similar`, con una fusión a tres
    bandas contra el último estado guardado.
  - Tectonic y `cloudflared` se ejecutan como procesos hijos. El dictado (Whistle) y el traductor de la biblioteca (ONNX Runtime
    con `ort`, cargado dinámicamente) corren en procesos aparte del propio ejecutable que solo viven mientras se usan.
- **App de escritorio** (`desktop/`): Tauri 2. Arranca el mismo servidor dentro del proceso y lo muestra en una ventana con el
  WebView del sistema. La ventana solo puede navegar a `127.0.0.1` (los enlaces externos se abren en tu navegador) y no recibe
  ningún permiso de Tauri.
- **App para Android** (`mobile/`): Tauri 2, solo ARM64.
- **Respaldo en la nube** (`src/cloud/`): `format.rs` (formato de los datos, instantánea del proyecto y estado local),
  `engine.rs` (subida, unión y borrados por proyecto), `fold.rs` y `merge.rs` (unión de cabezas y de tres versiones por líneas),
  `s3.rs` (S3 con firma SigV4 sobre `sha2`, sin SDK), `webdav.rs`, `config.rs` (destinos y horario) y `scheduler.rs`
  (disparadores y reintentos). La API está en `src/server/cloud_api.rs` (solo en el router local) y la interfaz en
  `web/src/cloud/`.
- **Frontend:** TypeScript sin framework (CodeMirror 6, Yjs, `y-codemirror.next`, PDF.js; y, cargadas solo al usarlas, KaTeX,
  Mermaid, `read-excel-file`, `hyparquet` y `pdf-lib`), empaquetado con esbuild e incrustado en el binario con `rust-embed`.
- **Pruebas:** `cargo test` cubre las rutas de la API, los tokens y sesiones de invitado, el *path traversal*, el filtro de
  LaTeX, la sincronización con el disco (escribir mientras el archivo cambia en el disco sin perder texto), la compilación y
  SyncTeX. Las pruebas que necesitan Tectonic se omiten si no está instalado.

### Formato en la nube

Este apartado describe lo que Tinta escribe en el destino, para que otro cliente (por ejemplo, una app móvil) pueda leerlo.

<details>
<summary><b>Ver el formato completo</b></summary>

Todo vive bajo el prefijo `tinta/`, tanto en un bucket S3 como en una carpeta WebDAV:

```
tinta/formato.json                          {"version":1}
tinta/objetos/<sha256>                      contenido de un archivo (o del PDF), tal cual
tinta/proyectos/<proyecto>/<commit>.json    un commit: el estado completo del proyecto
tinta/proyectos/<proyecto>/borrado.json     marca de proyecto borrado a propósito
```

- `<sha256>` es el SHA-256 del contenido en hexadecimal minúscula (64 caracteres). Un objeto es inmutable: **comprueba siempre la
  huella de lo que descargas**.
- `<proyecto>` es un id estable de 16 caracteres hexadecimales (no el nombre de la carpeta, que puede cambiar).
- `formato.json` indica la versión del formato (hoy `1`). Tinta lo lee en cada sincronización y limpieza. Si no existe, lo
  escribe (`{"version":1}`) antes de su primera escritura en ese destino. Si su `version` es mayor que la que entiende, o el
  archivo está dañado, **no escribe ni borra nada** en ese destino y avisa (*Este destino usa un formato más nuevo de Tinta;
  actualiza la aplicación*); nunca lo sobrescribe. Otro cliente debe hacer lo mismo: si no existe, supón la versión 1; si es
  mayor que la que entiendes, no escribas.
- Los ids de commit, de proyecto y de dispositivo solo usan `0-9`, `a-z` y `-`.

**Commit** (`<commit>.json`, nunca se sobrescribe). El id es `<time en 10 dígitos>-<dispositivo>-<8 hex>`:

```json
{
  "id": "1763640000-pc-ana-3fa9c21b",
  "parents": ["1763639000-pc-ana-0b1c2d3e"],
  "name": "tesis",
  "device": "pc-ana",
  "device_name": "PC de Ana",
  "time": 1763640000,
  "files": {
    "main.tex": { "sha256": "<64 hex>", "size": 1234 },
    "img/fig1.png": { "sha256": "<64 hex>", "size": 20480 }
  },
  "pdf": { "path": "main.pdf", "sha256": "<64 hex>", "size": 98765 }
}
```

- `parents`: ids de los commits de los que parte (vacío en el primero; dos en una unión).
- `time`: segundos UNIX. `name`: nombre del proyecto al subir. `device` / `device_name`: id y nombre legible del equipo.
- `files`: **todos** los archivos del proyecto, por ruta relativa con `/` (sin `..`, sin partes ocultas). Cada valor es un
  **FileRef**, `{ "sha256", "size" }`, y su contenido es `tinta/objetos/<sha256>`.
- `pdf` es opcional (los commits antiguos no lo llevan): `path` es solo el nombre (`<principal>.pdf`, sin carpetas) y el
  contenido es el objeto `tinta/objetos/<sha256>`. No es un archivo del proyecto: no aparece en `files`.

**Deleted** (`borrado.json`):

```json
{ "time": 1763650000, "device": "pc-ana", "device_name": "PC de Ana", "last_commit": "1763640000-pc-ana-3fa9c21b" }
```

`last_commit` (puede ser `null`) es la última versión que ese equipo tenía respaldada. Si existe `borrado.json`, el proyecto está
borrado: un cliente de lectura no debería listarlo.

**Cabezas y unión.** Para saber cuál es la versión actual de un proyecto, lista `tinta/proyectos/<proyecto>/`, lee los `*.json`
que no sean `borrado.json` y quédate con las **cabezas**: los commits que no figuran en `parents` de ningún otro. Normalmente hay
una. Si dos equipos subieron a la vez hay varias, y la más reciente (por `time`, y por `id` si empatan) es la que se muestra.

Quien escribe y encuentra varias cabezas las une con un commit de dos padres. Por cada ruta toma el **ancestro común** más
reciente como base B, la versión propia L y la de la nube R:

- si L = R, no hace nada;
- si L = B, toma R;
- si R = B, conserva L;
- si cambiaron las dos, une **por líneas a tres bandas** (lo que se pisa es un conflicto que se deja al usuario).

Un cliente que solo lee no necesita unir. No hay bloqueos ni escrituras condicionales: los commits y objetos solo se añaden (y
los borra la limpieza).

**Retención.** Una limpieza ocasional borra commits y objetos, así que un cliente no debe suponer que una versión antigua sigue
ahí. Por proyecto se conservan: los 20 commits más recientes, todas las cabezas, los ancestros comunes de las cabezas (con la
cadena que los une) y las bases protegidas, que son **solo las del equipo que hace la limpieza** (la base de cada destino
registrada en ese equipo; las de otros equipos no se conocen). Un objeto de archivo se borra solo cuando ningún commit
conservado, de ningún proyecto, lo usa.

El **PDF** tiene un tope aparte: solo se guarda el de los 20 commits más recientes, las cabezas y las bases protegidas. En un
commit conservado más antiguo (p. ej. en una bifurcación que nunca se unió) el campo `pdf` puede nombrar un objeto que ya no
existe, y eso significa «sin PDF». La limpieza no toca los proyectos borrados (con `borrado.json`) ni los que ya no suben.
Descarga siempre por la huella del commit que acabas de leer y, si un objeto ya no está, vuelve a listar los commits.

**PDF.** Cada commit nuevo lleva el PDF compilado **desde la última sincronización del equipo que lo escribe**. Si no se recompiló
desde entonces, lleva el de su padre (en una unión, el de la cabeza más reciente que lo tenga). Un commit sin padre lleva el PDF
local, si existe. Un PDF de más de 100 MB no se sube. Consecuencias:

- el PDF puede ir un poco por detrás de las fuentes;
- un cliente antiguo que escribe commits sin conocer el campo puede quitarlo hasta que otro cliente más reciente recompile;
- si `pdf` falta (o su objeto ya no está, por la retención), no hay vista previa y habría que mostrar las fuentes.

**Receta de lectura (solo lectura).**

1. Lista `tinta/proyectos/` y, por cada `<proyecto>`, comprueba si existe `borrado.json` (si existe, omítelo).
2. Lee los `<commit>.json` de la carpeta y calcula las cabezas.
3. Toma la cabeza más reciente; su `name` es el título.
4. Para abrir un archivo, descarga `tinta/objetos/<sha256>` de `files[ruta]`, comprueba que su SHA-256 y su tamaño coinciden y
   úsalo. Para ver el PDF, haz lo mismo con `pdf.sha256` (si el objeto no existe, no hay PDF).
5. Valida las rutas (no deben llevar `..` ni partes ocultas) antes de escribir nada en disco.

</details>

## Créditos

- El dictado usa el motor de [Whistle](https://cactuscompute.com/blog/whistle), de Cactus Compute
  ([Apache-2.0](vendor/whistle/LICENSE)), incluido sin cambios en [`vendor/whistle`](vendor/whistle).
- El traductor de la biblioteca usa el modelo
  [opus-mt-tc-big-en-es](https://huggingface.co/Helsinki-NLP/opus-mt-tc-big-en-es) de Helsinki-NLP
  ([CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/)), convertido a ONNX int8 con `tools/convert-translator.py`, y
  [ONNX Runtime](https://github.com/microsoft/onnxruntime) 1.23.2 de Microsoft (MIT). Los dos se descargan de
  [Keiner-dev/tinta-traductor-en-es](https://huggingface.co/Keiner-dev/tinta-traductor-en-es) junto con sus licencias.
- Los logos de Backblaze, Cloudflare, Wasabi y Nextcloud de la pantalla de la nube son de
  [Simple Icons](https://simpleicons.org) ([CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)). Las marcas pertenecen
  a sus dueños y se usan solo para identificar los servicios. Amazon S3 y Koofr llevan un icono neutro propio.

## Licencia

[MIT](LICENSE)
