//! Plantillas para proyectos nuevos. Cada una es un `main.tex` completo que
//! compila tal cual con Tectonic.

/// Identificador, y contenido de `main.tex`. La primera es la de por defecto.
pub const TEMPLATES: &[(&str, &str)] = &[
    ("articulo", crate::projects::TEMPLATE),
    ("trabajo", TRABAJO),
    ("informe", INFORME),
    ("presentacion", PRESENTACION),
    ("carta", CARTA),
    ("cv", CV),
    ("vacio", VACIO),
    ("visual-blanco", VISUAL_BLANCO),
    ("visual-trabajo", VISUAL_TRABAJO),
    ("visual-articulo", VISUAL_ARTICULO),
];

// Plantillas del modo Visual: la primera línea es la marca de modo y el preámbulo
// va entre marcas. El cuerpo solo usa formas que reconoce el analizador visual.

/// Visual: hoja en blanco con bloque de título.
const VISUAL_BLANCO: &str = r"% !TINTA modo=visual
\documentclass[11pt,a4paper]{article}
% !TINTA preámbulo (lo gestiona Tinta; lo que añadas debajo de «fin» se respeta)
\usepackage[spanish,es-noshorthands]{babel}
\usepackage[margin=2.5cm]{geometry}
\usepackage{graphicx,booktabs,xcolor,setspace,amsmath}
\usepackage{hyperref}
% !TINTA fin

\begin{document}

\title{Sin título}
\author{}
\date{\today}
\maketitle

Escribe aquí.

\end{document}
";

/// Visual: trabajo de clase con índice, lista, tabla y referencias.
const VISUAL_TRABAJO: &str = r"% !TINTA modo=visual
\documentclass[12pt,a4paper]{article}
% !TINTA preámbulo (lo gestiona Tinta; lo que añadas debajo de «fin» se respeta)
\usepackage[spanish,es-noshorthands]{babel}
\usepackage[margin=2.5cm]{geometry}
\usepackage{graphicx,booktabs,xcolor,setspace,amsmath}
\usepackage{hyperref}
% !TINTA fin

\begin{document}

\title{Título del trabajo}
\author{Tu nombre}
\date{\today}
\maketitle

\tableofcontents

\newpage

\section{Introducción}

Presenta el tema del trabajo y explica qué vas a tratar. Puedes usar \textbf{negrita} y \textit{cursiva}.

\section{Desarrollo}

Desarrolla aquí las ideas principales. Por ejemplo, una fórmula en línea como $x^2$.

\begin{itemize}
  \item Primera idea
  \item Segunda idea
\end{itemize}

\begin{table}[h]
  \centering
  \begin{tabular}{lrr}
    \toprule
    Concepto & Cantidad & Valor \\
    \midrule
    Primero & 10 & 2,5 \\
    Segundo & 20 & 4,0 \\
    \bottomrule
  \end{tabular}
  \caption{Una tabla de ejemplo.}
  \label{tab:ejemplo}
\end{table}

\section{Conclusiones}

Resume lo más importante que has encontrado.

\section{Referencias}

\begin{itemize}
  \item Apellido, N. (2020). Título del libro. Editorial.
  \item Apellido, N. (2021). Título del artículo. Nombre de la revista.
\end{itemize}

\end{document}
";

/// Visual: artículo con tres secciones.
const VISUAL_ARTICULO: &str = r"% !TINTA modo=visual
\documentclass[11pt,a4paper]{article}
% !TINTA preámbulo (lo gestiona Tinta; lo que añadas debajo de «fin» se respeta)
\usepackage[spanish,es-noshorthands]{babel}
\usepackage[margin=2.5cm]{geometry}
\usepackage{graphicx,booktabs,xcolor,setspace,amsmath}
\usepackage{hyperref}
% !TINTA fin

\begin{document}

\title{Título del artículo}
\author{Tu nombre}
\date{\today}
\maketitle

\section{Introducción}

Plantea el problema y el objetivo del artículo.

\section{Desarrollo}

Expón los argumentos y resultados, con \textbf{énfasis} donde haga falta.

\section{Conclusiones}

Cierra con las ideas principales.

\end{document}
";

/// Contenido de una plantilla (`None` si el identificador no existe).
pub fn get(id: &str) -> Option<&'static str> {
    TEMPLATES.iter().find(|(k, _)| *k == id).map(|(_, v)| *v)
}

/// Trabajo de clase: portada, índice, secciones y referencias.
const TRABAJO: &str = r"\documentclass[12pt,a4paper]{article}
\usepackage[spanish]{babel}
\usepackage[margin=2.5cm]{geometry}
\usepackage{graphicx}
\usepackage{booktabs}
\usepackage{setspace}
\usepackage{hyperref}
\onehalfspacing

\begin{document}

\begin{titlepage}
  \centering
  {\large Nombre de la institución\par}
  {\large Facultad o programa\par}
  \vfill
  {\LARGE\bfseries Título del trabajo\par}
  \vspace{1cm}
  {\large Asignatura\par}
  \vfill
  {\large Presentado por:}\par
  {\large Tu nombre\par}
  \vspace{1cm}
  {\large Presentado a:}\par
  {\large Nombre del docente\par}
  \vfill
  {\large Ciudad, \today\par}
\end{titlepage}

\tableofcontents
\newpage

\section{Introducción}
Presenta el tema, el contexto y el objetivo del trabajo.

\section{Desarrollo}
Escribe aquí el contenido principal.

\subsection{Un apartado}
Una tabla de ejemplo:

\begin{table}[h]
  \centering
  \begin{tabular}{lrr}
    \toprule
    Concepto & Cantidad & Valor \\
    \midrule
    Primero  & 10 & 2{,}5 \\
    Segundo  & 20 & 4{,}0 \\
    \bottomrule
  \end{tabular}
  \caption{Una tabla de ejemplo.}
  \label{tab:ejemplo}
\end{table}

\section{Conclusiones}
Resume lo aprendido.

\begin{thebibliography}{9}
\bibitem{ejemplo} Apellido, N. (2026). \emph{Título de la obra}. Editorial.
\end{thebibliography}

\end{document}
";

/// Informe largo o tesis: capítulos, resumen e índice.
const INFORME: &str = r"\documentclass[12pt,a4paper]{report}
\usepackage[spanish]{babel}
\usepackage[margin=2.5cm]{geometry}
\usepackage{graphicx}
\usepackage{amsmath}
\usepackage{booktabs}
\usepackage{hyperref}

\title{Título del informe}
\author{Tu nombre}
\date{\today}

\begin{document}
\maketitle

\begin{abstract}
Resumen del trabajo en un párrafo: qué se hizo, cómo y qué se encontró.
\end{abstract}

\tableofcontents

\chapter{Introducción}
Contexto, problema y objetivos.

\chapter{Marco teórico}
Conceptos y trabajos previos.

\chapter{Metodología}
Cómo se hizo el trabajo.

\chapter{Resultados}
Lo que se obtuvo.

\chapter{Conclusiones}
Cierre y trabajo futuro.

\begin{thebibliography}{9}
\bibitem{ejemplo} Apellido, N. (2026). \emph{Título de la obra}. Editorial.
\end{thebibliography}

\end{document}
";

/// Presentación con Beamer.
const PRESENTACION: &str = r"\documentclass[aspectratio=169]{beamer}
\usepackage[spanish]{babel}
\usepackage{graphicx}
\usetheme{metropolis}

\title{Título de la presentación}
\subtitle{Un subtítulo opcional}
\author{Tu nombre}
\date{\today}

\begin{document}

\maketitle

\begin{frame}{Contenido}
  \tableofcontents
\end{frame}

\section{Introducción}

\begin{frame}{Una diapositiva}
  \begin{itemize}
    \item Una idea por línea
    \item Frases cortas
    \item \alert{Resalta} lo importante
  \end{itemize}
\end{frame}

\begin{frame}{Dos columnas}
  \begin{columns}
    \begin{column}{0.5\textwidth}
      Texto a la izquierda.
    \end{column}
    \begin{column}{0.5\textwidth}
      Aquí puede ir una imagen con \texttt{includegraphics}.
    \end{column}
  \end{columns}
\end{frame}

\section{Cierre}

\begin{frame}{Conclusiones}
  Gracias.
\end{frame}

\end{document}
";

/// Carta formal.
const CARTA: &str = r"\documentclass[11pt,a4paper]{letter}
\usepackage[spanish]{babel}
\usepackage[margin=2.5cm]{geometry}

\signature{Tu nombre}
\address{Tu dirección \\ Ciudad}
\date{\today}

\begin{document}

\begin{letter}{Nombre del destinatario \\ Cargo \\ Institución}

\opening{Estimado señor o señora:}

Escribe aquí el motivo de la carta.

Un segundo párrafo con los detalles.

\closing{Atentamente,}

\end{letter}

\end{document}
";

/// Currículum de una página.
const CV: &str = r"\documentclass[11pt,a4paper]{article}
\usepackage[spanish]{babel}
\usepackage[margin=2cm]{geometry}
\usepackage{enumitem}
\usepackage{hyperref}
\pagestyle{empty}
\setlength{\parindent}{0pt}
\newcommand{\seccion}[1]{\vspace{10pt}{\large\bfseries #1}\par\vspace{2pt}\hrule\vspace{6pt}}
\newcommand{\puesto}[3]{\textbf{#1} \hfill #2\par\textit{#3}\par}

\begin{document}

{\LARGE\bfseries Tu nombre}\par
\vspace{4pt}
Ciudad, país \,·\, correo@ejemplo.com \,·\, +00 000 000 000

\seccion{Perfil}
Dos o tres líneas sobre quién eres y qué buscas.

\seccion{Experiencia}
\puesto{Cargo}{2024 -- actualidad}{Empresa, ciudad}
\begin{itemize}[leftmargin=*,nosep]
  \item Un logro concreto, con cifras si puedes.
  \item Otra responsabilidad.
\end{itemize}

\seccion{Educación}
\puesto{Título}{2020 -- 2024}{Universidad, ciudad}

\seccion{Habilidades}
Idiomas, herramientas y tecnologías.

\end{document}
";

/// Documento mínimo.
const VACIO: &str = r"\documentclass[11pt]{article}
\usepackage[spanish]{babel}

\begin{document}

Escribe aquí.

\end{document}
";

#[cfg(test)]
mod tests {
    /// Ninguna plantilla debe chocar con la validación de seguridad del compilador.
    #[test]
    fn templates_pass_the_security_check() {
        for (id, tex) in super::TEMPLATES {
            let found = crate::compile::texcheck::check_source("main.tex", tex);
            assert!(found.is_empty(), "{id}: {found:?}");
        }
    }
}
