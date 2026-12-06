//! Abstracción del engine de contenedores para [`recreate_container`].
//!
//! Permite inyectar un fake en los tests unitarios (p. ej. fail-closed de la
//! materialización de configs inline, issue #222) sin daemon: la producción
//! usa la implementación sobre [`bollard::Docker`].

use std::future::Future;

use bollard::models::ContainerCreateBody;
use bollard::models::ContainerInspectResponse;
use bollard::query_parameters::{
    CreateContainerOptionsBuilder, DownloadFromContainerOptionsBuilder, RemoveContainerOptions,
    RenameContainerOptions, StopContainerOptions, UploadToContainerOptionsBuilder,
};
use bollard::Docker;
use bytes::Bytes;

/// Fichero descargado del rootfs de un contenedor vía archive API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerFile {
    /// Contenido completo del fichero.
    pub content: Vec<u8>,
    /// Modo del fichero (bits de permiso, p. ej. `0o644`).
    pub mode: u32,
    /// UID propietario real.
    pub uid: u32,
    /// GID propietario real.
    pub gid: u32,
}

/// Operaciones de engine que necesita la recreación de contenedores.
///
/// Los errores ya vienen como `String` descriptivo (los mensajes son los
/// históricos de `recreate_container`).
pub trait RecreateEngine: Send + Sync {
    /// Para un contenedor por id.
    fn stop(&self, id: &str) -> impl Future<Output = Result<(), String>> + Send;
    /// Renombra un contenedor.
    fn rename(&self, id: &str, name: &str) -> impl Future<Output = Result<(), String>> + Send;
    /// Inspecciona un contenedor por nombre.
    fn inspect(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<ContainerInspectResponse, String>> + Send;
    /// Crea un contenedor con el nombre dado.
    fn create(
        &self,
        name: &str,
        config: ContainerCreateBody,
    ) -> impl Future<Output = Result<(), String>> + Send;
    /// Arranca un contenedor por nombre.
    fn start(&self, name: &str) -> impl Future<Output = Result<(), String>> + Send;
    /// Elimina un contenedor.
    fn remove(&self, id: &str) -> impl Future<Output = Result<(), String>> + Send;
    /// Sube un tarball al rootfs del contenedor (`PUT /containers/{id}/archive`).
    fn upload_archive(
        &self,
        name: &str,
        path: &str,
        tar: Bytes,
    ) -> impl Future<Output = Result<(), String>> + Send;
    /// Descarga un fichero del rootfs (`GET /containers/{id}/archive`) con sus
    /// metadatos reales.
    fn download_from_container(
        &self,
        name: &str,
        path: &str,
    ) -> impl Future<Output = Result<ContainerFile, String>> + Send;
}

impl RecreateEngine for Docker {
    fn stop(&self, id: &str) -> impl Future<Output = Result<(), String>> + Send {
        let fut = self.stop_container(id, None::<StopContainerOptions>);
        // bollard 0.22: un 304 se mapea a `Ok(AlreadyStopped)` → `()` (antes
        // era `Err`), así que recrear un contenedor ya parado no falla aquí.
        async move { fut.await.map(|_| ()).map_err(|e| e.to_string()) }
    }

    fn rename(&self, id: &str, name: &str) -> impl Future<Output = Result<(), String>> + Send {
        let fut = self.rename_container(
            id,
            RenameContainerOptions {
                name: name.to_string(),
            },
        );
        async move { fut.await.map_err(|e| e.to_string()) }
    }

    fn inspect(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<ContainerInspectResponse, String>> + Send {
        let fut = self.inspect_container(
            name,
            None::<bollard::query_parameters::InspectContainerOptions>,
        );
        async move { fut.await.map_err(|e| e.to_string()) }
    }

    fn create(
        &self,
        name: &str,
        config: ContainerCreateBody,
    ) -> impl Future<Output = Result<(), String>> + Send {
        let fut = self.create_container(
            Some(CreateContainerOptionsBuilder::new().name(name).build()),
            config,
        );
        async move { fut.await.map(|_| ()).map_err(|e| e.to_string()) }
    }

    fn start(&self, name: &str) -> impl Future<Output = Result<(), String>> + Send {
        let fut = self.start_container(
            name,
            None::<bollard::query_parameters::StartContainerOptions>,
        );
        // bollard 0.22: un 304 se mapea a `Ok(AlreadyStarted)` → `()` (antes
        // era `Err`), de modo que arrancar un contenedor ya arrancado no falla.
        async move { fut.await.map(|_| ()).map_err(|e| e.to_string()) }
    }

    fn remove(&self, id: &str) -> impl Future<Output = Result<(), String>> + Send {
        let fut = self.remove_container(id, None::<RemoveContainerOptions>);
        async move { fut.await.map(|_| ()).map_err(|e| e.to_string()) }
    }

    fn upload_archive(
        &self,
        name: &str,
        path: &str,
        tar: Bytes,
    ) -> impl Future<Output = Result<(), String>> + Send {
        let fut = self.upload_to_container(
            name,
            Some(UploadToContainerOptionsBuilder::new().path(path).build()),
            bollard::body_full(tar),
        );
        async move { fut.await.map_err(|e| e.to_string()) }
    }

    fn download_from_container(
        &self,
        name: &str,
        path: &str,
    ) -> impl Future<Output = Result<ContainerFile, String>> + Send {
        let fut = Docker::download_from_container(
            self,
            name,
            Some(
                DownloadFromContainerOptionsBuilder::new()
                    .path(path)
                    .build(),
            ),
        );
        async move {
            use futures::StreamExt;
            let mut stream = std::pin::pin!(fut);
            let mut tarball = Vec::new();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|e| e.to_string())?;
                tarball.extend_from_slice(&chunk);
            }
            decode_archive_file(&tarball, path)
        }
    }
}

/// Extrae el fichero regular del tarball devuelto por la archive API que
/// coincide con `requested` (nombre o ruta); si no hay coincidencia y solo hay
/// un fichero regular, se usa como fallback.
fn decode_archive_file(tarball: &[u8], requested: &str) -> Result<ContainerFile, String> {
    let mut archive = tar::Archive::new(tarball);
    let entries = archive.entries().map_err(|e| e.to_string())?;
    let requested = std::path::Path::new(requested);
    let requested_name = requested.file_name();
    let mut fallback: Option<ContainerFile> = None;
    let mut regular_count = 0usize;
    for entry in entries {
        let mut entry = entry.map_err(|e| e.to_string())?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        regular_count += 1;
        let (mode, uid, gid, entry_path) = {
            let header = entry.header();
            let mode = header.mode().map_err(|e| e.to_string())? & 0o7777;
            let uid = u32::try_from(header.uid().map_err(|e| e.to_string())?)
                .map_err(|_| "uid fuera de rango".to_string())?;
            let gid = u32::try_from(header.gid().map_err(|e| e.to_string())?)
                .map_err(|_| "gid fuera de rango".to_string())?;
            let path = entry.path().ok().map(|p| p.into_owned());
            (mode, uid, gid, path)
        };
        let mut content = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut content).map_err(|e| e.to_string())?;
        let file = ContainerFile {
            content,
            mode,
            uid,
            gid,
        };
        let matches = entry_path.as_deref().is_some_and(|path| {
            path == requested || requested_name.is_some_and(|name| path.file_name() == Some(name))
        });
        if matches {
            return Ok(file);
        }
        if fallback.is_none() {
            fallback = Some(file);
        }
    }
    match fallback {
        Some(file) if regular_count == 1 => Ok(file),
        _ => Err("el archivo descargado no contiene el fichero solicitado".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Construye un tarball de la archive API con las entradas `(name, content,
    /// mode)` dadas (todas regulares).
    fn tar_fixture(entries: &[(&str, &[u8], u32)]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for (name, content, mode) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(*mode);
            header.set_uid(1000);
            header.set_gid(1000);
            header.set_mtime(0);
            header.set_entry_type(tar::EntryType::Regular);
            header.set_cksum();
            builder
                .append_data(&mut header, name, *content)
                .expect("append al tar de test");
        }
        builder.into_inner().expect("tar de test")
    }

    #[test]
    fn decode_should_pick_entry_matching_requested_basename() {
        let tar = tar_fixture(&[
            ("otro.yaml", b"otro", 0o400),
            ("vector.yaml", b"vector\n", 0o644),
        ]);
        let file = decode_archive_file(&tar, "/etc/vector/vector.yaml").expect("decode");
        assert_eq!(file.content, b"vector\n", "debe elegir vector.yaml");
        assert_eq!(file.mode, 0o644);
        assert_eq!(file.uid, 1000);
        assert_eq!(file.gid, 1000);
    }

    #[test]
    fn decode_should_fallback_to_single_regular_entry() {
        let tar = tar_fixture(&[("cualquiera.yaml", b"x\n", 0o644)]);
        let file = decode_archive_file(&tar, "/etc/vector/vector.yaml").expect("decode");
        assert_eq!(file.content, b"x\n");
    }

    #[test]
    fn decode_should_fail_when_multiple_entries_and_none_match() {
        let tar = tar_fixture(&[("a.yaml", b"a", 0o644), ("b.yaml", b"b", 0o644)]);
        let err = decode_archive_file(&tar, "/etc/vector/vector.yaml")
            .expect_err("sin coincidencia y varias entradas");
        assert!(err.contains("solicitado"), "{err}");
    }
}
