use tinta::paths::{self, PathError};

fn root() -> (tempfile::TempDir, std::path::PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let r = paths::canonical(t.path()).unwrap();
    (t, r)
}

#[test]
fn project_names() {
    for ok in ["tesis", "Mi Tesis 2026", "artículo-final", "a_b.c"] {
        assert!(paths::validate_project_name(ok).is_ok(), "{ok}");
    }
    for bad in ["", ".", "..", ".oculto", "a/b", "a\\b", "C:", "con", "NUL.txt", "x ", "x.", "a:b", "%x", "a{b}"] {
        assert!(paths::validate_project_name(bad).is_err(), "{bad}");
    }
}

#[test]
fn rel_paths_reject_traversal() {
    for bad in [
        "../x", "a/../../x", "/etc/passwd", "C:/Windows", "C:\\Windows", "\\\\server\\x", "a\\..\\b",
        "a//b", "./a", ".tinta/build/main.pdf", "a/.git/config", "file.tex:stream", "",
    ] {
        assert!(paths::validate_rel_path(bad).is_err(), "debería rechazar {bad:?}");
    }
    for ok in ["main.tex", "cap/intro.tex", "img/fig 1.png"] {
        assert!(paths::validate_rel_path(ok).is_ok(), "{ok}");
    }
}

#[test]
fn resolve_existing_stays_inside() {
    let (_t, root) = root();
    std::fs::create_dir(root.join("p")).unwrap();
    std::fs::write(root.join("p/main.tex"), "x").unwrap();
    std::fs::write(root.join("secreto.txt"), "s").unwrap();
    let proj = paths::project_dir(&root, "p").unwrap();
    assert!(paths::resolve_existing(&proj, "main.tex").is_ok());
    assert!(paths::resolve_existing(&proj, "../secreto.txt").is_err());
    assert_eq!(paths::resolve_existing(&proj, "nada.tex"), Err(PathError::NotFound));
}

#[test]
fn project_dir_rejects_outside() {
    let (_t, root) = root();
    assert!(paths::project_dir(&root, "..").is_err());
    assert!(paths::project_dir(&root, "noexiste").is_err());
}

#[test]
fn resolve_for_write_creates_dirs_inside() {
    let (_t, root) = root();
    let p = paths::resolve_for_write(&root, "a/b/c.tex").unwrap();
    assert!(p.starts_with(&root));
    assert!(root.join("a/b").is_dir());
    assert!(paths::resolve_for_write(&root, "../fuera.tex").is_err());
}

#[cfg(unix)]
#[test]
fn symlink_escape_is_rejected() {
    let (_t, root) = root();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("s.txt"), "s").unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("link")).unwrap();
    assert_eq!(paths::resolve_existing(&root, "link/s.txt"), Err(PathError::Outside));
    assert_eq!(paths::resolve_for_write(&root, "link/nuevo.tex"), Err(PathError::Outside));
}

#[cfg(windows)]
#[test]
fn junction_escape_is_rejected() {
    // Las "junctions" de Windows no requieren privilegios de administrador.
    let (_t, root) = root();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("s.txt"), "s").unwrap();
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(root.join("link"))
        .arg(outside.path())
        .output()
        .unwrap();
    assert!(status.status.success(), "mklink falló");
    assert_eq!(paths::resolve_existing(&root, "link/s.txt"), Err(PathError::Outside));
    assert_eq!(paths::resolve_for_write(&root, "link/nuevo.tex"), Err(PathError::Outside));
}
