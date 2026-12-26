<p align="center">
  <img src="desktop/icons/icon.png" width="112" alt="Tinta logo">
</p>

<h1 align="center">Tinta</h1>

<p align="center">A local, collaborative, open source LaTeX editor.</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

<p align="center">
  <a href="https://github.com/K31NER/tinta/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/K31NER/tinta?style=flat"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-blue?style=flat"></a>
  <a href="#install"><img alt="Platforms: Windows, macOS and Android (viewer)" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Android%20(viewer)-555555?style=flat"></a>
  <a href="#architecture"><img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-b7410e?style=flat&logo=rust&logoColor=white"></a>
</p>

Tinta is a single program for Windows and macOS that lets you write LaTeX with the PDF next to it, on your own computer.
It compiles every time you save, without a full TeX distribution, and lets you invite someone to edit with you through a
temporary link. A companion Android app shows the projects you back up to the cloud.

Your projects are ordinary folders on your disk, and your documents never leave your computer unless you use a feature
that needs it: an active invitation (only the project you shared), [cloud backup](#cloud-backup) or the
[AI assistant](#ai-assistant).

> The interface and the terminal messages are currently **in Spanish only**. In this document, the real name of each
> button or menu is given in parentheses.

<p align="center">
  <a href="https://github.com/K31NER/tinta/releases/latest"><img alt="Download for Windows" src="https://img.shields.io/badge/Windows-Download-0078D6?style=for-the-badge&logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0id2hpdGUiPjxwYXRoIGQ9Ik0yIDMuNSAxMCAyLjR2OC4xSDJ6TTExIDIuMyAyMiAuOHY5LjdIMTF6TTIgMTEuNWg4djguMUwyIDE4LjV6TTExIDExLjVoMTF2OS43bC0xMS0xLjV6Ii8+PC9zdmc+"></a>
  <a href="https://github.com/K31NER/tinta/releases/latest/download/Tinta_macos-arm64.dmg"><img alt="Download for macOS with Apple Silicon" src="https://img.shields.io/badge/macOS-Apple%20Silicon-000000?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/K31NER/tinta/releases/latest/download/Tinta_macos-x64.dmg"><img alt="Download for macOS with Intel" src="https://img.shields.io/badge/macOS-Intel-555555?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/K31NER/tinta/releases/latest"><img alt="Download for Android" src="https://img.shields.io/badge/Android-APK-3DDC84?style=for-the-badge&logo=android&logoColor=white"></a>
</p>

<p align="center">
  <img src="capturas/editor.png" width="820" alt="The editor: project files on the left, LaTeX code with a second person's cursor in the middle and the compiled PDF on the right">
</p>

## Features

- **Code and PDF side by side**: LaTeX highlighting, autocompletion, errors underlined in the code and jumps from the code
  to the PDF and back.
- **Compiles on save** with [Tectonic](https://tectonic-typesetting.github.io), with no full TeX distribution to install.
- **[Real-time collaboration](#inviting-someone)**: you both edit at once and see each other's cursor. The other person only
  needs a browser.
- **[Visual mode](#visual-mode)**: write on a page, as in Word or Google Docs, while Tinta saves plain LaTeX.
- **[Formula, chart and diagram tools](#tools-bar-above-the-code)**: with live previews, and charts from CSV, JSON, Excel
  or Parquet.
- **[AI assistant](#ai-assistant)**: edits the document and repairs compilation errors using free OpenRouter models.
- **[Voice dictation](#voice-dictation)** in Spanish that runs on your computer.
- **[Paper library](#paper-library)**: stores papers and translates them from English to Spanish offline.
- **[Cloud backup](#cloud-backup)** to your own S3 bucket or WebDAV folder, with optional sync between computers.
- **Plain folders**: edit the same files with other tools (VS Code, Claude Code, git…) and Tinta merges the changes without
  losing what you are typing.

| Projects | Visual mode | Charts from data |
|---|---|---|
| ![Home screen with project thumbnails, favorites and groups](capturas/proyectos.png) | ![A report being edited on a page in Visual mode](capturas/visual.png) | ![Dialog that builds a bar chart from a CSV file](capturas/grafica.png) |

## Install

1. Download the file for your system from [Releases](https://github.com/K31NER/tinta/releases/latest).
2. Install [Tectonic](#requirements), which compiles the LaTeX.

Tinta comes in two forms with exactly the same editor:

- **Desktop app**, recommended: opens in its own window, with no browser or terminal. Closing the window saves everything
  and closes the tunnel and the invitations.
- **Terminal program** (`tinta`): opens the editor in your browser and closes with Ctrl+C. Useful for scripts, or if you
  prefer the browser.

### Desktop app

- **Windows:** `Tinta_x.y.z_x64-setup.exe`, which installs for your user only and needs no administrator rights. There is
  also an `.msi` (`Tinta_x.y.z_x64_es-ES.msi`). The installer is not signed: if Windows SmartScreen warns you, click
  *More info* → *Run anyway*.
- **macOS:** `Tinta_macos-arm64.dmg` (Apple Silicon) or `Tinta_macos-x64.dmg` (Intel), for macOS 11 or later. Drag **Tinta**
  to *Applications* and, since the app is not signed, run this once:

  ```sh
  xattr -dr com.apple.quarantine /Applications/Tinta.app
  ```

The app does not bundle a browser. It uses the system's web engine: **WebView2** on Windows (already included in Windows 10
and 11) and **WebKit** on macOS. That is why the installers are only about 8 to 12 MB.

- **If you open the app twice,** the window that was already open gets the focus.
- **If port 4646 is taken** (for example, because `tinta` is open in a terminal), the app uses the next free port.
- **The download button** saves the PDF to your *Downloads* folder and opens it. **Export** (*Exportar*) saves the `.zip`
  there and shows it in Explorer or Finder. Tinta writes the file itself, without going through the WebView's download.

### Requirements

| Program | What for | Windows | macOS |
|---|---|---|---|
| **tectonic** | compiling the LaTeX (required) | `scoop install tectonic` or `winget install TectonicTypesetting.Tectonic` | `brew install tectonic` |
| **cloudflared** | inviting someone (optional) | `winget install Cloudflare.cloudflared` or `scoop install cloudflared` | `brew install cloudflared` |

On startup, Tinta checks that they are in the `PATH` and, if one is missing, tells you how to install it. On macOS, the app
also looks in the Homebrew folders (`/opt/homebrew/bin` and `/usr/local/bin`). Without `cloudflared`, everything works
except the **Invite** (*Invitar*) button.

The first compilation takes a little longer: Tectonic downloads the LaTeX packages it needs once and caches them.

### Android app (view only)

**`Tinta_x.y.z_android-arm64.apk`** (about 25 MB, for ARM64 phones with Android 8 or later) is for **reading on your phone
the projects you back up to the cloud** from your computer. It does not compile or edit. It does not need Tectonic, because
the PDF comes from the cloud with each backup.

- **Installing it:** open the `.apk` on the phone and allow *installing unknown apps* when Android asks.
- **Connecting it:** in the **Cloud** tab (*Nube*), add the same destination you use on your computer (for example Backblaze
  B2, with its region, bucket and keys). Projects are downloaded on their own when you open the app, every 15 minutes, and
  with **Sync** (*Sincronizar*).
- **Projects:** there is a search box, and each project has two tabs. **PDF** offers pinch to zoom, search and **Share**
  (*Compartir*), which opens the Android menu to send it or save it to Files or Drive. **Files** (*Archivos*) shows the
  `.tex`, `.bib` and images, read-only.
- **Download only:** the phone never uploads changes or deletes anything in the cloud. If you delete a project on your
  computer with "Delete it from the cloud too" (*Borrarlo también de la nube*), the phone removes its copy on the next sync.
  Without internet, you can still see the copies already downloaded. A project that is no longer in the cloud (for example,
  because you deleted it from the bucket by hand) shows **Remove from phone** (*Quitar del teléfono*).

### Terminal program

Download the package for your system from [Releases](https://github.com/K31NER/tinta/releases/latest):

- `tinta-windows-x64.zip`
- `tinta-macos-arm64.tar.gz` (Mac with Apple Silicon: M1, M2, M3…)
- `tinta-macos-x64.tar.gz` (Mac with Intel)

**Windows.** Unzip it and put `tinta.exe` in a folder that is in your `PATH`, for example `%USERPROFILE%\bin`. If Windows
SmartScreen warns you, click *More info* → *Run anyway*: the binary is not signed.

**macOS.**

```sh
tar -xzf tinta-macos-arm64.tar.gz
cd tinta-macos-arm64
xattr -d com.apple.quarantine tinta   # the binary is not signed; without this, Gatekeeper blocks it
sudo mv tinta /usr/local/bin/
```

### Build from source

You need stable Rust (<https://rustup.rs>) and Node.js 20 or later.

```sh
cd web && npm ci && npm run build && cd ..
cargo build --release
# the binary ends up in target/release/tinta (or tinta.exe on Windows)

# Desktop app and installers (in target/release/bundle/)
cd desktop && ../web/node_modules/.bin/tauri build
```

On macOS, the desktop app needs the Xcode command line tools (`xcode-select --install`).

The frontend (CodeMirror, Yjs, PDF.js) is packed inside the binary: no CDN is used at run time.

<details>
<summary><b>Building the Android APK</b></summary>

You also need JDK 17, the Android SDK and NDK (`ANDROID_HOME` and `NDK_HOME`) and the Rust target `aarch64-linux-android`
(`rustup target add aarch64-linux-android`). Then:

```sh
mobile/build-apk.sh   # leaves mobile/apk/Tinta_x.y.z_android-arm64.apk
```

The APK is signed with the key in `~/.tinta-android/keystore.properties` (`storeFile`, `keyAlias`, `password`), which is not
in the repository. On Windows, if *Developer Mode* is off, the script copies the library instead of linking it.

</details>

## Usage

```sh
tinta                  # same as "tinta open": starts and opens the browser
tinta open --no-browser
tinta new tesis        # creates ~/Tinta/tesis/main.tex from a template
tinta list             # lists the projects
tinta config           # shows the effective configuration and where its file is
tinta --dir D:\Latex --port 5000 open
```

The editor opens at `http://127.0.0.1:4646`. Each project is a subfolder of `~/Tinta` (on Windows, `C:\Users\<you>\Tinta`).
The main file is `main.tex`; if there is none, Tinta uses the first `.tex` in the root (alphabetically) that contains
`\documentclass`.

To close Tinta, press **Ctrl+C** in the terminal or close the window in the desktop app. Everything is saved, the tunnel
closes and all invitation links stop working.

### Home screen

- **New project:** *Nuevo* asks for a name and a **template**: article, coursework (cover, table of contents, table and
  references), report or thesis, presentation (Beamer), letter, résumé or blank.
- **View:** a grid with the first page of each project's last compiled PDF, or a list you can sort by name or date. The
  button is next to the search box and the choice is remembered. **/** or **Ctrl+K** go to the search box.
- **Thumbnails:** stored inside each project (`.tinta/thumb.jpg`) and redone on their own when the PDF changes.
- **Sidebar:** *Todos los proyectos* shows every project; *Favoritos* and each group filter them. The projects folder and
  **Settings** (*Configuración*) are at the bottom.
- **Favorites:** the star on each project. Favorites always come first in the list.
- **Groups:** the **+** next to *Grupos* creates one. To add or remove a project, open its menu (**⋯** or right click) →
  *Grupos…*; a project can be in several. Right click or *⋯* on a group to rename or delete it (deleting a group does not
  delete its projects).
- **Project menu:** also has *Renombrar* (rename), *Exportar en .zip* (export) and *Eliminar* (delete).
- Favorites and groups are saved in `.tinta-inicio.json`, inside the projects folder, and survive renaming or deleting
  projects. Guests have no access to them.

**Renaming and deleting.** You can also hover over a card to **rename** or **delete** the project. A deleted project goes to
the system's Recycle Bin or Trash, and you can recover it from there. You cannot rename or delete a project while it is open
in another window or a guest is using it. Doing so also revokes its invitations.

**Importing.** Click *Importar* (or drag the files onto the page). You can choose:

- a single `.tex`, together with its images or its `.bib` if you select them at the same time;
- a `.zip` with the whole project, which is how Overleaf and Prism export (*Menu → Download → Source*). If everything is
  inside one folder, that level is removed.

When importing a `.zip`, hidden files are ignored and paths that try to leave the folder are rejected. There is a limit of
5,000 files and 500 MB uncompressed. The size of the uploaded file is limited by `max_upload_mb`.

**Uninstalling.** In the installed desktop app, **Uninstall Tinta** (*Desinstalar Tinta*) is in **Settings**
(*Configuración*), at the bottom, under *Aplicación*. On Windows it opens the uninstaller; on macOS it moves the app to the
Trash. Your projects are not deleted.

### Visual mode

For writing as in Word or Google Docs without seeing LaTeX. When creating a project, choose **Visual** (it is remembered) and
one of its templates: blank (*En blanco*), coursework (*Trabajo de clase*) or article (*Artículo*). In the editor, the
**Visual | Código** switch next to the name changes the view at any time. It is a personal preference: one person can write
in Visual while another uses Code.

- **The page is the document.** What you write is saved right away as LaTeX in `main.tex`, the only source: there is no
  other hidden format. The first line, `% !TINTA modo=visual`, makes it open in Visual.
- **Toolbar:** undo and redo, style (normal text, Heading 1–3), bold, italic, underline, color, link, alignment, lists,
  indentation, image, table, formula, chart, diagram, footnote, page break, comment and **Format** (*Formato*: font, size,
  margins, line spacing and paper for the whole document). **Alt+F10** moves the focus to the toolbar, the arrow keys move
  along it and Escape returns to the page.
- **Shortcuts:** the ones from Word: **Ctrl+B/I/U**, **Ctrl+Alt+1/2/3** (headings) and **Ctrl+Alt+0** (normal),
  **Ctrl+Shift+8/7** (lists), **Tab/Shift+Tab** (indent, or next cell in a table), **Ctrl+K** (link), **Ctrl+Enter** (page
  break), **Shift+Enter** (line break), **Ctrl+Alt+M** (comment). And while typing: `# ` heading, `- ` list, `1. ` numbered
  list, `> ` quote.
- **Images:** use the button, paste or drag; they are uploaded to `figuras/`. The handle on the edge changes the width and
  the caption is written below.
- **Tables:** with a header row. When you are inside one, the toolbar shows *+ Fila*, *+ Col*, *− Fila*, *− Col* (add or
  remove rows and columns) and the column's alignment.
- **The PDF** is hidden to leave room for the page. **View PDF** (*Ver PDF*) compiles it and shows it to the side; the ×
  hides it again. If there is a LaTeX error, a banner above the page offers *Autoreparar* (auto-repair) or *Ver en Código*
  (view in Code).
- **What the page cannot show** (an unusual package, a custom environment…) appears as a gray "LaTeX" block that is kept as
  is; double-click to edit it. When you switch a document with such parts to Visual, Tinta warns you once.
- **The AI assistant** also works in Visual: it edits the `.tex` and the page updates on its own.
- **Read-only guests** see the page without the toolbar and cannot write.

**Not in this version** (use Code mode instead): merged cells and long tables that split across pages, columns, headers and
footers, configurable page numbering, bibliography with `.bib` and `\cite` (in Visual, references are written as a list),
several files with `\input` (a Visual project is a single `main.tex`; an `\input` appears as a LaTeX block) and real
pagination on the page (the PDF provides it). The font and size are chosen for the whole document in *Formato*, not for
stretches of text.

### In the editor

| Action | How |
|---|---|
| Compile now | **Ctrl/Cmd+S** or the *Compilar* button (it also compiles on its own shortly after you stop typing) |
| Go from the code to the PDF | **Alt+Enter** (once). With the target button above the PDF, Tinta *follows the cursor*: the part of the PDF for the line you are writing is marked in blue |
| Go from the PDF to the code | **double-click** the PDF |
| Go to an error | click the error in the panel below the PDF. The open file's errors and warnings are also **underlined in the code**, with a dot in the margin; hover to see the message |
| Hide warnings | *Ocultar advertencias* in the panel below the PDF (errors stay visible; it is remembered) |
| Resize the panels | drag the border between files, code and PDF (double-click: default size). The button on the left of the toolbar hides the files panel. It is remembered |
| New file | ➕ button in the *Archivos* panel (created in the target folder) |
| New folder | folder button in the *Archivos* panel (e.g. `figuras`); it becomes the **target** |
| Choose the target folder | click a folder: what you create or upload goes there (× to return to the root) |
| Rename or move | right click a file or folder → *Renombrar o mover…* and type the new path (e.g. `capitulos/intro.tex`). It never overwrites: if the path exists, it tells you |
| Delete a file or folder | trash button on hover, or right click → *Eliminar*. It goes to the system's Recycle Bin or Trash, so you can recover it. You cannot delete what someone is editing |
| Go to a file | **Ctrl/Cmd+P** (or the magnifier in the toolbar): type part of the name and Enter |
| Search the whole project | **Ctrl/Cmd+Shift+F**: searches every text file; Enter jumps to the match. **Tab** switches between files and search |
| Upload images | ⬆ button, or drag them to the *Archivos* panel (PNG, JPG, PDF, EPS); dropping them **on a folder** puts them in it |
| Cite or reference | type `\ref{` or `\cite{` and pick from the list (the project's `\label` tags and the entries in the `.bib` files) |
| Move around the document | *Esquema* (outline) panel: sections in reading order (it follows `\input`/`\include`); click to jump |
| Count words | above the PDF, next to the number of pages (counts the text of the compiled PDF) |
| View the PDF in another window | ↗ button above the PDF: continuous reading or **presentation** (one full-screen page; ← → or click to move, **P** changes mode, **F** full screen). It updates on its own when compiling. While it is open, the editor hides its preview and the code takes that space (the *PDF en otra ventana* button at the top shows it anyway); closing it brings the preview back |
| Zoom the PDF | **Ctrl/Cmd + wheel**, touchpad pinch, **Ctrl/Cmd with + − 0** (with the pointer over the PDF) or the zoom control in the bar. The zoom centers on the pointer |
| Search the PDF | 🔍 button above the PDF or **Ctrl/Cmd+F** (outside the code). It ignores case and accents; **Enter** and **Shift+Enter** move between matches |
| Copy text from the PDF | select it with the mouse, as in any viewer |
| Download the PDF | ⬇ button above the PDF |
| Export the project as `.zip` | **Export** (*Exportar*) in the top bar, or *Exportar en .zip* in the project's ⋯ menu on the home screen |
| Change your visible name | click your avatar (top right) |

You can also rename or move files in Explorer or Finder: Tinta detects the change.

#### More writing help

- **Autocompletion.** Typing a command (`\sec…`) shows the common ones with a short description. `\begin{` offers the
  environments and also writes the matching `\end{…}` and what goes inside (a figure with its `\caption`, a table with
  `booktabs`…). `\includegraphics{`, `\input{` and `\bibliography{` offer the project's files. **Tab** moves to the next gap
  and **Ctrl+Space** opens it by hand.
- **Pasting images.** Paste a screenshot (Ctrl+V) or drop an image on the code: it is uploaded to `figuras/`, its
  `\includegraphics` is inserted and `graphicx` is added if missing.
- **Comments.** The speech bubble button (or **Ctrl+Alt+M**) leaves a note above the cursor's line. It is a line of the
  document itself, `% NOTA [author · date]: text`: LaTeX ignores it, everyone editing sees it right away and it travels with
  the file. The *Comentarios* panel lists them; ✓ resolves one (deletes it).
- **Spell checker.** The *A✓* button turns on the system's checker (the Windows or macOS one, in Spanish). It also underlines
  some LaTeX commands: it is the browser's checker, not one made for LaTeX.
- **Version history.** The clock button shows the copies of the open file. Tinta saves one when you open it and, while it is
  being edited, at most one every 5 minutes (up to 120 per file, in `.tinta/history` inside the project). Choose one to see
  what has changed since then and restore it (Ctrl+Z undoes it). It is only for you: guests have no access.

### Tools (bar above the code)

All three insert their result **at the cursor** of the open `.tex` file and, if needed, add the required `\usepackage` to the
main file's preamble.

- **∑ Formula** (*Fórmula*). A palette of templates (fractions, roots, sums, integrals, matrices, cases…), Greek letters,
  operators, sets and full examples. You write LaTeX with a **live preview** (KaTeX) and insert it inline (`$…$`), centered
  (`\[…\]`) or numbered (`equation` with a `\label` to cite it). If you select a formula before opening it, it loads it for
  editing. **Ctrl+Enter** inserts.
- **▥ Chart** (*Gráfica*). A "mini Power BI": upload a **CSV/TSV, JSON, Excel (.xlsx) or Parquet** file (saved in `datos/`),
  pick a type (bars, horizontal bars, lines, area, scatter or pie), the column for the X axis and the value columns, and
  whether to group (sum, average or count per X) or sort. The preview updates right away. It is saved in
  `figuras/<name>.tex` as **PGFPlots code** (vector, in the document's typeface) inside a figure with `\caption` and
  `\label`. CSV files with `;` are read with a decimal comma (as Excel exports them in Spanish). Click a data file in the
  *Archivos* panel to open the tool with it.
- **◇ Diagram** (*Diagrama*). Flowcharts, sequence, state, class, entity-relationship, Gantt, mind maps, timelines… written
  in [Mermaid](https://mermaid.js.org) syntax with a live preview, and templates to start from. It is saved as
  `figuras/<name>.mmd` (the text) and `figuras/<name>.png` (a 3× image, sharp in print), and inserted with
  `\includegraphics`. To change it, click the `.mmd` in *Archivos*: saving regenerates the PNG and the document stays the
  same.

The libraries behind these tools (KaTeX, Mermaid, the Excel and Parquet readers) are only loaded when you open the tool, so
they do not slow down the editor.

Formula and Diagram have a **Generate** row (*Generar*) at the top: describe what you want in words (e.g. "the quadratic
formula" or "purchase process with a decision if there is stock") and the assistant writes the code. It is checked with KaTeX
or Mermaid before being shown; if it has an error, the model is asked to fix it once.

### AI assistant

A chat bar below the code (only on your computer; guests do not see it). It works like one more collaborator: it reads the
open file, the project's file list and the errors of the last compilation, and edits the document directly.

- Ask it for things like "change the title", "add an abstract at the beginning", "make a table with this data" or "put the
  photo `tienda.png` from *figuras* here". New content is inserted at the cursor.
- **Selection.** If you select a passage before writing, it appears above as *Selección* and the assistant changes only that.
  The ✕ discards it.
- **Review before applying.** The eye in the assistant's header changes the mode. When on, the assistant shows the changes
  (what it removes in red, what it adds in green) and does not touch the document until you click *Aplicar* (apply). When
  off, it applies them directly and *Ver los cambios* shows them afterwards.
- Each answer shows how many changes it applied and in which file, with **Undo** (*Deshacer*) and then Redo. It only undoes
  what the assistant did; what you wrote stays. If it uses `\includegraphics`, `booktabs`, `amsmath`… and the package is
  missing, it adds the `\usepackage` to the preamble and says so.
- **Auto-repair** (*Autoreparar*). When a compilation has errors or warnings, the problems panel shows this button. The
  assistant opens the file with the problem, fixes it with minimal changes and Tinta recompiles on its own. Warnings that
  are better left alone (a slightly wide box, for example) are only commented on.
- **Ctrl+I** goes to the chat. **Enter** sends, **Shift+Enter** adds a line break, **Esc** stops the answer. Each project's
  conversation is saved in this browser; **+** starts a new one.

It uses **free models from [OpenRouter](https://openrouter.ai)**. On the home screen, open **Settings** (*Configuración*, the
gear):

1. Your name (the one guests see).
2. Your OpenRouter API key. It is stored only on your computer, in `ajustes.json` next to `config.toml`, and never goes back
   to the browser (only its last 4 characters are shown).
3. The models you want to use, in order. The list only shows free ones (price 0). If one is overloaded or reached its limit,
   Tinta moves on to the next and tells you; at the end it always tries `openrouter/free`. *Probar* (test) sends a short
   question to check that the key and the models work.

Free models have daily usage limits and sometimes fail or answer slowly. The document's text is sent to OpenRouter and to the
model's provider: do not use it with confidential documents.

#### Voice dictation

The 🎤 button in the assistant's bar takes dictation in Spanish with [Whistle](https://cactuscompute.com/blog/whistle), a
17 MB speech-to-text model that runs on your computer (the audio never leaves it). Click to start talking and click again to
finish (2 minutes at most). The text appears in the chat box so you can review it before sending.

The model **is only loaded the first time you press the microphone** (it takes less than 1 s) and **is unloaded from memory
when you leave the project**. If you leave the project open without dictating, it is also unloaded after 10 minutes. Loaded,
it takes about 45 MB.

There is nothing to install: the Whistle engine (1.5 MB, Apache-2.0 license, see `vendor/whistle`) is inside Tinta. The model
(17 MB) is downloaded from Hugging Face **the first time you dictate** and saved in the `whistle` folder next to
`config.toml`. Tinta checks its SHA-256 before using it. If you already have it because you installed the `cactus-needle`
Python package, it is reused without downloading. It works on Windows x64 and macOS (Apple Silicon and Intel; the first time,
macOS asks for permission to use the microphone). On Linux the button does not appear.

### Compilation speed

To recompile quickly, Tinta uses two shortcuts in its isolated copy (it never touches your files):

- **PNG images.** When generating the PDF, the compiler recompressed every PNG on every compilation (a 2 MB photo cost about
  2.5 s). Tinta now converts each PNG to PDF once and only repeats it if the image changes. It looks the same, but the final
  PDF can be slightly larger (in one test, 2.4 MB instead of 2.1 MB). Interlaced PNGs or those with `tRNS` transparency are
  not converted. If the project has one of those, or brings its own `graphics.cfg`, all images are used as they are.
- **LaTeX passes.** Tinta reuses the `.aux`, `.toc`, etc. from the last successful compilation, so one pass is usually enough
  instead of two. Those files go through the same security check as your code. If compilation fails with them, Tinta repeats
  it without them, so the result is the same as without the shortcut.

In a 4-page document with a 2.2 MB photo, recompiling went from about 3.8 s to 0.9 s.

### Paper library

On the home screen, **Library** (*Biblioteca*) keeps the papers you are interested in, separate from your projects:

- **Add paper** (*Añadir paper*): choose or drag the PDF and write its title (filled in on its own if the PDF's data has it)
  and topic. The URL and the citation are optional. Topics appear as tags for filtering, and you can search by title.
- **Translate to Spanish** (*Traducir al español*): translates the paper on your computer, without internet and without the
  text leaving it. The first time, it downloads the translator (about 370 MB, only once) and checks its SHA-256. A 15-page
  paper takes around 1.5 minutes. The translation continues even if you close the window and, if interrupted, resumes where
  it left off.
- **Side by side** (*Lado a lado*): the original on the left and the translation on the right, with synchronized scrolling.
  You can also view just one of them. *Aparte* opens only the translation in another window, to put it on another screen.
- The translation is saved as a second PDF, which you can download from the ⋯ menu along with the original.

**What is not translated:** figures, formulas, tables of numbers and the bibliography (from "References" on) stay as in the
original. If translating a sentence loses a symbol, number or reference (`[27]`, `√dk`, `α = 0.6`…), that sentence stays in
English: that is better than a translation that changes the formula.

Papers are saved in the hidden `.biblioteca` folder inside your projects folder. Nothing in the library is visible through
invitation links.

### Cloud backup

On the home screen, **Cloud** (*Nube*) copies your projects to storage of your own (a bucket or a WebDAV folder) so you have
a copy outside your computer and, if you want, bring in changes made on another one. Tinta does not offer storage: the
service and the account are yours.

**Providers.** Choose one, fill in the form and click *Probar* (test). Each one links to its guide on where to get the keys:

| Provider | Type | Where to get the keys |
|---|---|---|
| Backblaze B2 | S3 | <https://www.backblaze.com/docs/cloud-storage-create-and-manage-app-keys> |
| Cloudflare R2 | S3 | <https://developers.cloudflare.com/r2/api/tokens/> |
| Amazon S3 | S3 | <https://docs.aws.amazon.com/IAM/latest/UserGuide/id_credentials_access-keys.html> |
| Wasabi | S3 | <https://docs.wasabi.com/docs/creating-a-new-access-key> |
| Other S3 (MinIO…) | S3 | your server's endpoint, region (optional), bucket and keys |
| Koofr | WebDAV | <https://koofr.eu/help/koofr_with_webdav/> |
| Nextcloud | WebDAV | <https://docs.nextcloud.com/server/latest/user_manual/en/files/access_webdav.html> |
| Other WebDAV | WebDAV | folder URL, user and password of your server |

Only HTTPS is accepted (plus `http://localhost` or `http://127.0.0.1` for testing). For WebDAV, use an **app password**, not
your account's.

> **Backblaze B2:** create an *application key* limited to **a single bucket** and use that one in Tinta. Do not use the
> *master application key*: if it leaked, it would give access to your whole account, while a bucket key only gives access to
> that bucket.

**Several destinations and the primary one.** You can set up more than one destination, and Tinta uploads to all of them. One
is the **primary**: it is the one read to bring in changes, detect deletions and merge versions. The others receive the same
as an additional copy, and one that was down catches up on the next backup. You can change the primary whenever you want.

**When it backs up.**

- **On save** (*Al guardar*): uploads after 60 s without saves, at most once a minute.
- **Every N minutes:** 5, 15, 30 or 60.
- **Manual only** (*Solo manual*): only with **Back up now** (*Respaldar ahora*).
- Also when Tinta starts and, with sync on, when you open a project. Without a network it retries with increasing waits and
  the destination is shown as "pending" (*Pendiente*).
- Each project has a "Do not back up this project" checkbox (*No respaldar este proyecto*), which only affects this computer.

**Sync** (*Sincronizar*). If you turn it on, before uploading Tinta brings in the changes another computer uploaded to the
primary destination and merges them with yours (three-way, by lines). Projects that exist in the cloud but not on this
computer are downloaded on their own. With sync off, Tinta only uploads.

**Conflicts.** If you and another computer changed the same lines of a file (or have a different binary file, or one deleted
on one side and changed on the other), Tinta **overwrites nothing**: the project is marked with a notice (also in the editor)
and stops uploading until you resolve it. The conflict view shows each disputed piece with your version and the cloud's, and
for each one you choose **Use mine** (*Usar la mía*), **Use the cloud's** (*Usar la de la nube*) or **Both** (*Las dos*). For
a binary file, *Las dos* saves the cloud's version as a copy with another name. If something changed while you were deciding,
Tinta asks you to review it again before applying.

**Deleting a project.** When you delete a backed-up project from the home screen, a **Delete it from the cloud too** checkbox
(*Borrarlo también de la nube*) appears.

- If you check it, the project is marked as deleted in the destinations. On their next sync, the other computers move it to
  their Recycle Bin or Trash if they had no changes left to upload. If they had some, they **do not touch it**, stop syncing
  it and show a notice.
- If you do not check it, the copy in the cloud stays.
- In both cases, the project's commits and files **stay in the cloud** until you delete them by hand from your provider (the
  `tinta/proyectos/<project>/` folder; the objects in `tinta/objetos/` may be shared with other projects). Automatic cleanup
  only acts on projects that are still uploading.
- If a project is open in the editor when the deletion mark arrives, it is not moved to the Trash: it is kept with the
  notice, as if it had changes left to upload.

**Renaming a project.** The new name travels with the following commits (you will see it in the list of cloud projects), but
the other computers **keep their folder name**: the project is recognized by its id, not by its name. The "Do not back up"
checkbox follows the renamed project.

**What is uploaded and what is not.**

- All the project's content is uploaded (sources, images, bibliography…), file by file; an identical file is uploaded once.
- Nothing hidden is uploaded (names starting with `.`): neither `.tinta/` (history, local state and compilation output) nor
  `.biblioteca/`. **The exception** is the last compiled PDF, which travels with the backup (up to 100 MB) so it can be
  viewed without compiling, for example from your phone. When bringing in changes, Tinta does **not** write that PDF to your
  disk: you compile your own.
- Files or folders whose name is not allowed are not backed up; Tinta lists them on the project's card so you can rename them.

**Security of what is uploaded.** Credentials are stored on your computer, in the `nube.json` file next to Tinta's other
settings (with private permissions), and are never shown in full: the interface only shows the last 4 characters. **Tinta
does not encrypt what it uploads**: the files and the PDF are stored as they are, and their protection depends on your
provider and your keys (the service's encryption at rest, restricted access to the bucket). Do not upload them to a
destination you do not trust.

If you want to write another client, see [Cloud storage format](#cloud-storage-format).

### Appearance

On the home screen, **Settings → Appearance** (*Configuración → Apariencia*): theme (system, light or dark), code font size
and dark PDF (*PDF en oscuro*, which inverts the PDF's colors on screen when the theme is dark; the file does not change). It
is saved in the browser and applied right away.

### Configuration

`tinta config` tells you where the file is (on Windows, `%APPDATA%\Tinta\config\config.toml`; on macOS, inside
`~/Library/Application Support/`). All keys are optional:

```toml
dir = "D:/Documentos/Latex"   # root folder of the projects
port = 4646                   # local port
compile_timeout_secs = 60     # maximum compilation time; after that, Tectonic is killed
max_upload_mb = 20            # maximum size of an uploaded or edited file
tex_check = true              # security check of the code before compiling (see below)
```

The order of priority is:

1. `--dir` and `--port` on the command line.
2. The `TINTA_DIR` and `TINTA_PORT` environment variables, which also work for the desktop app.
3. The configuration file.

## Inviting someone

1. Open the project, click **Invite** (*Invitar*), choose the **link's permissions** and click **Create invitation link**
   (*Crear enlace de invitación*). Tinta opens a Cloudflare tunnel (it takes a few seconds) and gives you a link like
   `https://random-words.trycloudflare.com/join/…`.
2. Send it to the other person through a private channel. They do not need to install anything: they open it in their browser,
   type their name and go straight into the project.
3. In the same window you see the active links and who came in with each one. You can **change their permissions** (applied
   instantly, even to someone already inside), **Revoke** (*Revocar*) each link or **Close tunnel** (*Cerrar túnel*). Anyone
   inside is disconnected at once and sees the notice "The session ended" (*La sesión terminó*).

There are three permission levels:

| Permission | What the guest can do |
|---|---|
| **View only** (*Solo ver*) | See the code and the PDF. They cannot write, upload, delete or compile (the server rejects their changes even if they try to send them). |
| **Editor** | View, edit, upload images and compile. This is the default level. |
| **Full** (*Completo*) | The same as editor, plus **Clone** (*Clonar*): download a copy of the project as `.zip`, which they can import into their own Tinta or into Overleaf. |

Each new link is different. The guest can only access **that project**: they cannot see your other projects, create projects,
invite others or touch the tunnel. What they write is saved on your disk.

### Joining from the Tinta app

A guest with the desktop app can join without going through the browser: on the home screen, click **Join** (*Unirse*), paste
the invitation link and type the name to join with. The project opens in a Tinta window and, if the link has **Full**
permission, **Clone** copies the project straight into their projects (with another name if they already have one with that
name) and offers to open it. The same link still works in the browser for anyone without the app.

That window only opens Tinta invitation links (`https://….trycloudflare.com/join/…`) and does not leave that page: any other
link opens in the browser.

## Security

What has been done:

- **Only `127.0.0.1`.** The server does not listen on the local network. From outside, the only way in is the Cloudflare
  tunnel, and only while it is open.
- **Local versus guest, by socket and not by headers.** Tinta opens two ports, both on `127.0.0.1`: yours and another, random
  one, that only `cloudflared` connects to. Whether a request comes from a guest is decided by the port it arrives on, not by
  a header that could be forged. In addition:
  - on your port, `Host` (against *DNS rebinding*) and `Origin` (against CSRF and WebSocket connections from other sites) are
    checked;
  - on the tunnel's port, the tunnel's `Host` and `Origin` are required.
- **Invitation tokens.** They are 256 bits from the operating system's random generator, and only their SHA-256 hash is kept
  in memory. The token is exchanged once for a `__Host-`, `HttpOnly`, `Secure` and `SameSite=Lax` session cookie and
  disappears from the address bar. Each session is only valid for the invited project: there is an allowlist of routes per
  project.
- **Immediate revocation.** Revoking a link or closing the tunnel invalidates the sessions and closes the open WebSockets.
- **`cloudflared` is not left orphaned.** It is killed when the tunnel closes or with Ctrl+C. On Windows it also runs inside a
  *Job Object*, so it dies even if Tinta closes abruptly.
- **Paths.**
  - All names are validated: no `..`, absolute paths, hidden files, odd characters or reserved Windows names.
  - Paths are canonicalized and checked to stay inside the project, also through symbolic links and *junctions*.
  - Hidden files and the internal `.tinta` folder are not accessible.
  - Uploading a file never overwrites an existing one without explicit confirmation.
- **Isolated compilation.**
  - Tectonic runs with `--untrusted` (no `\write18` or shell escape).
  - It compiles a **copy of the project** in the system's temporary folder, without symbolic links or hidden files.
  - Only one compilation at a time per project, with a maximum time.
- **Limits.** There is a maximum upload size, a maximum editable document size and a maximum compilation time.
- **Headers.** CSP, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer` and `nosniff` are sent. The CSP only allows
  Tinta's own scripts. It includes `'wasm-unsafe-eval'`, which allows compiling WebAssembly (the Parquet decompressors, which
  are inside Tinta itself) but still forbids JavaScript `eval`.

### Known limitations

- **TeX can read files outside the project, and Tectonic does not prevent it.** This was checked with Tectonic 0.17: even with
  `--untrusted`, `\input{../../secreto}` or an absolute path work. Tinta mitigates it in two ways:
  1. **It compiles an isolated copy**, so relative paths do not reach your real project.
  2. **It analyzes the code before compiling** (`tex_check`):
     - It requires `\input`, `\include`, `\includegraphics`, `\usepackage`, `\bibliography`, `\import`, `\lstinputlisting`
       and similar commands to have a literal relative path without `..`.
     - It rejects any absolute path (`/…`, `C:\…`, `~/…`).
     - It prevents `\input`, `\include`, `\lstinputlisting`, table readers and similar commands from reading **binary files**
       (`.png`, `.pdf`, `.zip`…): those files are not analyzed, so TeX text hidden inside them could get around the filter.
       Using them as an image (`\includegraphics`) is still allowed.
     - Diagram sources (`.mmd`) are not copied to the compilation: TeX only sees the `.png`.
     - It forbids the primitives that can read files or build command names dynamically: `\openin`, `\read`, `\csname`,
       `\catcode`, `\scantokens`, `^^`, `\ExplSyntaxOn`, `\directlua`, etc.
     - **Journal templates.** Official classes and styles (`sn-jnl.cls`, `sn-nature.bst`, `elsarticle.cls`…) use `\csname`
       and `\catcode`, so they are blocked. If you are the local user, the problems panel shows **Trust …** (*Confiar en …*):
       Tinta saves the file's SHA-256 in `.tinta/confianza.json` (guests cannot touch that folder) and stops analyzing it as
       long as its content does not change. If it changes, for example because a guest edits it or uploads another with the
       same name, it is analyzed again. Only support files can be accepted (`.cls`, `.sty`, `.bst`, `.clo`, `.cfg`, `.def`,
       `.bbx`, `.cbx`, `.lbx`, `.dbx`), never a `.tex`.

  Even so, **TeX is a Turing-complete language** and a static filter cannot guarantee that there is no way around it. So only
  invite people you trust. The specific risk is that a malicious guest gets the PDF to include the content of a file on your
  disk that your user can read.

  If you turn off `tex_check` (for example, to use packages that need it), that risk increases.
- **The link gives access to anyone who has it** until you revoke it: there is no additional password. Send it through a
  private channel.
- **The tunnel is run by Cloudflare.** Traffic is encrypted (HTTPS) up to Cloudflare, which terminates it and forwards it to
  your computer, so Cloudflare can technically see it. `trycloudflare.com` URLs are random, but they are not secret from
  Cloudflare.
- **macOS:** if Tinta dies abruptly (not with Ctrl+C, but for example with `kill -9`), `cloudflared` could stay alive until
  you close it. Your links would still not work, because sessions live in Tinta's memory, but the tunnel would stay open
  towards an empty port.
- **Disk sync:**
  - Between reading and writing a file there is a tiny window (milliseconds) in which an external change could be merged in
    the next cycle instead of the current one. No text is lost, because the merge is three-way, but the order may vary.
  - If you delete from the disk a file that someone has open, Tinta creates it again with the editor's content the next time
    someone writes in it.
  - For very large files, computing the differences has a maximum time. If it is exceeded, the change is applied in coarser
    blocks (correct, but less fine-grained when merging with what is being typed).
- **Library:** the translation is automatic and can be wrong, especially with proper names and short titles. The translated
  text is written in Times (or Helvetica) in the original paragraph's box, with smaller type if it does not fit: bold, italics
  and the typeface of inline formulas are not kept. Footnotes with formulas may come out scrambled. Scanned PDFs (without
  selectable text) cannot be translated.
- **SyncTeX** uses the last compilation: if you have just typed and it has not recompiled yet, the jump may be a few lines off.

## Architecture

- **Backend:** Rust (`axum`, `tokio`).
  - Collaborative documents with the `yrs` CRDT, which the browser connects to through the `y-websocket` protocol.
  - `notify` watches the disk. External changes are turned into CRDT operations with `similar`, using a three-way merge
    against the last saved state.
  - Tectonic and `cloudflared` run as child processes. Dictation (Whistle) and the library's translator (ONNX Runtime with
    `ort`, loaded dynamically) run in separate processes of the executable itself that only live while they are used.
- **Desktop app** (`desktop/`): Tauri 2. It starts the same server inside the process and shows it in a window with the
  system's WebView. The window can only navigate to `127.0.0.1` (external links open in your browser) and receives no Tauri
  permissions.
- **Android app** (`mobile/`): Tauri 2, ARM64 only.
- **Cloud backup** (`src/cloud/`): `format.rs` (data format, project snapshot and local state), `engine.rs` (upload, merge and
  deletions per project), `fold.rs` and `merge.rs` (merging heads, and three versions by lines), `s3.rs` (S3 with SigV4
  signing over `sha2`, without an SDK), `webdav.rs`, `config.rs` (destinations and schedule) and `scheduler.rs` (triggers and
  retries). The API is in `src/server/cloud_api.rs` (only on the local router) and the interface in `web/src/cloud/`.
- **Frontend:** TypeScript without a framework (CodeMirror 6, Yjs, `y-codemirror.next`, PDF.js; and, loaded only when used,
  KaTeX, Mermaid, `read-excel-file`, `hyparquet` and `pdf-lib`), bundled with esbuild and embedded in the binary with
  `rust-embed`.
- **Tests:** `cargo test` covers the API routes, guest tokens and sessions, path traversal, the LaTeX filter, disk sync
  (typing while the file changes on disk without losing text), compilation and SyncTeX. Tests that need Tectonic are skipped
  if it is not installed.

### Cloud storage format

This section describes what Tinta writes to the destination, so that another client (for example, a mobile app) can read it.

<details>
<summary><b>Show the full format</b></summary>

Everything lives under the `tinta/` prefix, both in an S3 bucket and in a WebDAV folder:

```
tinta/formato.json                          {"version":1}
tinta/objetos/<sha256>                      content of a file (or of the PDF), as is
tinta/proyectos/<project>/<commit>.json     a commit: the project's full state
tinta/proyectos/<project>/borrado.json      mark of a project deleted on purpose
```

- `<sha256>` is the SHA-256 of the content in lowercase hexadecimal (64 characters). An object is immutable: **always check
  the hash of what you download**.
- `<project>` is a stable id of 16 hexadecimal characters (not the folder's name, which can change).
- `formato.json` gives the format's version (currently `1`). Tinta reads it on every sync and cleanup. If it does not exist,
  Tinta writes it (`{"version":1}`) before its first write to that destination. If its `version` is higher than the one it
  understands, or the file is damaged, it **writes and deletes nothing** in that destination and warns you (*Este destino usa
  un formato más nuevo de Tinta; actualiza la aplicación*); it never overwrites it. Another client must do the same: if it
  does not exist, assume version 1; if it is higher than the one you understand, do not write.
- Commit, project and device ids only use `0-9`, `a-z` and `-`.

**Commit** (`<commit>.json`, never overwritten). The id is `<time in 10 digits>-<device>-<8 hex>`:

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

- `parents`: ids of the commits it starts from (empty in the first one; two in a merge).
- `time`: UNIX seconds. `name`: the project's name when uploading. `device` / `device_name`: the computer's id and readable
  name.
- `files`: **all** the project's files, by relative path with `/` (no `..`, no hidden parts). Each value is a **FileRef**,
  `{ "sha256", "size" }`, and its content is `tinta/objetos/<sha256>`.
- `pdf` is optional (old commits do not have it): `path` is only the name (`<main>.pdf`, without folders) and the content is
  the object `tinta/objetos/<sha256>`. It is not a project file: it does not appear in `files`.

**Deleted** (`borrado.json`):

```json
{ "time": 1763650000, "device": "pc-ana", "device_name": "PC de Ana", "last_commit": "1763640000-pc-ana-3fa9c21b" }
```

`last_commit` (can be `null`) is the last version that computer had backed up. If `borrado.json` exists, the project is
deleted: a read-only client should not list it.

**Heads and merging.** To find a project's current version, list `tinta/proyectos/<project>/`, read the `*.json` files other
than `borrado.json` and keep the **heads**: the commits that do not appear in the `parents` of any other. Normally there is
one. If two computers uploaded at once there are several, and the most recent (by `time`, and by `id` on a tie) is the one
shown.

Whoever writes and finds several heads merges them with a commit that has two parents. For each path it takes the most recent
**common ancestor** as base B, its own version L and the cloud's version R:

- if L = R, it does nothing;
- if L = B, it takes R;
- if R = B, it keeps L;
- if both changed, it does a **three-way merge by lines** (whatever overlaps is a conflict left to the user).

A client that only reads does not need to merge. There are no locks or conditional writes: commits and objects are only added
(and deleted by the cleanup).

**Retention.** An occasional cleanup deletes commits and objects, so a client must not assume that an old version is still
there. For each project, these are kept: the 20 most recent commits, all the heads, the heads' common ancestors (with the
chain that joins them) and the protected bases, which are **only those of the computer doing the cleanup** (the base of each
destination recorded on that computer; those of other computers are unknown). A file object is deleted only when no kept
commit, of any project, uses it.

The **PDF** has a separate limit: only the one from the 20 most recent commits, the heads and the protected bases is kept. In
an older kept commit (e.g. in a fork that was never merged) the `pdf` field may name an object that no longer exists, and that
means "no PDF". The cleanup does not touch deleted projects (with `borrado.json`) or those that no longer upload. Always
download by the hash in the commit you have just read and, if an object is gone, list the commits again.

**PDF.** Each new commit carries the PDF compiled **since the last sync of the computer writing it**. If it was not recompiled
since then, it carries its parent's (in a merge, that of the most recent head that has one). A commit without a parent carries
the local PDF, if there is one. A PDF over 100 MB is not uploaded. Consequences:

- the PDF may be slightly behind the sources;
- an old client that writes commits without knowing the field can remove it until a more recent client recompiles;
- if `pdf` is missing (or its object is gone because of retention), there is no preview and the sources should be shown.

**Reading recipe (read-only).**

1. List `tinta/proyectos/` and, for each `<project>`, check whether `borrado.json` exists (if so, skip it).
2. Read the folder's `<commit>.json` files and compute the heads.
3. Take the most recent head; its `name` is the title.
4. To open a file, download `tinta/objetos/<sha256>` from `files[path]`, check that its SHA-256 and size match, and use it. To
   view the PDF, do the same with `pdf.sha256` (if the object does not exist, there is no PDF).
5. Validate the paths (they must not have `..` or hidden parts) before writing anything to disk.

</details>

## Credits

- Dictation uses the [Whistle](https://cactuscompute.com/blog/whistle) engine by Cactus Compute
  ([Apache-2.0](vendor/whistle/LICENSE)), included unmodified in [`vendor/whistle`](vendor/whistle).
- The library's translator uses the [opus-mt-tc-big-en-es](https://huggingface.co/Helsinki-NLP/opus-mt-tc-big-en-es) model by
  Helsinki-NLP ([CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/)), converted to ONNX int8 with
  `tools/convert-translator.py`, and Microsoft's [ONNX Runtime](https://github.com/microsoft/onnxruntime) 1.23.2 (MIT). Both
  are downloaded from [Keiner-dev/tinta-traductor-en-es](https://huggingface.co/Keiner-dev/tinta-traductor-en-es) along with
  their licenses.
- The Backblaze, Cloudflare, Wasabi and Nextcloud logos on the cloud screen are from
  [Simple Icons](https://simpleicons.org) ([CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)). The trademarks
  belong to their owners and are used only to identify the services. Amazon S3 and Koofr have a neutral icon of our own.

## License

[MIT](LICENSE)
