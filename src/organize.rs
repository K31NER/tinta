//! Favoritos y grupos de la portada. Se guardan en `<raíz>/.tinta-inicio.json`
//! (junto a los proyectos), no en el navegador: así sobreviven a cambios de
//! puerto y los comparten la app y la terminal. Solo los ve y cambia quien usa
//! Tinta en su equipo; los invitados no tienen acceso.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::paths;

const FILE: &str = ".tinta-inicio.json";
const MAX_GROUPS: usize = 100;
const MAX_ITEMS: usize = 2000;

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct Organize {
    #[serde(default)]
    pub favorites: Vec<String>,
    #[serde(default)]
    pub groups: Vec<Group>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Group {
    pub name: String,
    #[serde(default)]
    pub projects: Vec<String>,
}

/// Lecturas y escrituras de una en una (leer-modificar-escribir al renombrar).
static LOCK: Mutex<()> = Mutex::new(());

fn file(root: &Path) -> PathBuf {
    root.join(FILE)
}

fn read(root: &Path) -> Organize {
    std::fs::read(file(root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write(root: &Path, o: &Organize) -> Result<()> {
    let tmp = root.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(o)?)?;
    std::fs::rename(&tmp, file(root))?;
    Ok(())
}

fn dedup(v: &mut Vec<String>) {
    let mut seen = std::collections::HashSet::new();
    v.retain(|x| seen.insert(x.clone()));
}

/// Valida y normaliza lo que manda la portada.
pub fn clean(mut o: Organize) -> Result<Organize> {
    if o.groups.len() > MAX_GROUPS || o.favorites.len() > MAX_ITEMS {
        bail!("demasiados grupos o favoritos");
    }
    for p in &o.favorites {
        paths::validate_project_name(p)?;
    }
    dedup(&mut o.favorites);
    let mut names = std::collections::HashSet::new();
    for g in &mut o.groups {
        let name: String = g.name.chars().filter(|c| !c.is_control()).collect();
        g.name = name.trim().to_string();
        if g.name.is_empty() || g.name.chars().count() > 40 {
            bail!("el nombre del grupo debe tener entre 1 y 40 caracteres");
        }
        if !names.insert(g.name.to_lowercase()) {
            bail!("ya hay un grupo llamado «{}»", g.name);
        }
        if g.projects.len() > MAX_ITEMS {
            bail!("demasiados proyectos en un grupo");
        }
        for p in &g.projects {
            paths::validate_project_name(p)?;
        }
        dedup(&mut g.projects);
    }
    Ok(o)
}

/// Lo guardado, sin proyectos que ya no existen.
pub fn load(root: &Path) -> Organize {
    let _l = LOCK.lock().unwrap();
    let mut o = read(root);
    let exists = |n: &String| paths::project_dir(root, n).is_ok();
    o.favorites.retain(exists);
    for g in &mut o.groups {
        g.projects.retain(exists);
    }
    o
}

pub fn save(root: &Path, o: Organize) -> Result<Organize> {
    let o = clean(o)?;
    let _l = LOCK.lock().unwrap();
    write(root, &o)?;
    Ok(o)
}

/// Mantiene favoritos y grupos al renombrar (`new = Some`) o borrar un proyecto.
pub fn project_changed(root: &Path, old: &str, new: Option<&str>) {
    let _l = LOCK.lock().unwrap();
    let mut o = read(root);
    let before = o.clone();
    let fix = |v: &mut Vec<String>| {
        match new {
            Some(n) => v.iter_mut().filter(|x| *x == old).for_each(|x| *x = n.to_string()),
            None => v.retain(|x| x != old),
        }
        dedup(v);
    };
    fix(&mut o.favorites);
    for g in &mut o.groups {
        fix(&mut g.projects);
    }
    if o != before {
        let _ = write(root, &o);
    }
}
