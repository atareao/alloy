use bollard::{
    query_parameters::{InspectContainerOptions, ListContainersOptions},
    Docker,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::containers::pull_image;
use crate::db;
use crate::db::DbPool;
use crate::models::*;
use crate::notifications::{notify_all, notify_all_level};
use crate::state::{RolledBackGuard, TerminalFailed};
use crate::updates::digest::RemoteDigest;
use crate::updates::handlers::{
    apply_with_guard, guard_params, log_prune_result, prune_dangling_images, GuardRun,
};
use crate::updates::health_guard::{
    guard_notify_level, is_present, is_rolled_back_suppressed, record_rolled_back, GuardOutcome,
    STATUS_FAILED_STOPPED, STATUS_ROLLED_BACK,
};

/// Worker que ejecuta revisiones de actualizaciones según el cron configurado.
/// Revisa todas las imágenes, marca las que tienen actualización pendiente en DB,
/// y aplica las políticas configuradas (pull, restart, prune).
#[allow(clippy::too_many_arguments)]
pub async fn update_check_worker(
    docker: Docker,
    settings: Arc<Mutex<Settings>>,
    update_policies: Arc<Mutex<Vec<UpdatePolicy>>>,
    update_history: Arc<Mutex<Vec<UpdateHistoryEntry>>>,
    db_pool: DbPool,
    update_in_progress: Arc<Mutex<HashSet<String>>>,
    terminal_failed: TerminalFailed,
    rolled_back: RolledBackGuard,
) {
    // Manifiestos degradados ya aplicados por contenedor. Evita reaplicar una
    // actualización degradada para el mismo manifest en ciclos sucesivos
    // (anti-bucle), sin persistir un manifest digest en `last_remote_digest`.
    let mut degraded_applied: HashMap<String, String> = HashMap::new();
    let mut tick = tokio::time::interval(tokio::time::Duration::from_secs(60));
    loop {
        tick.tick().await;
        let s = settings.lock().await;
        let enabled = s.update_check_enabled.unwrap_or(false);
        let cron = s.effective_update_check_cron();
        drop(s);

        if !enabled {
            continue;
        }
        let expr = format!("0 {}", cron);
        // Mismo parser DOM∧DOW que el resto de la app (ver
        // `crate::timezone::parse_cron`): con DOM y DOW ambos restringidos se
        // exige coincidencia doble (AND), como hacía `cron` 0.17.
        let cron_croner: croner::Cron = match crate::timezone::parse_cron(&expr) {
            Ok(c) => c,
            Err(e) => {
                // Cron inválido → NO ejecutar este ciclo (semántica original
                // con `cron` 0.17: warn + `should_run = false` + continue).
                // Nunca un patrón por defecto que dispare cada minuto.
                tracing::warn!("update_check: cron inválido '{}': {}", cron, e);
                continue;
            }
        };
        // ZonedDateTime en la zona configurada. Se trunca al minuto para que la
        // comparación con la expresión cron (segundos=0) sea estable dentro del
        // tick de 60s (mismo criterio que `with_second(0)` antes de la migración).
        let now_jiff = crate::timezone::now_zoned();
        let now_jiff = now_jiff
            .round(
                jiff::ZonedDateTimeRound::new()
                    .smallest(jiff::Unit::Minute)
                    .mode(jiff::RoundMode::Trunc),
            )
            .unwrap_or(now_jiff);
        // croner::Cron::is_time_matching chequea si la hora actual coincide con el patrón
        let should_run = matches!(cron_croner.is_time_matching(&now_jiff), Ok(true));
        if !should_run {
            continue;
        }

        tracing::info!(
            "update_check: revisando y aplicando actualizaciones (cron={})",
            cron
        );

        // 1. Obtener todos los contenedores. Un fallo se registra con contexto
        // y se degrada a lista vacía (visible en logs, no silencioso).
        let containers = match docker
            .list_containers(Some(ListContainersOptions {
                all: true,
                ..Default::default()
            }))
            .await
        {
            Ok(list) => list,
            Err(e) => {
                tracing::warn!(
                    "update_check: list_containers falló: {e}; se omite este ciclo (lista vacía)"
                );
                Vec::new()
            }
        };

        // Pre-resolve: bare digest images (sha256:...) only carry the digest
        // in `image`; inspect each container to recover the real image ref.
        let mut resolved_images: HashMap<String, String> = HashMap::new();
        for c in &containers {
            let image = c.image.as_deref().unwrap_or("");
            if image.starts_with("sha256:") {
                if let Some(cid) = &c.id {
                    if let Ok(inspect) = docker
                        .inspect_container(cid, None::<InspectContainerOptions>)
                        .await
                    {
                        let real = inspect
                            .config
                            .as_ref()
                            .and_then(|cfg| cfg.image.as_deref())
                            .unwrap_or("");
                        resolved_images.insert(cid.clone(), real.to_string());
                    }
                }
            }
        }

        // 1b. Cargar last_remote_digest de la DB para comparación correcta
        let last_remote_digest_map = load_last_remote_digest_map(&db_pool).await;

        // 2. Obtener políticas
        let policy_map: HashMap<String, UpdatePolicy> = {
            let p = update_policies.lock().await;
            p.iter()
                .map(|pol| (pol.container.clone(), pol.clone()))
                .collect()
        };
        let notify = {
            let s = settings.lock().await;
            s.update_check_notify.unwrap_or(false)
        };

        // 3. Revisar cada contenedor secuencialmente y aplicar políticas
        let check_interval_ms = {
            let s = settings.lock().await;
            s.effective_check_interval_ms()
        };
        let mut updated_count = 0u32;
        // Cache de digests por imagen única dentro de este ciclo: evita
        // consultar el registry una vez por contenedor cuando la imagen se repite.
        let mut digest_cache: HashMap<String, Result<RemoteDigest, String>> = HashMap::new();

        // Snapshot del estado terminal `failed-stopped` para este ciclo (D9).
        // Se relee al inicio de cada ciclo, de modo que una intervención manual
        // (`update_container_h`) reanuda la gestión automática de inmediato.
        let terminal_snapshot: HashSet<String> = terminal_failed.0.lock().await.clone();
        // Snapshot del anti-churn de rollback para este ciclo (D10): contenedor
        // → digest remoto que acabó en rollback.
        let rolled_back_snapshot: HashMap<String, String> = rolled_back.0.lock().await.clone();

        for c in &containers {
            let name = c
                .names
                .as_ref()
                .and_then(|n| n.first())
                .map(|n| crate::models::strip_name(n))
                .unwrap_or_default();
            let raw_image = c.image.as_deref().unwrap_or("");
            let image_full = if raw_image.starts_with("sha256:") {
                c.id.as_ref()
                    .and_then(|cid| resolved_images.get(cid))
                    .map(|s| s.as_str())
                    .unwrap_or(raw_image)
                    .to_string()
            } else {
                raw_image.to_string()
            };
            let image_id = c.image_id.clone().unwrap_or_default();
            let cid = c.id.clone().unwrap_or_default();

            if image_full.is_empty() {
                tokio::time::sleep(tokio::time::Duration::from_millis(check_interval_ms)).await;
                continue;
            }

            // Check remote digest for this container (deduplicado por imagen).
            let digest_result = resolve_digest_cached(&mut digest_cache, &image_full, || {
                let image = image_full.clone();
                let docker = docker.clone();
                async move {
                    crate::updates::digest::check_remote_digest_with_docker_detailed(
                        &image, &docker,
                    )
                    .await
                }
            })
            .await;

            let decision = match compute_update_decision(
                &digest_result,
                last_remote_digest_map.get(&name).map(|s| s.as_str()),
                &image_id,
                degraded_applied.get(&name).map(|s| s.as_str()),
            ) {
                Some(decision) => decision,
                None => {
                    let reason = digest_result.err().unwrap_or_default();
                    tracing::warn!(
                        "update_check [{}]: error resolviendo digest remoto de '{}': {} (se conserva el estado previo, NO se marca has_update=false)",
                        name,
                        image_full,
                        reason
                    );
                    tokio::time::sleep(tokio::time::Duration::from_millis(check_interval_ms)).await;
                    continue;
                }
            };

            // Limpieza del estado terminal (D9): si el registry deja de reportar
            // un update pendiente, la entrada `failed-stopped` deja de aplicar.
            if !decision.has_update {
                let mut set = terminal_failed.0.lock().await;
                record_terminal_failed(&mut set, &name, false);
            }
            // Limpieza del anti-churn de rollback (D10): sin update pendiente el
            // digest registrado deja de aplicar.
            if !decision.has_update {
                let mut map = rolled_back.0.lock().await;
                record_rolled_back(&mut map, &name, "", false);
            }

            // Escenario «No hay reintentos infinitos tras el fallo terminal»
            // (D9): un contenedor en `terminal_failed` se salta aunque
            // `has_update` sea `true`, hasta intervención explícita.
            if is_terminal_suppressed(&name, &terminal_snapshot) {
                tracing::info!(
                    "update_check: '{}' en estado terminal failed-stopped; se omite hasta intervención manual",
                    name
                );
                tokio::time::sleep(tokio::time::Duration::from_millis(check_interval_ms)).await;
                continue;
            }

            // Anti-churn tras rollback (D10): se salta el contenedor mientras el
            // digest remoto resuelto coincida con el que se intentó y acabó en
            // rollback; si el registry publica una versión nueva (digest
            // distinto) el ciclo MUST reintentar.
            if is_rolled_back_suppressed(&name, &decision.config_digest, &rolled_back_snapshot) {
                tracing::info!(
                    "update_check: '{}' se omite; su último intento acabó en rollback para el mismo digest ({})",
                    name,
                    crate::updates::digest::short_digest(&decision.config_digest)
                );
                tokio::time::sleep(tokio::time::Duration::from_millis(check_interval_ms)).await;
                continue;
            }

            let has_update = decision.has_update;
            let old_digest = decision.old_digest;
            let config_digest = decision.config_digest;
            let manifest_digest = decision.manifest_digest;
            let degraded = decision.degraded;

            let _ = sqlite_update_has_update(&db_pool, &name, has_update).await;
            if !has_update || name.is_empty() {
                tokio::time::sleep(tokio::time::Duration::from_millis(check_interval_ms)).await;
                continue;
            }

            // Leer política para este contenedor; sin política específica se
            // construye el fallback desde los defaults de `Settings`.
            let policy = match policy_map.get(&name) {
                Some(p) => p.clone(),
                None => settings.lock().await.fallback_update_policy(name.clone()),
            };
            if policy.action == UpdateAction::None {
                tokio::time::sleep(tokio::time::Duration::from_millis(check_interval_ms)).await;
                continue;
            }

            tracing::info!(
                "update_check: aplicando política {:?} a '{}'",
                policy.action,
                name
            );

            let start = std::time::Instant::now();
            match policy.action {
                UpdateAction::Pull => {
                    let _in_progress =
                        InProgressGuard::acquire(update_in_progress.clone(), name.clone()).await;
                    let pull_timeout = settings.lock().await.effective_pull_timeout_secs();
                    if pull_image(&docker, &image_full, Some(&manifest_digest), pull_timeout).await
                    {
                        // Guard anti-bucle (mismo mecanismo que PullRestart):
                        // NO se persiste `last_remote_digest` en `Pull`; la
                        // semántica de no avanzar el digest se mantiene.
                        record_degraded_applied(
                            &mut degraded_applied,
                            &name,
                            degraded,
                            &manifest_digest,
                        );
                        _ = sqlite_append_update(
                            &db_pool,
                            &update_history,
                            &name,
                            &image_full,
                            &old_digest,
                            &config_digest,
                            "update-check-pull",
                            start.elapsed().as_millis() as u64,
                            0,
                        )
                        .await;
                        if policy.cleanup_old_image {
                            let result = prune_dangling_images(&docker).await;
                            log_prune_result("scheduler-pull", &result);
                        }
                        updated_count += 1;
                    } else {
                        tracing::error!(
                            "update_check: pull FALLÓ para '{}' (image={})",
                            name,
                            image_full
                        );
                    }
                }
                UpdateAction::PullRestart => {
                    let _in_progress =
                        InProgressGuard::acquire(update_in_progress.clone(), name.clone()).await;
                    let pull_timeout = settings.lock().await.effective_pull_timeout_secs();
                    let (max_attempts, interval_secs, health_window) = {
                        let s = settings.lock().await;
                        guard_params(&policy, &s)
                    };
                    if pull_image(&docker, &image_full, Some(&manifest_digest), pull_timeout).await
                    {
                        // Recrear + guarda de arranque sano a través del helper
                        // compartido con los flujos manuales (D11). La imagen
                        // anterior sólo se descarta tras confirmar la nueva sana.
                        let guard = apply_with_guard(
                            &docker,
                            &name,
                            &cid,
                            &image_full,
                            Some(&manifest_digest),
                            &image_id,
                            max_attempts,
                            interval_secs,
                            health_window,
                            policy.rollback_on_failure,
                            Some(&db_pool),
                        )
                        .await;
                        match guard {
                            Ok(guard) => match guard.outcome {
                                GuardOutcome::RolledBack => {
                                    {
                                        let mut map = rolled_back.0.lock().await;
                                        record_rolled_back(&mut map, &name, &config_digest, true);
                                    }
                                    sqlite_append_update(
                                        &db_pool,
                                        &update_history,
                                        &name,
                                        &image_full,
                                        &image_id,
                                        &config_digest,
                                        STATUS_ROLLED_BACK,
                                        start.elapsed().as_millis() as u64,
                                        guard.attempts,
                                    )
                                    .await;
                                    if notify {
                                        notify_all_level(
                                            &settings,
                                            &name,
                                            "⚠️ rollback vía update-check: imagen anterior restaurada",
                                            guard_notify_level(GuardOutcome::RolledBack),
                                        )
                                        .await;
                                    }
                                }
                                GuardOutcome::FailedStopped => {
                                    {
                                        let mut set = terminal_failed.0.lock().await;
                                        record_terminal_failed(&mut set, &name, true);
                                    }
                                    sqlite_append_update(
                                        &db_pool,
                                        &update_history,
                                        &name,
                                        &image_full,
                                        &image_id,
                                        &config_digest,
                                        STATUS_FAILED_STOPPED,
                                        start.elapsed().as_millis() as u64,
                                        guard.attempts,
                                    )
                                    .await;
                                    if notify {
                                        notify_all_level(
                                            &settings,
                                            &name,
                                            "⛔ fallo terminal vía update-check: contenedor detenido",
                                            guard_notify_level(GuardOutcome::FailedStopped),
                                        )
                                        .await;
                                    }
                                }
                                GuardOutcome::Updated => {
                                    if notify {
                                        notify_all(
                                            &settings,
                                            &name,
                                            "🔄 actualizado vía update-check",
                                        )
                                        .await;
                                    }
                                    let _ = sqlite_update_has_update(&db_pool, &name, false).await;
                                    // Persistir el digest real de la imagen en ejecución.
                                    // En modo degradado se inspecciona el contenedor en lugar
                                    // de guardar el manifest digest (que rompería la comparación).
                                    persist_last_remote_digest_after_recreate(
                                        &docker,
                                        &db_pool,
                                        &name,
                                        degraded,
                                        &config_digest,
                                    )
                                    .await;
                                    record_degraded_applied(
                                        &mut degraded_applied,
                                        &name,
                                        degraded,
                                        &manifest_digest,
                                    );
                                    _ = sqlite_append_update(
                                        &db_pool,
                                        &update_history,
                                        &name,
                                        &image_full,
                                        &old_digest,
                                        &config_digest,
                                        "update-check-restart",
                                        start.elapsed().as_millis() as u64,
                                        guard.attempts,
                                    )
                                    .await;
                                    if policy.cleanup_old_image {
                                        let result = prune_dangling_images(&docker).await;
                                        log_prune_result("scheduler-restart", &result);
                                    }
                                    updated_count += 1;
                                }
                            },
                            Err(e) => {
                                // Recreación fallida o verificación inconclusa
                                // (D12): se registra con ERROR y NO se hace
                                // teardown; la imagen anterior se conserva.
                                tracing::error!(
                                    "update_check: la guarda de '{}' (image={}) no confirmó arranque sano: {}",
                                    name,
                                    image_full,
                                    e
                                );
                            }
                        }
                    } else {
                        tracing::error!(
                            "update_check: pull FALLÓ para '{}' (image={})",
                            name,
                            image_full
                        );
                    }
                }
                UpdateAction::PullRestartStack => {
                    let _in_progress =
                        InProgressGuard::acquire(update_in_progress.clone(), name.clone()).await;
                    let pull_timeout = settings.lock().await.effective_pull_timeout_secs();
                    let (max_attempts, interval_secs, health_window) = {
                        let s = settings.lock().await;
                        guard_params(&policy, &s)
                    };

                    // Recreación del servicio vía API Bollard (sin CLI docker
                    // ni compose file accesible dentro del contenedor) más la
                    // guarda compartida (D11).
                    let applied: Result<GuardRun, String> = async {
                        if !pull_image(&docker, &image_full, Some(&manifest_digest), pull_timeout)
                            .await
                        {
                            return Err("pull de la imagen falló".to_string());
                        }
                        apply_with_guard(
                            &docker,
                            &name,
                            &cid,
                            &image_full,
                            Some(&manifest_digest),
                            &image_id,
                            max_attempts,
                            interval_secs,
                            health_window,
                            policy.rollback_on_failure,
                            Some(&db_pool),
                        )
                        .await
                        .map_err(|e| e.to_string())
                    }
                    .await;

                    match applied {
                        Ok(guard) => match guard.outcome {
                            GuardOutcome::RolledBack => {
                                {
                                    let mut map = rolled_back.0.lock().await;
                                    record_rolled_back(&mut map, &name, &config_digest, true);
                                }
                                sqlite_append_update(
                                    &db_pool,
                                    &update_history,
                                    &name,
                                    &image_full,
                                    &image_id,
                                    &config_digest,
                                    STATUS_ROLLED_BACK,
                                    start.elapsed().as_millis() as u64,
                                    guard.attempts,
                                )
                                .await;
                                if notify {
                                    notify_all_level(
                                        &settings,
                                        &name,
                                        "⚠️ rollback vía stack (update-check): imagen anterior restaurada",
                                        guard_notify_level(GuardOutcome::RolledBack),
                                    )
                                    .await;
                                }
                            }
                            GuardOutcome::FailedStopped => {
                                {
                                    let mut set = terminal_failed.0.lock().await;
                                    record_terminal_failed(&mut set, &name, true);
                                }
                                sqlite_append_update(
                                    &db_pool,
                                    &update_history,
                                    &name,
                                    &image_full,
                                    &image_id,
                                    &config_digest,
                                    STATUS_FAILED_STOPPED,
                                    start.elapsed().as_millis() as u64,
                                    guard.attempts,
                                )
                                .await;
                                if notify {
                                    notify_all_level(
                                        &settings,
                                        &name,
                                        "⛔ fallo terminal vía stack (update-check): contenedor detenido",
                                        guard_notify_level(GuardOutcome::FailedStopped),
                                    )
                                    .await;
                                }
                            }
                            GuardOutcome::Updated => {
                                if notify {
                                    notify_all(
                                        &settings,
                                        &name,
                                        "🔄 actualizado vía stack (update-check)",
                                    )
                                    .await;
                                }
                                let _ = sqlite_update_has_update(&db_pool, &name, false).await;
                                // Persistir el digest real del servicio recreado.
                                // En modo degradado se inspecciona el contenedor (el config
                                // digest degradado coincide con el manifest y no es fiable).
                                persist_last_remote_digest_after_recreate(
                                    &docker,
                                    &db_pool,
                                    &name,
                                    degraded,
                                    &config_digest,
                                )
                                .await;
                                record_degraded_applied(
                                    &mut degraded_applied,
                                    &name,
                                    degraded,
                                    &manifest_digest,
                                );
                                _ = sqlite_append_update(
                                    &db_pool,
                                    &update_history,
                                    &name,
                                    &image_full,
                                    &old_digest,
                                    &config_digest,
                                    "update-check-stack",
                                    start.elapsed().as_millis() as u64,
                                    guard.attempts,
                                )
                                .await;
                                if policy.cleanup_old_image {
                                    let result = prune_dangling_images(&docker).await;
                                    log_prune_result("scheduler-stack", &result);
                                }
                                updated_count += 1;
                                tracing::info!(
                                    "update_check: '{}' actualizado vía stack (Bollard, image={})",
                                    name,
                                    image_full
                                );
                            }
                        },
                        Err(e) => {
                            tracing::error!(
                                "update_check: PullRestartStack falló para '{}' (image={}): {}",
                                name,
                                image_full,
                                e
                            );
                        }
                    }
                }
                UpdateAction::None => {}
            }

            // Sleep between containers
            tokio::time::sleep(tokio::time::Duration::from_millis(check_interval_ms)).await;
        }

        // Safety-net prune at end
        let result = prune_dangling_images(&docker).await;
        log_prune_result("scheduler-safety-net", &result);

        // Actualizar last_check y next_check para todos los contenedores
        let last_check = crate::timezone::now_formatted();
        let next_check = crate::timezone::next_cron_time(&cron).unwrap_or_default();
        for c in &containers {
            let name = c
                .names
                .as_ref()
                .and_then(|n| n.first())
                .map(|n| crate::models::strip_name(n))
                .unwrap_or_default();
            if !name.is_empty() {
                if let Ok(obj) = db_pool.get().await {
                    match obj.lock() {
                        Ok(conn) => {
                            let _ = db::update_container_check_times(
                                &conn,
                                &name,
                                &last_check,
                                &next_check,
                            );
                        }
                        Err(e) => tracing::error!(
                            "update_check: mutex de DB envenenado al actualizar check times de '{}': {}",
                            name,
                            e
                        ),
                    }
                } else {
                    tracing::error!(
                        "update_check: no se pudo obtener conexión DB para check times de '{}'",
                        name
                    );
                }
            }
        }

        // Poda del guard degradado: elimina entradas de contenedores que ya no
        // existen (renombrado/recreación) para evitar crecimiento ilimitado.
        let present_names: HashSet<String> = containers
            .iter()
            .filter_map(|c| {
                c.names
                    .as_ref()
                    .and_then(|n| n.first())
                    .map(|n| crate::models::strip_name(n))
            })
            .filter(|n| !n.is_empty())
            .collect();
        retain_present_containers(&mut degraded_applied, &present_names);

        // Poda del estado terminal `failed-stopped`: olvida contenedores ya
        // inexistentes para evitar crecimiento ilimitado del conjunto.
        {
            let mut set = terminal_failed.0.lock().await;
            retain_present_terminal(&mut set, &present_names);
        }

        // Poda del anti-churn de rollback (D10): olvida contenedores ya
        // inexistentes para evitar crecimiento ilimitado del mapa.
        {
            let mut map = rolled_back.0.lock().await;
            retain_present_rolled_back(&mut map, &present_names);
        }

        // Persistir last_run_at en settings para que el endpoint API lo exponga
        {
            let mut s = settings.lock().await;
            s.update_check_last_run_at = Some(last_check.clone());
            let snapshot = s.clone();
            drop(s);
            if let Ok(conn) = db_pool.get().await {
                match conn.lock() {
                    Ok(guard) => {
                        let _ = db::save_settings(&guard, &snapshot);
                    }
                    Err(e) => tracing::error!(
                        "update_check: mutex de DB envenenado al guardar settings: {}",
                        e
                    ),
                }
            } else {
                tracing::error!(
                    "update_check: no se pudo obtener conexión DB para guardar settings"
                );
            }
        }

        tracing::info!(
            "update_check: {} contenedores revisados, {} actualizados/aplicados",
            containers.len(),
            updated_count
        );
    }
}

/// Decisión de actualización para un contenedor a partir del digest remoto.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UpdateDecision {
    has_update: bool,
    old_digest: String,
    config_digest: String,
    manifest_digest: String,
    /// `true` si la resolución remota fue degradada (config == manifest).
    degraded: bool,
}

/// Digest que debe persistirse como `last_remote_digest` tras un recreate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PersistDigest<'a> {
    /// Config digest resuelto de forma fiable.
    Config(&'a str),
    /// Resolución degradada: el config digest no es fiable, hay que inspeccionar
    /// el contenedor en ejecución para recuperar el digest real.
    InspectRunning,
}

/// Decide qué digest persistir. Un resultado degradado nunca persiste el
/// `config_digest` (que reutiliza el manifest digest); se usa el fallback de
/// inspección del contenedor.
fn digest_to_persist(degraded: bool, config_digest: &str) -> PersistDigest<'_> {
    if degraded {
        PersistDigest::InspectRunning
    } else {
        PersistDigest::Config(config_digest)
    }
}

/// ¿Debe suprimirse una actualización degradada porque ya se aplicó ese mismo
/// manifest para el contenedor? Evita el re-update en cada ciclo cuando el
/// registry permanece degradado (`config != manifest` siempre daría "update").
fn degraded_update_suppressed(
    degraded: bool,
    manifest_digest: &str,
    already_applied: Option<&str>,
) -> bool {
    degraded && already_applied == Some(manifest_digest)
}

/// Registra (inserta/limpia) el manifest degradado aplicado a un contenedor.
/// Simétrico: resolución degradada → guarda el manifest; resolución fiable →
/// limpia la entrada. Es la única escritura del guard anti-bucle degradado.
fn record_degraded_applied(
    map: &mut HashMap<String, String>,
    name: &str,
    degraded: bool,
    manifest_digest: &str,
) {
    if degraded {
        map.insert(name.to_string(), manifest_digest.to_string());
    } else {
        map.remove(name);
    }
}

/// Poda del guard degradado: elimina las entradas de contenedores que ya no
/// están presentes en el ciclo (renombrado/recreación con nombre nuevo), para
/// evitar que el mapa crezca sin límite.
fn retain_present_containers(map: &mut HashMap<String, String>, present: &HashSet<String>) {
    map.retain(|name, _| is_present(name, present));
}

/// ¿Está el contenedor en estado terminal `failed-stopped`? Un contenedor así
/// MUST saltarse aunque `has_update == true`, hasta intervención explícita del
/// operador (design D9).
fn is_terminal_suppressed(name: &str, terminal_failed: &HashSet<String>) -> bool {
    terminal_failed.contains(name)
}

/// Marca (`terminal = true`) o limpia (`terminal = false`) un contenedor en el
/// conjunto `terminal_failed`. Simétrico: se inserta al alcanzar
/// [`GuardOutcome::FailedStopped`] y se elimina al resolverse el update o tras
/// una intervención explícita.
fn record_terminal_failed(set: &mut HashSet<String>, name: &str, terminal: bool) {
    if terminal {
        set.insert(name.to_string());
    } else {
        set.remove(name);
    }
}

/// Poda del estado terminal: descarta entradas de contenedores que ya no
/// existen (renombrado/recreación) para evitar crecimiento ilimitado.
fn retain_present_terminal(set: &mut HashSet<String>, present: &HashSet<String>) {
    set.retain(|name| is_present(name, present));
}

/// Poda del anti-churn de rollback (D10): descarta entradas de contenedores que
/// ya no existen (renombrado/recreación) para evitar crecimiento ilimitado.
fn retain_present_rolled_back(map: &mut HashMap<String, String>, present: &HashSet<String>) {
    map.retain(|name, _| is_present(name, present));
}

/// Compute the update decision for a container from a resolved remote digest.
///
/// Returns `None` when the remote resolution failed: the caller MUST preserve
/// the previous `has_update` state rather than forcing it to `false` on a
/// transient registry/network failure.
fn compute_update_decision(
    resolved: &Result<RemoteDigest, String>,
    last_remote: Option<&str>,
    image_id: &str,
    degraded_applied_manifest: Option<&str>,
) -> Option<UpdateDecision> {
    let remote = match resolved {
        Ok(r) => r,
        Err(_) => return None,
    };
    // Use image_id as the primary local reference. The last_remote_digest
    // from DB may be stale; we compare against what the container is
    // actually running (image_id).
    // However, if last_remote matches the remote config_digest, the container
    // is up to date (e.g., DB was seeded correctly but image_id is a manifest
    // digest). In that case, no update and old_digest reflects last_remote.
    let image_id_matches = !crate::updates::common::needs_update(image_id, &remote.config_digest);
    let mut has_update;
    let old_digest;
    if image_id_matches {
        has_update = false;
        old_digest = image_id.to_string();
    } else if let Some(lr) = last_remote {
        if !crate::updates::common::needs_update(lr, &remote.config_digest) {
            has_update = false;
            old_digest = lr.to_string();
        } else {
            has_update = true;
            old_digest = image_id.to_string();
        }
    } else {
        has_update = true;
        old_digest = image_id.to_string();
    };
    // Anti-bucle: no volver a actualizar por una resolución degradada del mismo
    // manifest que ya se aplicó en un ciclo anterior.
    if degraded_update_suppressed(
        remote.degraded,
        &remote.manifest_digest,
        degraded_applied_manifest,
    ) {
        has_update = false;
    }
    Some(UpdateDecision {
        has_update,
        old_digest,
        config_digest: remote.config_digest.clone(),
        manifest_digest: remote.manifest_digest.clone(),
        degraded: remote.degraded,
    })
}

/// Resolve the remote digest of an image, reusing a per-cycle cache so the
/// registry is queried at most once per unique image reference.
///
/// `resolver` is only invoked on a cache miss; failures are cached too, so a
/// broken image is not retried for every container that shares it.
async fn resolve_digest_cached<F, Fut>(
    cache: &mut HashMap<String, Result<RemoteDigest, String>>,
    image_full: &str,
    resolver: F,
) -> Result<RemoteDigest, String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<RemoteDigest, String>>,
{
    if let Some(cached) = cache.get(image_full) {
        return cached.clone();
    }
    let result = resolver().await;
    cache.insert(image_full.to_string(), result.clone());
    result
}

/// Persist the `last_remote_digest` of a container after a successful recreate.
///
/// A degraded resolution MUST NOT be persisted as-is (it reuses the manifest
/// digest and would break the next comparison). In that case the running
/// container is inspected and its real image id is stored instead. If inspect
/// fails, fall back to persisting the config_digest (which equals the manifest
/// digest in degraded mode) so the DB is never left stale. Failures are
/// logged with `ERROR` instead of panicking.
async fn persist_last_remote_digest_after_recreate(
    docker: &Docker,
    db_pool: &DbPool,
    name: &str,
    degraded: bool,
    config_digest: &str,
) {
    let digest = match digest_to_persist(degraded, config_digest) {
        PersistDigest::Config(cfg) => cfg.to_string(),
        PersistDigest::InspectRunning => {
            tracing::info!(
                "update_check: resolución DEGRADED para '{}'; se inspecciona el contenedor para persistir el config digest real (no se persiste el manifest)",
                name
            );
            match docker
                .inspect_container(name, None::<InspectContainerOptions>)
                .await
            {
                Ok(inspect) => match inspect.image {
                    Some(image_id) => image_id,
                    None => {
                        tracing::error!(
                            "update_check: inspect_container('{}') sin image id; usando config_digest como fallback",
                            name
                        );
                        config_digest.to_string()
                    }
                },
                Err(e) => {
                    tracing::error!(
                        "update_check: inspect_container('{}') falló: {}; usando config_digest como fallback",
                        name,
                        e
                    );
                    config_digest.to_string()
                }
            }
        }
    };
    if let Ok(conn) = db_pool.get().await {
        match conn.lock() {
            Ok(guard) => {
                let _ = db::update_container_last_remote_digest(&guard, name, &digest);
            }
            Err(e) => tracing::error!(
                "update_check: mutex de DB envenenado al persistir digest de '{}': {}",
                name,
                e
            ),
        }
    } else {
        tracing::error!(
            "update_check: no se pudo obtener conexión DB para persistir digest de '{}'",
            name
        );
    }
}

/// RAII guard for `update_in_progress`.
///
/// Removes the container name from the set on drop — including on panic or
/// early return — so `state_worker` never silences notifications forever.
/// `tokio::sync::Mutex` cannot be locked synchronously; if the lock is held at
/// drop time the removal is deferred to a spawned task.
struct InProgressGuard {
    set: Arc<Mutex<HashSet<String>>>,
    name: String,
}

impl InProgressGuard {
    async fn acquire(set: Arc<Mutex<HashSet<String>>>, name: String) -> Self {
        set.lock().await.insert(name.clone());
        Self { set, name }
    }
}

impl Drop for InProgressGuard {
    fn drop(&mut self) {
        let set = Arc::clone(&self.set);
        let name = std::mem::take(&mut self.name);

        // Fast path: lock free → remove synchronously.
        {
            let lock = set.try_lock();
            if let Ok(mut guard) = lock {
                guard.remove(&name);
                return;
            }
        }

        // Lock held: defer removal to a spawned task (cannot await in Drop).
        let deferred = Arc::clone(&set);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                deferred.lock().await.remove(&name);
            });
        } else {
            tracing::error!(
                "update_in_progress: no hay runtime Tokio para limpiar '{}'",
                name
            );
        }
    }
}

/// Persistir has_update en DB (helper)
async fn sqlite_update_has_update(db_pool: &DbPool, name: &str, has_update: bool) {
    match db_pool.get().await {
        Ok(obj) => match obj.lock() {
            Ok(conn) => {
                let _ = db::update_container_has_update(&conn, name, has_update);
            }
            Err(e) => tracing::error!(
                "update_check: mutex de DB envenenado al persistir has_update de '{}': {}",
                name,
                e
            ),
        },
        Err(e) => tracing::error!(
            "update_check: no se pudo obtener conexión DB para has_update de '{}': {}",
            name,
            e
        ),
    }
}

/// Append a update history (helper)
#[allow(clippy::too_many_arguments)]
async fn sqlite_append_update(
    db_pool: &DbPool,
    update_history: &Arc<Mutex<Vec<UpdateHistoryEntry>>>,
    name: &str,
    image: &str,
    old_digest: &str,
    new_digest: &str,
    status: &str,
    duration_ms: u64,
    attempts: u32,
) {
    let entry = UpdateHistoryEntry {
        container: name.to_string(),
        image: image.to_string(),
        old_digest: old_digest.to_string(),
        new_digest: new_digest.to_string(),
        timestamp: crate::timezone::now_formatted(),
        status: status.to_string(),
        duration_ms,
        attempts,
    };
    // Publicar en memoria y soltar el guard ANTES del await de DB, para no
    // retener el mutex del historial durante la E/S.
    {
        let mut hist = update_history.lock().await;
        hist.push(entry.clone());
    }
    match db_pool.get().await {
        Ok(obj) => match obj.lock() {
            Ok(conn) => {
                append_history_best_effort(&conn, &entry);
            }
            Err(e) => tracing::error!(
                "update_check: mutex de DB envenenado al anexar historial de '{}': {}",
                name,
                e
            ),
        },
        Err(e) => tracing::error!(
            "update_check: no se pudo obtener conexión DB para historial de '{}': {}",
            name,
            e
        ),
    }
}

/// Persiste `entry` en el histórico en modo best-effort: si
/// `db::append_update_history` falla, registra el error con nivel `error`
/// incluyendo el contenedor y la imagen. No propaga el fallo —la operación
/// principal del scheduler debe continuar— pero tampoco lo descarta en silencio.
fn append_history_best_effort(conn: &rusqlite::Connection, entry: &UpdateHistoryEntry) {
    if let Err(e) = db::append_update_history(conn, entry) {
        tracing::error!(
            "update_check: fallo al anexar historial de '{}' (imagen '{}'): {}",
            entry.container,
            entry.image,
            e
        );
    }
}

/// Carga el mapa de nombre → last_remote_digest desde la DB.
/// Se usa para comparar contra el digest remoto actual y evitar
/// re-descargar imágenes que no han cambiado.
async fn load_last_remote_digest_map(db_pool: &DbPool) -> HashMap<String, String> {
    let conn = match db_pool.get().await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(
                "update_check: no se pudo obtener conexión DB para cargar last_remote_digest: {}",
                e
            );
            return HashMap::new();
        }
    };
    let guard = match conn.lock() {
        Ok(g) => g,
        Err(e) => {
            tracing::error!(
                "update_check: mutex de DB envenenado al cargar last_remote_digest: {}",
                e
            );
            return HashMap::new();
        }
    };
    let mut stmt = match guard
        .prepare("SELECT name, last_remote_digest FROM containers WHERE last_remote_digest != ''")
    {
        Ok(s) => s,
        Err(_) => return HashMap::new(),
    };
    let rows = match stmt.query_map([], |row| {
        let name: String = row.get(0)?;
        let digest: String = row.get(1)?;
        Ok((name, digest))
    }) {
        Ok(r) => r,
        Err(_) => return HashMap::new(),
    };
    rows.filter_map(|r| r.ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn match_cron(cron: &str, dt: &jiff::ZonedDateTime) -> bool {
        let expr = format!("0 {}", cron);
        // Igual que el worker: parser con `dom_and_dow(true)` vía el helper
        // único de `timezone`, para que el test caracterice la semántica real.
        match crate::timezone::parse_cron(&expr) {
            Ok(croner_cron) => match croner_cron.is_time_matching(dt) {
                Ok(true) => true,
                Ok(false) => false,
                Err(_) => false,
            },
            Err(e) => {
                tracing::warn!("Invalid cron expression '{}': {}", cron, e);
                false
            }
        }
    }

    // Helper to create a ZonedDateTime in UTC
    fn utc_dt(
        year: i32,
        month: i8,
        day: i8,
        hour: i8,
        minute: i8,
        second: i8,
    ) -> jiff::ZonedDateTime {
        jiff::civil::date(year as i16, month, day)
            .at(hour, minute, second, 0)
            .in_tz("UTC")
            .unwrap_or_else(|_| jiff::ZonedDateTime::now())
    }

    // Helper to create a ZonedDateTime in system timezone (UTC for tests)
    fn local_dt(
        year: i32,
        month: i8,
        day: i8,
        hour: i8,
        minute: i8,
        second: i8,
    ) -> jiff::ZonedDateTime {
        utc_dt(year, month, day, hour, minute, second)
    }

    #[test]
    fn test_match_cron_every_minute() {
        let dt = local_dt(2024, 1, 1, 12, 0, 0);
        assert!(match_cron("* * * * *", &dt));
    }

    #[test]
    fn test_match_cron_specific_minute() {
        let dt = local_dt(2024, 1, 1, 12, 30, 0);
        assert!(match_cron("30 * * * *", &dt));
    }

    #[test]
    fn test_match_cron_wrong_minute() {
        let dt = local_dt(2024, 1, 1, 12, 15, 0);
        assert!(!match_cron("0 * * * *", &dt));
    }

    #[test]
    fn test_match_cron_invalid_expression() {
        let dt = jiff::ZonedDateTime::now().with_time_zone(jiff::tz::TimeZone::UTC);
        assert!(!match_cron("invalid", &dt));
    }

    #[test]
    fn test_match_cron_empty() {
        let dt = jiff::ZonedDateTime::now().with_time_zone(jiff::tz::TimeZone::UTC);
        assert!(!match_cron("", &dt));
    }

    #[test]
    fn test_match_cron_every_5_minutes_first() {
        let dt = local_dt(2024, 1, 1, 12, 0, 0);
        assert!(match_cron("*/5 * * * *", &dt));
    }

    #[test]
    fn test_match_cron_every_5_minutes_fifth() {
        let dt = local_dt(2024, 1, 1, 12, 5, 0);
        assert!(match_cron("*/5 * * * *", &dt));
    }

    #[test]
    fn test_match_cron_every_5_minutes_wrong() {
        let dt = local_dt(2024, 1, 1, 12, 3, 0);
        assert!(!match_cron("*/5 * * * *", &dt));
    }

    #[test]
    fn test_match_cron_specific_hour() {
        let dt_utc = utc_dt(2024, 1, 1, 3, 0, 0);
        // dt is already in UTC, for test purposes this matches
        let dt = dt_utc;
        assert!(match_cron("0 3 * * *", &dt));
    }

    #[test]
    fn test_match_cron_wrong_hour() {
        let dt_utc = utc_dt(2024, 1, 1, 4, 0, 0);
        let dt = dt_utc;
        assert!(!match_cron("0 3 * * *", &dt));
    }

    #[test]
    fn test_match_cron_daily_at_midnight() {
        let dt_utc = utc_dt(2024, 6, 15, 0, 0, 0);
        let dt = dt_utc;
        assert!(match_cron("0 0 * * *", &dt));
    }

    #[test]
    fn test_match_cron_range_hours() {
        let dt = local_dt(2024, 1, 1, 12, 0, 0);
        assert!(match_cron("0 9-17 * * *", &dt));
    }

    #[test]
    fn test_match_cron_outside_range_hours() {
        let dt = local_dt(2024, 1, 1, 20, 0, 0);
        assert!(!match_cron("0 9-17 * * *", &dt));
    }

    #[test]
    fn test_match_cron_weekly() {
        let dt_utc = utc_dt(2024, 1, 7, 0, 0, 0);
        let dt = dt_utc;
        let _ = match_cron("0 0 * * 0", &dt);
    }

    #[test]
    fn test_match_cron_not_weekly() {
        let dt = local_dt(2024, 1, 8, 0, 0, 0);
        let _ = match_cron("0 0 * * 0", &dt);
    }

    // ── Semántica DOM∧DOW (spec backend/time): `0 6 13 * 1` exige día 13
    // Y lunes a la vez, como hacía `cron` 0.17. El parser por defecto de
    // croner aplicaría OR y estas dos primeras fechas coincidirían.

    #[test]
    fn test_match_cron_dom_and_dow_day13_not_monday_no_match() {
        // 2024-01-13 es sábado: día 13, pero no lunes.
        let dt = utc_dt(2024, 1, 13, 6, 0, 0);
        assert!(!match_cron("0 6 13 * 1", &dt));
    }

    #[test]
    fn test_match_cron_dom_and_dow_monday_not_day13_no_match() {
        // 2024-01-08 es lunes: DOW=1, pero no día 13.
        let dt = utc_dt(2024, 1, 8, 6, 0, 0);
        assert!(!match_cron("0 6 13 * 1", &dt));
    }

    #[test]
    fn test_match_cron_dom_and_dow_day13_and_monday_match() {
        // 2024-05-13 es lunes día 13.
        let dt = utc_dt(2024, 5, 13, 6, 0, 0);
        assert!(match_cron("0 6 13 * 1", &dt));
    }

    // ── Deduplicación por imagen (update-check-robustness) ──

    fn remote(manifest: &str, config: &str, tag: &str, degraded: bool) -> RemoteDigest {
        RemoteDigest {
            manifest_digest: manifest.to_string(),
            config_digest: config.to_string(),
            tag: tag.to_string(),
            degraded,
        }
    }

    #[tokio::test]
    async fn test_resolve_digest_cached_dedups_same_image() {
        let mut cache: HashMap<String, Result<RemoteDigest, String>> = HashMap::new();
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for _ in 0..3 {
            let calls = calls.clone();
            let result = resolve_digest_cached(&mut cache, "wordpress:fpm-alpine", || async move {
                calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(remote(
                    "sha256:manifest",
                    "sha256:config",
                    "fpm-alpine",
                    false,
                ))
            })
            .await;
            assert_eq!(result.unwrap().config_digest, "sha256:config");
        }
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "la imagen compartida debe resolverse una sola vez"
        );
        assert_eq!(cache.len(), 1);
    }

    #[tokio::test]
    async fn test_resolve_digest_cached_distinct_images_resolve_each() {
        let mut cache: HashMap<String, Result<RemoteDigest, String>> = HashMap::new();
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for key in ["postgres:17", "postgres:18-alpine"] {
            let calls = calls.clone();
            let _ = resolve_digest_cached(&mut cache, key, || async move {
                calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(remote("m", "c", "t", false))
            })
            .await;
        }
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert_eq!(cache.len(), 2);
    }

    #[tokio::test]
    async fn test_resolve_digest_cached_caches_errors_too() {
        let mut cache: HashMap<String, Result<RemoteDigest, String>> = HashMap::new();
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for _ in 0..2 {
            let calls = calls.clone();
            let result: Result<RemoteDigest, String> =
                resolve_digest_cached(&mut cache, "broken:image", || async move {
                    calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Err("registry down".to_string())
                })
                .await;
            assert!(result.is_err());
        }
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "un fallo también se cachea dentro del mismo ciclo"
        );
    }

    // ── Errores que no pisan estado ──

    #[test]
    fn test_compute_update_decision_error_yields_none() {
        let err: Result<RemoteDigest, String> = Err("registry unreachable".into());
        assert!(
            compute_update_decision(&err, Some("sha256:old"), "sha256:img", None).is_none(),
            "un error de resolución no debe producir decisión (no pisar estado)"
        );
    }

    #[test]
    fn test_compute_update_decision_same_config_no_update() {
        let ok: Result<RemoteDigest, String> =
            Ok(remote("sha256:manifest", "sha256:config", "latest", false));
        let d = compute_update_decision(&ok, Some("sha256:config"), "sha256:img", None).unwrap();
        assert!(!d.has_update);
        assert_eq!(d.old_digest, "sha256:config");
        assert_eq!(d.config_digest, "sha256:config");
        assert_eq!(d.manifest_digest, "sha256:manifest");
        assert!(!d.degraded);
    }

    #[test]
    fn test_compute_update_decision_first_run_uses_image_id() {
        let ok: Result<RemoteDigest, String> = Ok(remote(
            "sha256:manifest",
            "sha256:newconfig",
            "latest",
            false,
        ));
        let d = compute_update_decision(&ok, None, "sha256:imgid", None).unwrap();
        assert!(d.has_update);
        assert_eq!(d.old_digest, "sha256:imgid");
        assert_eq!(d.config_digest, "sha256:newconfig");
    }

    #[test]
    fn test_compute_update_decision_degraded_suppressed_when_already_applied() {
        let ok: Result<RemoteDigest, String> = Ok(remote("sha256:M", "sha256:M", "latest", true));
        // Mismo manifest ya aplicado en modo degradado → no re-update (anti-bucle).
        let suppressed =
            compute_update_decision(&ok, Some("sha256:C"), "sha256:img", Some("sha256:M")).unwrap();
        assert!(!suppressed.has_update);
        assert!(suppressed.degraded);
        // Manifest distinto → sí se permite actualizar.
        let allowed =
            compute_update_decision(&ok, Some("sha256:C"), "sha256:img", Some("sha256:M2"))
                .unwrap();
        assert!(allowed.has_update);
    }

    /// RED (fix-false-positive-updates / scheduler spec scenario 1):
    /// last_remote_digest en BD está stale, pero el contenedor ya corre el
    /// image_id que coincide con el config_digest remoto => no hay update.
    /// La referencia primaria debe ser el image_id real, no el last_remote stale.
    #[test]
    fn test_compute_update_decision_stale_last_remote_but_image_id_matches_remote() {
        let ok: Result<RemoteDigest, String> = Ok(remote(
            "sha256:manifest",
            "sha256:NEW", // remote config_digest
            "latest",
            false,
        ));
        // last_remote (DB) stale = OLD, pero image_id real = NEW (ya al día)
        let d = compute_update_decision(&ok, Some("sha256:OLD"), "sha256:NEW", None).unwrap();
        assert!(
            !d.has_update,
            "no debe reportar update: image_id real ya coincide con remote config_digest"
        );
        // old_digest debe reflejar la referencia local real (image_id), no el stale
        assert_eq!(
            d.old_digest, "sha256:NEW",
            "old_digest debe basarse en image_id real, no en last_remote_digest stale"
        );
    }

    /// RED (fix-false-positive-updates / persistence spec scenario 3):
    /// resolución degradada + inspect falla => no debe retornar dejando la BD
    /// sin persistir; debe persistir el config_digest de fallback (best-effort)
    /// para que el siguiente ciclo pueda reseedear desde image_id real.
    #[tokio::test]
    async fn test_persist_last_remote_digest_after_recreate_degraded_inspect_failure_persists_fallback(
    ) {
        use rusqlite::params;

        // DB de fichero (tempdir) con esquema real.
        let dir = tempfile::tempdir().expect("tempdir");
        let db_path = dir.path().join("test.db");
        let db_path_str = db_path.to_str().expect("utf8 path");
        let pool = crate::db::init_db(db_path_str).await.expect("init_db");

        // Sembrar contenedor con last_remote_digest stale.
        {
            let conn = pool.get().await.expect("conn");
            let guard = conn.lock().expect("lock");
            guard
                .execute(
                    "INSERT INTO containers (id, name, image, image_tag, last_remote_digest, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))",
                    params!["id1", "c1", "nginx", "latest", "sha256:stale-old"],
                )
                .expect("insert container");
        }

        // Docker apuntando a endpoint local inexistente => inspect falla.
        let docker =
            Docker::connect_with_http("http://127.0.0.1:1", 1, bollard::API_DEFAULT_VERSION)
                .expect("docker client");

        persist_last_remote_digest_after_recreate(
            &docker,
            &pool,
            "c1",
            true,                  // degraded
            "sha256:manifest-dig", // config_digest (degraded == manifest) fallback
        )
        .await;

        let stored = {
            let conn = pool.get().await.expect("conn");
            let guard = conn.lock().expect("lock");
            crate::db::get_container_last_remote_digest(&guard, "c1")
        };

        assert_eq!(
            stored.as_deref(),
            Some("sha256:manifest-dig"),
            "ante fallo de inspect en resolución degradada debe persistir el config_digest fallback, no dejar stale"
        );
    }

    // ── Decisión de persistencia (degradado → inspeccionar contenedor) ──

    #[test]
    fn test_digest_to_persist_normal_uses_config() {
        assert_eq!(
            digest_to_persist(false, "sha256:config"),
            PersistDigest::Config("sha256:config")
        );
    }

    #[test]
    fn test_digest_to_persist_degraded_uses_inspect_fallback() {
        // El config digest degradado (== manifest) NO debe persistirse.
        assert_eq!(
            digest_to_persist(true, "sha256:manifest"),
            PersistDigest::InspectRunning
        );
    }

    #[test]
    fn test_degraded_update_suppressed_helper() {
        assert!(degraded_update_suppressed(
            true,
            "sha256:M",
            Some("sha256:M")
        ));
        assert!(!degraded_update_suppressed(
            true,
            "sha256:M2",
            Some("sha256:M")
        ));
        assert!(!degraded_update_suppressed(
            false,
            "sha256:M",
            Some("sha256:M")
        ));
        assert!(!degraded_update_suppressed(true, "sha256:M", None));
    }

    // ── Guard degradado: registro y poda (scheduler-reliability) ──

    #[test]
    fn test_record_degraded_applied_inserts_on_degraded() {
        let mut map = HashMap::new();
        record_degraded_applied(&mut map, "app", true, "sha256:M");
        assert_eq!(map.get("app").map(|s| s.as_str()), Some("sha256:M"));
    }

    #[test]
    fn test_record_degraded_applied_removes_on_reliable() {
        let mut map = HashMap::new();
        record_degraded_applied(&mut map, "app", true, "sha256:M");
        record_degraded_applied(&mut map, "app", false, "sha256:M");
        assert!(
            !map.contains_key("app"),
            "una resolución fiable limpia la entrada"
        );
    }

    #[test]
    fn test_record_degraded_applied_is_idempotent() {
        let mut map = HashMap::new();
        record_degraded_applied(&mut map, "app", true, "sha256:M");
        record_degraded_applied(&mut map, "app", true, "sha256:M");
        assert_eq!(map.len(), 1, "no debe duplicar entradas");
        assert_eq!(map.get("app").map(|s| s.as_str()), Some("sha256:M"));
    }

    #[test]
    fn test_record_degraded_applied_scoped_per_container() {
        let mut map = HashMap::new();
        record_degraded_applied(&mut map, "a", true, "sha256:A");
        record_degraded_applied(&mut map, "b", true, "sha256:B");
        record_degraded_applied(&mut map, "a", false, "sha256:A");
        assert!(!map.contains_key("a"));
        assert_eq!(map.get("b").map(|s| s.as_str()), Some("sha256:B"));
    }

    /// Valor real: tras registrar un pull degradado, la siguiente decisión
    /// (`compute_update_decision`) suprime el mismo manifest; un manifest nuevo
    /// no se suprime.
    #[test]
    fn test_recorded_degraded_manifest_suppresses_next_decision() {
        let mut map = HashMap::new();
        record_degraded_applied(&mut map, "app", true, "sha256:M");
        let same: Result<RemoteDigest, String> = Ok(remote("sha256:M", "sha256:M", "latest", true));
        let d = compute_update_decision(
            &same,
            Some("sha256:C"),
            "sha256:img",
            map.get("app").map(|s| s.as_str()),
        )
        .unwrap();
        assert!(
            !d.has_update,
            "el manifest degradado ya aplicado no vuelve a actualizar"
        );
        let new: Result<RemoteDigest, String> =
            Ok(remote("sha256:M2", "sha256:M2", "latest", true));
        let d2 = compute_update_decision(
            &new,
            Some("sha256:C"),
            "sha256:img",
            map.get("app").map(|s| s.as_str()),
        )
        .unwrap();
        assert!(d2.has_update, "un manifest degradado nuevo no se suprime");
    }

    // ── Poda del guard degradado (scheduler-reliability) ──

    #[test]
    fn test_retain_present_containers_removes_stale() {
        let mut map = HashMap::new();
        map.insert("keep".to_string(), "sha256:A".to_string());
        map.insert("stale".to_string(), "sha256:B".to_string());
        let present: HashSet<String> = std::iter::once("keep".to_string()).collect();
        retain_present_containers(&mut map, &present);
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("keep").map(|s| s.as_str()), Some("sha256:A"));
        assert!(!map.contains_key("stale"));
    }

    #[test]
    fn test_retain_present_containers_keeps_all_present() {
        let mut map = HashMap::new();
        map.insert("a".to_string(), "sha256:A".to_string());
        let present: HashSet<String> = std::iter::once("a".to_string()).collect();
        retain_present_containers(&mut map, &present);
        assert_eq!(map.len(), 1);
    }

    // ── Supresión de reintentos tras `failed-stopped` (design D9) ──

    #[test]
    fn test_is_terminal_suppressed_true_when_present() {
        let mut set = HashSet::new();
        set.insert("app".to_string());
        assert!(is_terminal_suppressed("app", &set));
    }

    #[test]
    fn test_is_terminal_suppressed_false_when_absent() {
        let set = HashSet::new();
        assert!(!is_terminal_suppressed("app", &set));
    }

    #[test]
    fn test_record_terminal_failed_is_symmetric() {
        let mut set = HashSet::new();
        record_terminal_failed(&mut set, "app", true);
        assert!(set.contains("app"), "FailedStopped inserta el contenedor");
        record_terminal_failed(&mut set, "app", false);
        assert!(
            !set.contains("app"),
            "la limpieza (has_update=false / intervención) elimina la entrada"
        );
    }

    #[test]
    fn test_record_terminal_failed_scoped_per_container() {
        let mut set = HashSet::new();
        record_terminal_failed(&mut set, "a", true);
        record_terminal_failed(&mut set, "b", true);
        record_terminal_failed(&mut set, "a", false);
        assert!(!set.contains("a"));
        assert!(set.contains("b"));
    }

    /// Escenario «No hay reintentos infinitos tras el fallo terminal»: aunque
    /// el digest remoto siga reportando un update pendiente (`has_update`),
    /// un contenedor en `terminal_failed` NO produce decisión de update.
    #[test]
    fn test_terminal_failed_suppresses_decision_despite_has_update() {
        let mut set = HashSet::new();
        record_terminal_failed(&mut set, "app", true);

        let ok: Result<RemoteDigest, String> =
            Ok(remote("sha256:M", "sha256:newconfig", "latest", false));
        let decision = compute_update_decision(&ok, Some("sha256:old"), "sha256:img", None)
            .expect("resolución correcta");
        assert!(
            decision.has_update,
            "el registry sí reporta un update pendiente"
        );
        assert!(
            is_terminal_suppressed("app", &set),
            "en estado terminal el worker descarta la decisión de update"
        );
    }

    #[test]
    fn test_terminal_failed_does_not_suppress_other_container() {
        let mut set = HashSet::new();
        record_terminal_failed(&mut set, "app", true);
        assert!(!is_terminal_suppressed("other", &set));
    }

    /// Escenario «Supresión obsoleta se reconcilia en el primer ciclo»: una
    /// supresión restaurada desde el historial se elimina cuando la decisión en
    /// vivo ya no reporta update pendiente (`!decision.has_update`), replicando
    /// la limpieza de runtime del primer ciclo del worker (no queda suprimida
    /// indefinidamente).
    #[test]
    fn test_terminal_failed_first_cycle_cleanup_removes_stale_suppression() {
        // Estado restaurado desde el historial: `app` suprimido.
        let mut set = HashSet::new();
        record_terminal_failed(&mut set, "app", true);

        // Decisión en vivo SIN update pendiente (registry ya al día).
        let ok: Result<RemoteDigest, String> = Ok(remote("sha256:M", "sha256:M", "latest", false));
        let decision = compute_update_decision(&ok, Some("sha256:M"), "sha256:img", None)
            .expect("resolución correcta");
        assert!(!decision.has_update, "no hay update pendiente en vivo");

        // Limpieza de runtime del primer ciclo (condición `!decision.has_update`).
        if !decision.has_update {
            record_terminal_failed(&mut set, "app", false);
        }
        assert!(
            !is_terminal_suppressed("app", &set),
            "la supresión obsoleta converge en el primer ciclo"
        );
    }

    /// Escenario «Supresión vigente se mantiene (D9)»: si la decisión en vivo
    /// sigue reportando update pendiente, el primer ciclo NO limpia.
    #[test]
    fn test_terminal_failed_first_cycle_keeps_suppression_when_update_pending() {
        let mut set = HashSet::new();
        record_terminal_failed(&mut set, "app", true);

        let ok: Result<RemoteDigest, String> =
            Ok(remote("sha256:M", "sha256:newconfig", "latest", false));
        let decision = compute_update_decision(&ok, Some("sha256:old"), "sha256:img", None)
            .expect("resolución correcta");
        assert!(
            decision.has_update,
            "el registry sigue reportando update pendiente"
        );

        if !decision.has_update {
            record_terminal_failed(&mut set, "app", false);
        }
        assert!(
            is_terminal_suppressed("app", &set),
            "se mantiene la supresión (D9) hasta intervención manual"
        );
    }

    /// Test de forma: la fuente del worker no debe paniquear sobre el pool ni
    /// sobre los locks de conexión. Los patrones se componen en runtime para
    /// que el literal prohibido no aparezca en el propio archivo.
    #[test]
    fn test_no_unwrap_on_pool_or_lock_in_scheduler() {
        let src = include_str!("scheduler.rs");
        let pool_unwrap = concat!("db_pool.get().await.", "unwrap()");
        let lock_unwrap = concat!("lock().", "unwrap()");
        assert!(
            !src.contains(pool_unwrap),
            "scheduler.rs no debe paniquear al obtener una conexión del pool"
        );
        assert!(
            !src.contains(lock_unwrap),
            "scheduler.rs no debe paniquear sobre el mutex de conexión"
        );
    }

    /// RED (#210): un append de histórico fallido en el camino best-effort no
    /// debe silenciarse. El helper debe registrar un `tracing::error!` que
    /// incluya el contenedor y la imagen afectados (y no propagar el fallo).
    #[test]
    fn test_append_history_best_effort_logs_error() {
        use rusqlite::{Connection, OpenFlags};
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        /// `MakeWriter` que acumula el log formateado en memoria para poder
        /// afirmar sobre él sin tocar la salida estándar.
        #[derive(Clone, Default)]
        struct BufWriter(Arc<Mutex<Vec<u8>>>);

        impl Write for BufWriter {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0
                    .lock()
                    .expect("buffer de log no envenenado")
                    .extend_from_slice(buf);
                Ok(buf.len())
            }

            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        impl<'a> tracing_subscriber::fmt::writer::MakeWriter<'a> for BufWriter {
            type Writer = BufWriter;

            fn make_writer(&'a self) -> Self::Writer {
                self.clone()
            }
        }

        // DB temporal con el esquema real, cerrada y reabierta en solo lectura:
        // cualquier INSERT devuelve `SQLITE_READONLY`.
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("history.db");
        {
            let conn = Connection::open(&path).expect("abrir DB temporal");
            db::apply_schema(&conn).expect("aplicar esquema");
        }
        let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .expect("reabrir en solo lectura");

        let entry = UpdateHistoryEntry {
            container: "app".to_string(),
            image: "nginx:latest".to_string(),
            old_digest: String::new(),
            new_digest: String::new(),
            timestamp: "2024-01-01T00:00:00".to_string(),
            status: "updated".to_string(),
            duration_ms: 0,
            attempts: 0,
        };

        let buf = BufWriter::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(buf.clone())
            .with_max_level(tracing::Level::ERROR)
            .finish();

        // El helper loguea el fallo y no propaga `Result` (best-effort).
        tracing::subscriber::with_default(subscriber, || append_history_best_effort(&conn, &entry));

        let logged =
            String::from_utf8(buf.0.lock().expect("buffer de log").clone()).expect("log en UTF-8");
        assert!(
            logged.contains("app"),
            "el log debe incluir el contenedor afectado; se obtuvo: {logged:?}"
        );
        assert!(
            logged.contains("nginx:latest"),
            "el log debe incluir la imagen afectada; se obtuvo: {logged:?}"
        );
        assert!(
            logged.to_lowercase().contains("fallo"),
            "el log debe indicar el fallo del append; se obtuvo: {logged:?}"
        );
    }
}
