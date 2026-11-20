//! Abstracción del almacenamiento remoto (S3, WebDAV) y un backend en memoria para pruebas.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Futuro con caja que devuelve `anyhow::Result<T>` (permite usar `dyn Backend`).
pub type BoxFut<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = anyhow::Result<T>> + Send + 'a>>;

/// Almacén de objetos clave → bytes.
pub trait Backend: Send + Sync {
    fn put<'a>(&'a self, key: &'a str, data: Vec<u8>) -> BoxFut<'a, ()>;
    /// `None` = no existe.
    fn get<'a>(&'a self, key: &'a str) -> BoxFut<'a, Option<Vec<u8>>>;
    fn exists<'a>(&'a self, key: &'a str) -> BoxFut<'a, bool>;
    /// Claves completas bajo el prefijo, de forma recursiva.
    fn list<'a>(&'a self, prefix: &'a str) -> BoxFut<'a, Vec<String>>;
    /// Borrar lo que no existe no es un error.
    fn delete<'a>(&'a self, key: &'a str) -> BoxFut<'a, ()>;
}

/// Backend en memoria, con fallos inyectables en `put` (para pruebas).
#[derive(Default)]
pub struct MemBackend {
    datos: Mutex<BTreeMap<String, Vec<u8>>>,
    fallos_put: AtomicUsize,
    fallar_lecturas: AtomicBool,
}

impl MemBackend {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Hace fallar las próximas `n` llamadas a `put`.
    pub fn fail_next_puts(&self, n: usize) {
        self.fallos_put.store(n, Ordering::SeqCst);
    }

    /// Hace fallar `get`, `exists` y `list` mientras esté activo (destino caído).
    pub fn fail_reads(&self, on: bool) {
        self.fallar_lecturas.store(on, Ordering::SeqCst);
    }

    fn leer(&self) -> anyhow::Result<()> {
        if self.fallar_lecturas.load(Ordering::SeqCst) {
            anyhow::bail!("fallo simulado al leer");
        }
        Ok(())
    }

    pub fn keys(&self) -> Vec<String> {
        self.datos.lock().unwrap().keys().cloned().collect()
    }
}

impl Backend for MemBackend {
    fn put<'a>(&'a self, key: &'a str, data: Vec<u8>) -> BoxFut<'a, ()> {
        Box::pin(async move {
            let pendiente = self
                .fallos_put
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
            if pendiente.is_ok() {
                anyhow::bail!("fallo simulado al subir «{key}»");
            }
            self.datos.lock().unwrap().insert(key.to_string(), data);
            Ok(())
        })
    }

    fn get<'a>(&'a self, key: &'a str) -> BoxFut<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            self.leer()?;
            Ok(self.datos.lock().unwrap().get(key).cloned())
        })
    }

    fn exists<'a>(&'a self, key: &'a str) -> BoxFut<'a, bool> {
        Box::pin(async move {
            self.leer()?;
            Ok(self.datos.lock().unwrap().contains_key(key))
        })
    }

    fn list<'a>(&'a self, prefix: &'a str) -> BoxFut<'a, Vec<String>> {
        Box::pin(async move {
            self.leer()?;
            Ok(self
                .datos
                .lock()
                .unwrap()
                .keys()
                .filter(|k| k.starts_with(prefix))
                .cloned()
                .collect())
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFut<'a, ()> {
        Box::pin(async move {
            self.datos.lock().unwrap().remove(key);
            Ok(())
        })
    }
}

/// Comprueba la conexión: sube, lee y borra un objeto de prueba.
pub async fn test_connection(b: &dyn Backend) -> anyhow::Result<()> {
    let mut azar = [0u8; 8];
    getrandom::fill(&mut azar).expect("el generador aleatorio del sistema no está disponible");
    let sufijo: String = azar.iter().map(|x| format!("{x:02x}")).collect();
    let key = format!("tinta/.prueba-{sufijo}");
    let datos = b"tinta".to_vec();
    b.put(&key, datos.clone()).await?;
    let leido = b.get(&key).await?;
    b.delete(&key).await?;
    anyhow::ensure!(
        leido.as_deref() == Some(datos.as_slice()),
        "el almacenamiento no devolvió lo que se subió"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mem_guarda_lista_y_borra() {
        let b = MemBackend::new();
        b.put("tinta/a/1", b"uno".to_vec()).await.unwrap();
        b.put("tinta/b/2", b"dos".to_vec()).await.unwrap();
        assert_eq!(b.list("tinta/a/").await.unwrap(), vec!["tinta/a/1".to_string()]);
        assert_eq!(b.get("tinta/a/1").await.unwrap(), Some(b"uno".to_vec()));
        assert_eq!(b.get("tinta/no").await.unwrap(), None);
        assert!(b.exists("tinta/b/2").await.unwrap());
        b.delete("tinta/a/1").await.unwrap();
        b.delete("tinta/a/1").await.unwrap();
        assert!(!b.exists("tinta/a/1").await.unwrap());
    }

    #[tokio::test]
    async fn test_connection_deja_el_bucket_limpio() {
        let b = MemBackend::new();
        test_connection(b.as_ref()).await.unwrap();
        assert!(b.keys().is_empty());
    }

    #[tokio::test]
    async fn fail_next_puts_falla_n_veces() {
        let b = MemBackend::new();
        b.fail_next_puts(2);
        assert!(b.put("k", vec![1]).await.is_err());
        assert!(b.put("k", vec![1]).await.is_err());
        assert!(b.put("k", vec![1]).await.is_ok());
        assert_eq!(b.keys(), vec!["k".to_string()]);
    }
}
