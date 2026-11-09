//! Etiquetas, bibliografía y esquema del proyecto.

use tinta::symbols::{collect, parse_bib};
use tinta::{paths, projects};

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, std::path::PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    let dir = projects::create(&root, "p").unwrap();
    for (rel, text) in files {
        let full = dir.join(rel);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }
    (t, dir)
}

const MAIN: &str = r"\documentclass{article}
\begin{document}
\section{Introducción}\label{sec:intro}
Texto 50\% % \label{comentada}
\input{cap/uno}
\section[corto]{Resultados con \emph{énfasis}
  en dos líneas}
\begin{figure}
  \caption{Un gráfico bonito}
  \label{fig:grafico}
\end{figure}
\input{../fuera}
\include{cap/ciclo}
\end{document}
";

#[test]
fn outline_follows_inputs_in_reading_order() {
    let (_t, dir) = project(&[
        ("main.tex", MAIN),
        ("cap/uno.tex", "\\subsection{Dentro del capítulo}\n\\begin{equation}\\label{eq:euler}\\end{equation}\n"),
        ("cap/ciclo.tex", "\\subsection{Ciclo}\n\\input{cap/ciclo}\n\\input{main}\n"),
        ("suelto.tex", "\\section{No incluido}\\label{suelto:x}\n"),
    ]);
    let s = collect(&dir);
    let outline: Vec<(u8, &str, &str, u32)> = s.outline.iter().map(|h| (h.level, h.title.as_str(), h.file.as_str(), h.line)).collect();
    assert_eq!(outline, vec![
        (2, "Introducción", "main.tex", 3),
        (3, "Dentro del capítulo", "cap/uno.tex", 1),
        (2, "Resultados con énfasis en dos líneas", "main.tex", 6),
        (3, "Ciclo", "cap/ciclo.tex", 1),
    ]);

    let keys: Vec<&str> = s.labels.iter().map(|l| l.key.as_str()).collect();
    assert_eq!(keys, vec!["sec:intro", "eq:euler", "fig:grafico", "suelto:x"], "comentadas fuera, sueltas al final");
    let fig = s.labels.iter().find(|l| l.key == "fig:grafico").unwrap();
    assert_eq!((fig.context.as_str(), fig.file.as_str(), fig.line), ("Un gráfico bonito", "main.tex", 10));
    assert_eq!(s.labels[0].context, "Introducción");
}

#[test]
fn parses_bibtex_entries() {
    let bib = r#"
@string{jfm = "Journal of Fluid Mechanics"}
@Article{knuth1984,
  author  = {Donald E. Knuth},
  title   = {Literate {P}rogramming},
  journal = jfm,
  year    = 1984,
}
@book{lamport, title = "LaTeX: A Document Preparation System", author = "Leslie Lamport", date = {1994-01-01}}
@comment{ignorar}
"#;
    let e = parse_bib("refs.bib", bib);
    assert_eq!(e.len(), 2, "{e:?}");
    assert_eq!((e[0].key.as_str(), e[0].kind.as_str(), e[0].title.as_str(), e[0].author.as_str(), e[0].year.as_str()),
               ("knuth1984", "article", "Literate Programming", "Donald E. Knuth", "1984"));
    assert_eq!((e[1].key.as_str(), e[1].title.as_str(), e[1].year.as_str()), ("lamport", "LaTeX: A Document Preparation System", "1994"));
}

#[test]
fn collects_bib_files_of_the_project() {
    let (_t, dir) = project(&[("main.tex", MAIN), ("bib/refs.bib", "@misc{clave, title={Algo}}\n")]);
    let s = collect(&dir);
    assert_eq!(s.bib.len(), 1);
    assert_eq!((s.bib[0].key.as_str(), s.bib[0].file.as_str()), ("clave", "bib/refs.bib"));
}
