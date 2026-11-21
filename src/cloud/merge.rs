//! Unión de tres versiones por líneas (diff3). Nunca descarta un cambio de un lado:
//! lo que solo cambió uno se toma de ese lado y lo que chocan es un conflicto.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use similar::{capture_diff_slices, Algorithm, DiffTag};

/// Un tramo del resultado. Las líneas llevan su terminador (el de `local`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum Chunk {
    Same(Vec<String>),
    Conflict { local: Vec<String>, remote: Vec<String>, base: Vec<String> },
}

#[derive(Debug, PartialEq)]
pub enum Merged {
    Clean(String),
    Conflicts(Vec<Chunk>),
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Pick {
    Local,
    Remote,
    Both,
}

/// Cambio de un lado: sustituye `base[start..end]` por `new`.
struct Hunk {
    start: usize,
    end: usize,
    new: Vec<String>,
}

/// Fin de línea de un texto: CRLF si su primera línea termina en `\r\n`.
fn usa_crlf(t: &str) -> bool {
    t.find('\n').is_some_and(|i| i > 0 && t.as_bytes()[i - 1] == b'\r')
}

/// Líneas sin terminador, con CRLF normalizado a LF.
fn lineas(t: &str) -> Vec<String> {
    if t.is_empty() {
        return Vec::new();
    }
    let t = t.replace("\r\n", "\n");
    let mut v: Vec<String> = t.split('\n').map(str::to_string).collect();
    if v.last().is_some_and(|x| x.is_empty()) {
        v.pop();
    }
    v
}

/// Cambios de `base` a `side`, con los contiguos del mismo lado ya fundidos.
fn hunks(base: &[String], side: &[String]) -> Vec<Hunk> {
    let mut out: Vec<Hunk> = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, base, side) {
        let (tag, old, new) = op.as_tag_tuple();
        if tag == DiffTag::Equal {
            continue;
        }
        let nuevo = side[new].to_vec();
        match out.last_mut() {
            Some(h) if h.end == old.start => {
                h.end = old.end;
                h.new.extend(nuevo);
            }
            _ => out.push(Hunk { start: old.start, end: old.end, new: nuevo }),
        }
    }
    out
}

/// Aplica los cambios (ordenados, dentro de `s..e`) a `base[s..e]`.
fn aplicar(base: &[String], hs: &[&Hunk], s: usize, e: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = s;
    for h in hs {
        out.extend_from_slice(&base[pos..h.start]);
        out.extend(h.new.iter().cloned());
        pos = h.end;
    }
    out.extend_from_slice(&base[pos..e]);
    out
}

/// Une `local` y `remote`, que parten de `base`. Los cambios que tocan las mismas
/// líneas (o líneas contiguas) y no coinciden son un conflicto; el resto se une solo.
pub fn merge3(base: &str, local: &str, remote: &str) -> Merged {
    // El fin de línea y el salto final son los de local (o, si está vacío, los de los otros).
    let modelo = [local, remote, base].into_iter().find(|t| !t.is_empty()).unwrap_or("");
    let eol = if usa_crlf(modelo) { "\r\n" } else { "\n" };
    let termina = modelo.ends_with('\n');

    let (b, l, r) = (lineas(base), lineas(local), lineas(remote));
    let hl = hunks(&b, &l);
    let hr = hunks(&b, &r);

    // (inicio, fin, lado) de todos los cambios, por posición en la base.
    let mut todos: Vec<(&Hunk, bool)> = hl.iter().map(|h| (h, true)).chain(hr.iter().map(|h| (h, false))).collect();
    todos.sort_by_key(|(h, _)| (h.start, h.end));

    let con = |v: Vec<String>| -> Vec<String> { v.into_iter().map(|x| format!("{x}{eol}")).collect() };
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut hay_conflicto = false;
    let mut pos = 0;
    let mut i = 0;
    while i < todos.len() {
        let s = todos[i].0.start;
        let mut e = todos[i].0.end;
        let mut j = i + 1;
        // Se agrupan los cambios que se tocan (incluido el contacto en el borde).
        while j < todos.len() && todos[j].0.start <= e {
            e = e.max(todos[j].0.end);
            j += 1;
        }
        if s > pos {
            chunks.push(Chunk::Same(con(b[pos..s].to_vec())));
        }
        let grupo = &todos[i..j];
        let loc: Vec<&Hunk> = grupo.iter().filter(|(_, lado)| *lado).map(|(h, _)| *h).collect();
        let rem: Vec<&Hunk> = grupo.iter().filter(|(_, lado)| !*lado).map(|(h, _)| *h).collect();
        if rem.is_empty() {
            chunks.push(Chunk::Same(con(aplicar(&b, &loc, s, e))));
        } else if loc.is_empty() {
            chunks.push(Chunk::Same(con(aplicar(&b, &rem, s, e))));
        } else {
            let (vl, vr) = (aplicar(&b, &loc, s, e), aplicar(&b, &rem, s, e));
            if vl == vr {
                chunks.push(Chunk::Same(con(vl)));
            } else {
                hay_conflicto = true;
                chunks.push(Chunk::Conflict { local: con(vl), remote: con(vr), base: con(b[s..e].to_vec()) });
            }
        }
        pos = e;
        i = j;
    }
    if pos < b.len() {
        chunks.push(Chunk::Same(con(b[pos..].to_vec())));
    }

    // Sin salto final, la última línea del archivo no lleva terminador.
    if let (false, Some(ultimo)) = (termina, chunks.last_mut()) {
        {
            let quitar = |v: &mut Vec<String>| {
                if let Some(x) = v.last_mut() {
                    x.truncate(x.len() - eol.len());
                }
            };
            match ultimo {
                Chunk::Same(v) => quitar(v),
                Chunk::Conflict { local, remote, base } => {
                    quitar(local);
                    quitar(remote);
                    quitar(base);
                }
            }
        }
    }

    if hay_conflicto {
        // Los tramos Same contiguos se funden en uno.
        let mut out: Vec<Chunk> = Vec::new();
        for c in chunks {
            match (out.last_mut(), c) {
                (Some(Chunk::Same(a)), Chunk::Same(b)) => a.extend(b),
                (_, c) => out.push(c),
            }
        }
        Merged::Conflicts(out)
    } else {
        Merged::Clean(chunks.into_iter().flat_map(|c| match c { Chunk::Same(v) => v, Chunk::Conflict { .. } => unreachable!() }).collect())
    }
}

/// Compone el archivo con un `Pick` por conflicto, en orden. `Both` = local y luego remote.
pub fn resolve(chunks: &[Chunk], picks: &[Pick]) -> Result<String> {
    let n = chunks.iter().filter(|c| matches!(c, Chunk::Conflict { .. })).count();
    if picks.len() != n {
        bail!("Hay {n} conflictos y se recibieron {} decisiones", picks.len());
    }
    let crlf = chunks.iter().any(|c| match c {
        Chunk::Same(v) => v.iter().any(|x| x.ends_with("\r\n")),
        Chunk::Conflict { local, remote, base } => {
            local.iter().chain(remote).chain(base).any(|x| x.ends_with("\r\n"))
        }
    });
    let eol = if crlf { "\r\n" } else { "\n" };
    let mut out = String::new();
    let mut picks = picks.iter();
    let poner = |out: &mut String, v: &[String]| {
        for x in v {
            // Una línea final sin terminador seguida de más texto no puede quedar pegada.
            if !out.is_empty() && !out.ends_with('\n') {
                out.push_str(eol);
            }
            out.push_str(x);
        }
    };
    for c in chunks {
        match c {
            Chunk::Same(v) => poner(&mut out, v),
            Chunk::Conflict { local, remote, .. } => match picks.next().expect("contados arriba") {
                Pick::Local => poner(&mut out, local),
                Pick::Remote => poner(&mut out, remote),
                Pick::Both => {
                    poner(&mut out, local);
                    poner(&mut out, remote);
                }
            },
        }
    }
    Ok(out)
}

/// Texto editable: UTF-8 válido y sin bytes 0.
pub fn is_text(data: &[u8]) -> bool {
    !data.contains(&0) && std::str::from_utf8(data).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn cambios_en_partes_distintas_se_unen_solos() {
        let m = merge3("a\nb\nc\nd\n", "a\nB\nc\nd\n", "a\nb\nc\nD\n");
        assert_eq!(m, Merged::Clean("a\nB\nc\nD\n".into()));
    }

    #[test]
    fn mismo_cambio_en_los_dos_no_es_conflicto() {
        let m = merge3("a\nb\nc\n", "a\nX\nc\n", "a\nX\nc\n");
        assert_eq!(m, Merged::Clean("a\nX\nc\n".into()));
    }

    #[test]
    fn misma_linea_distinta_es_conflicto() {
        let m = merge3("a\nb\nc\n", "a\nL\nc\n", "a\nR\nc\n");
        assert_eq!(
            m,
            Merged::Conflicts(vec![
                Chunk::Same(v(&["a\n"])),
                Chunk::Conflict { local: v(&["L\n"]), remote: v(&["R\n"]), base: v(&["b\n"]) },
                Chunk::Same(v(&["c\n"])),
            ])
        );
    }

    #[test]
    fn insercion_en_el_mismo_sitio_es_conflicto() {
        let m = merge3("a\nc\n", "a\nL\nc\n", "a\nR\nc\n");
        match m {
            Merged::Conflicts(c) => assert!(c.contains(&Chunk::Conflict {
                local: v(&["L\n"]),
                remote: v(&["R\n"]),
                base: vec![]
            })),
            otro => panic!("{otro:?}"),
        }
    }

    #[test]
    fn crlf_contra_lf_no_es_conflicto() {
        let m = merge3("a\nb\nc\n", "a\r\nB\r\nc\r\n", "a\nb\nc\n");
        assert_eq!(m, Merged::Clean("a\r\nB\r\nc\r\n".into()));
        // y el cambio remoto en LF se une con el local en CRLF
        let m = merge3("a\nb\nc\n", "A\r\nb\r\nc\r\n", "a\nb\nC\n");
        assert_eq!(m, Merged::Clean("A\r\nb\r\nC\r\n".into()));
    }

    #[test]
    fn resolve_both_pone_local_y_luego_remote() {
        let Merged::Conflicts(c) = merge3("a\nb\nc\n", "a\nL\nc\n", "a\nR\nc\n") else { panic!() };
        assert_eq!(resolve(&c, &[Pick::Both]).unwrap(), "a\nL\nR\nc\n");
        assert_eq!(resolve(&c, &[Pick::Local]).unwrap(), "a\nL\nc\n");
        assert_eq!(resolve(&c, &[Pick::Remote]).unwrap(), "a\nR\nc\n");
    }

    #[test]
    fn resolve_con_picks_de_menos_es_error() {
        let Merged::Conflicts(c) = merge3("a\nb\nc\n", "a\nL\nc\n", "a\nR\nc\n") else { panic!() };
        assert!(resolve(&c, &[]).is_err());
        assert!(resolve(&c, &[Pick::Local, Pick::Local]).is_err());
    }

    #[test]
    fn is_text_rechaza_png() {
        assert!(!is_text(b"\x89PNG\r\n\x1a\n\0\0"));
        assert!(is_text("hola ñandú\n".as_bytes()));
        assert!(!is_text(&[0xff, 0xfe, b'a']));
        assert!(is_text(b""));
    }

    #[test]
    fn bordes_base_vacia_lados_vacios_y_sin_salto_final() {
        assert_eq!(merge3("", "a\n", "a\n"), Merged::Clean("a\n".into()));
        assert_eq!(merge3("", "", "r\n"), Merged::Clean("r\n".into()));
        assert_eq!(merge3("", "l\n", ""), Merged::Clean("l\n".into()));
        assert_eq!(merge3("", "", ""), Merged::Clean(String::new()));
        // sin salto final (según local)
        assert_eq!(merge3("a\nb\nc", "a\nb\nC", "A\nb\nc"), Merged::Clean("A\nb\nC".into()));
        // un lado borra todo, el otro no toca: gana el borrado
        assert_eq!(merge3("a\nb\n", "", "a\nb\n"), Merged::Clean(String::new()));
        assert_eq!(merge3("a\nb\n", "a\nb\n", ""), Merged::Clean(String::new()));
        // un lado borra todo, el otro edita: conflicto
        assert!(matches!(merge3("a\nb\n", "", "a\nB\n"), Merged::Conflicts(_)));
        assert!(matches!(merge3("a\nb\n", "a\nB\n", ""), Merged::Conflicts(_)));
    }

    // Generador determinista (LCG) para las pruebas de propiedades.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 33) as usize) % n
        }
    }

    fn join(l: &[String]) -> String {
        l.iter().map(|x| format!("{x}\n")).collect()
    }

    /// Edita `base` cambiando/borrando/insertando en posiciones al azar. Las líneas
    /// nuevas llevan una marca única (`tag`) para poder buscarlas en el resultado.
    fn editar(rng: &mut Lcg, base: &[String], tag: &str) -> Vec<String> {
        let mut out = base.to_vec();
        for k in 0..rng.next(4) {
            let n = out.len();
            match rng.next(3) {
                0 if n > 0 => {
                    let i = rng.next(n);
                    out[i] = format!("{tag}{k}-mod");
                }
                1 if n > 0 => {
                    out.remove(rng.next(n));
                }
                _ => {
                    let i = rng.next(n + 1);
                    out.insert(i, format!("{tag}{k}-ins"));
                }
            }
        }
        out
    }

    #[test]
    fn propiedades_con_casos_generados() {
        let mut rng = Lcg(42);
        let mut limpios = 0;
        for _ in 0..400 {
            let nb = rng.next(9);
            let base: Vec<String> = (0..nb).map(|i| format!("base{i}")).collect();
            let local = editar(&mut rng, &base, "L");
            let remote = editar(&mut rng, &base, "R");
            let (b, l, r) = (join(&base), join(&local), join(&remote));

            // identidades
            assert_eq!(merge3(&b, &l, &l), Merged::Clean(l.clone()));
            assert_eq!(merge3(&b, &b, &r), Merged::Clean(r.clone()));
            assert_eq!(merge3(&b, &l, &b), Merged::Clean(l.clone()));

            if let Merged::Clean(res) = merge3(&b, &l, &r) {
                limpios += 1;
                let lines: Vec<&str> = res.lines().collect();
                // lo añadido o modificado por cada lado aparece en el resultado
                for x in local.iter().filter(|x| x.starts_with('L')) {
                    assert!(lines.contains(&x.as_str()), "falta {x}\nb={b:?}\nl={l:?}\nr={r:?}\nres={res:?}");
                }
                for x in remote.iter().filter(|x| x.starts_with('R')) {
                    assert!(lines.contains(&x.as_str()), "falta {x}\nb={b:?}\nl={l:?}\nr={r:?}\nres={res:?}");
                }
                // una línea base que ningún lado conserva no debe reaparecer
                for x in &base {
                    if !local.contains(x) || !remote.contains(x) {
                        assert!(!lines.contains(&x.as_str()), "reapareció {x}\nb={b:?}\nl={l:?}\nr={r:?}");
                    }
                }
            }
        }
        assert!(limpios > 20, "pocos casos limpios: {limpios}");
    }
}
