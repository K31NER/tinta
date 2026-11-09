use tinta::compile::texcheck::check_source;

fn ok(src: &str) {
    let v = check_source("main.tex", src);
    assert!(v.is_empty(), "no debería rechazar:\n{src}\n{v:#?}");
}

fn bad(src: &str) {
    assert!(!check_source("main.tex", src).is_empty(), "debería rechazar:\n{src}");
}

#[test]
fn allows_normal_documents() {
    ok(r"\documentclass[11pt]{article}
\usepackage[utf8]{inputenc}
\usepackage{amsmath, graphicx}
\graphicspath{{img/}{figuras/}}
\begin{document}
Hola, mundo... y/o \\ otra línea~\cite{x}. Fig.~\ref{f}.
\input{capitulos/intro}
\include{cap2}
\input sec3
\includegraphics[width=0.5\textwidth]{img/foto.png}
\bibliography{refs}
\url{https://example.com/a/b}
$a/b$ y $\frac{1}{2}$, 50\% del total.
\end{document}");
}

#[test]
fn rejects_traversal_and_absolute() {
    bad(r"\input{../../secreto}");
    bad(r"\input{/etc/passwd}");
    bad(r"\input /etc/passwd");
    bad(r"\input{C:/Users/x/secreto}");
    bad(r"\include{cap/../../x}");
    bad(r"\includegraphics{../foto.png}");
    bad(r"\lstinputlisting{~/.ssh/id_rsa}");
    bad(r"\usepackage{../malo}");
    bad(r"\graphicspath{{/home/x/}}");
    bad(r"\addbibresource{/x.bib}");
    bad(r"\import{../}{secreto}");
    bad(r"\addplot table {/etc/hosts};");
}

#[test]
fn rejects_obfuscation() {
    bad(r"\def\x{/etc/passwd}\input\x");
    bad(r"\let\leer\input \leer{s}");
    bad(r"\expandafter\input\csname x\endcsname");
    bad(r"\newread\f\openin\f=secreto \read\f to\l");
    bad(r"\catcode`\|=0 |input{x}");
    bad(r"^^5cinput{x}");
    bad(r"\scantokens{\input{x}}");
    bad(r"\input{\string/etc/passwd}");
    bad(r"\lccode`\X=`\/ \lowercase{\input{Xetc}}");
    bad(r"\ExplSyntaxOn \file_get:nnN {x} {} \l_tmpa_tl");
    bad(r"\makeatletter\@@input secreto");
    bad(r"\immediate\write18{rm -rf}");
}

#[test]
fn reports_line_numbers() {
    let v = check_source("a.tex", "uno\ndos\n\\input{../x}\n");
    assert!(v.iter().all(|v| v.line == 3), "{v:?}");
}
