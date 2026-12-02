//! Abstracción del engine de contenedores para [`recreate_container`].
//!
//! Permite inyectar un fake en los tests unitarios (p. ej. fail-closed de la
//! materialización de configs inline, issue #222) sin daemon: la producción
//! usa la implementación sobre [`bollard::Docker`].

use std::future::Future;

use bollard::container::UploadToContainerOptions;
use bollard::container::{
    Config, CreateContainerOptions, RemoveContainerOptions, RenameContainerOptions,
    StopContainerOptions,
};
use bollard::models::ContainerInspectResponse;
use bollard::Docker;
use bytes::Bytes;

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
        config: Config<String>,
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
}

impl RecreateEngine for Docker {
    fn stop(&self, id: &str) -> impl Future<Output = Result<(), String>> + Send {
        let fut = self.stop_container(id, None::<StopContainerOptions>);
        async move { fut.await.map_err(|e| e.to_string()) }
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
        let fut = self.inspect_container(name, None::<bollard::container::InspectContainerOptions>);
        async move { fut.await.map_err(|e| e.to_string()) }
    }

    fn create(
        &self,
        name: &str,
        config: Config<String>,
    ) -> impl Future<Output = Result<(), String>> + Send {
        let fut = self.create_container(
            Some(CreateContainerOptions {
                name: name.to_string(),
                platform: None,
            }),
            config,
        );
        async move { fut.await.map(|_| ()).map_err(|e| e.to_string()) }
    }

    fn start(&self, name: &str) -> impl Future<Output = Result<(), String>> + Send {
        let fut = self.start_container::<String>(
            name,
            None::<bollard::container::StartContainerOptions<String>>,
        );
        async move { fut.await.map_err(|e| e.to_string()) }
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
            Some(UploadToContainerOptions {
                path: path.to_string(),
                no_overwrite_dir_non_dir: String::new(),
            }),
            tar,
        );
        async move { fut.await.map_err(|e| e.to_string()) }
    }
}
