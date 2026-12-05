use crate::state::http_client;
use crate::updates::registry_auth::{self, RegistryCredentials};
use bollard::Docker;
use percent_encoding::{utf8_percent_encode, AsciiSet, CONTROLS};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

/// Global deadline for resolving a remote digest.
///
/// Covers the *whole* resolution, including waiting for a semaphore permit
/// (Issue #225). Shared with tests so they stay in sync with the impl.
const DIGEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Error message surfaced when [`DIGEST_TIMEOUT`] is exceeded.
const DIGEST_TIMEOUT_MSG: &str = "timeout 30s exceeded";

/// Maximum number of concurrent registry manifest fetches.
///
/// A single `check_and_apply_all` batch is sequential (one container at a
/// time), so this is not intra-batch parallelism. The ceiling bounds the
/// total in-flight registry requests across *overlapping* triggers: a batch
/// `check` can run while a manual single-container check, an `apply`, or the
/// background scheduler/stacks probes resolve their own digests. 8 keeps that
/// overlap from piling up waiters and exhausting [`DIGEST_TIMEOUT`].
const DIGEST_SEMAPHORE_LIMIT: usize = 8;

/// Issue #225 requires at least 8 concurrent registry fetches; enforce it at
/// compile time so lowering the constant cannot silently regress.
const _: () = assert!(DIGEST_SEMAPHORE_LIMIT >= 8);

/// Semaphore to limit concurrent registry manifest fetches to prevent 429 rate limiting.
fn digest_semaphore() -> &'static Semaphore {
    static SEMAPHORE: OnceLock<Semaphore> = OnceLock::new();
    SEMAPHORE.get_or_init(|| Semaphore::new(DIGEST_SEMAPHORE_LIMIT))
}

struct CachedToken {
    token: String,
    fetched_at: Instant,
}

/// Cache tokens per registry to avoid redundant auth requests.
///
/// The cache key includes the `token_url`, the `repo` and the **username** (not
/// the password). A password rotation for the same user therefore keeps reusing
/// the previously issued token until it expires (up to 5 minutes).
fn token_cache() -> &'static Mutex<HashMap<String, CachedToken>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedToken>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Parsed image reference with registry, repo, tag, optional digest, and
/// digest-only flag.
pub struct ImageRef {
    pub registry: String,
    pub repo: String,
    pub tag: String,
    /// Digest suffix when the reference is pinned (`repo:tag@sha256:...`).
    pub digest: Option<String>,
    pub digest_only: bool,
}

/// Parse a full image reference into its components.
///
/// Rules:
/// - `sha256:<digest>` (bare digest) or an empty string → `digest_only = true`.
/// - If the first path segment contains `.` or `:` it is a registry host
///   (e.g. `ghcr.io`, `registry.example.com:5000`); otherwise the image is
///   assumed to come from Docker Hub (`docker.io`).
/// - A leading `docker.io/` prefix on the remainder is stripped.
/// - The tag is extracted after the last `:` (unless it is part of a port).
/// - A `@sha256:...` suffix is captured in `digest` and stripped from the
///   name; the real tag is preserved (never replaced by the literal `"digest"`).
/// - If there is no tag it defaults to `"latest"`.
/// - For Docker Hub images with a single-component repo (no `/`), the repo is
///   prefixed with `library/` (e.g. `nginx:latest` → `library/nginx`).
///
/// Examples:
/// - `nginx:latest` → registry=`docker.io`, repo=`library/nginx`, tag=`latest`
/// - `ghcr.io/owner/repo:tag` → registry=`ghcr.io`, repo=`owner/repo`, tag=`tag`
/// - `postgres:17-alpine` → registry=`docker.io`, repo=`library/postgres`, tag=`17-alpine`
/// - `registry.example.com:5000/myimage:v2` → registry=`registry.example.com:5000`, repo=`myimage`, tag=`v2`
/// - `docker.io/library/redis@sha256:...` → registry=`docker.io`, repo=`library/redis`, tag=`latest`, digest=`Some("sha256:...")`
/// - `gitea/gitea:1.27.3@sha256:...` → registry=`docker.io`, repo=`gitea/gitea`, tag=`1.27.3`, digest=`Some("sha256:...")`
/// - `sha256:abc123...` → digest_only=`true`
pub fn parse_image_ref(image_full: &str) -> ImageRef {
    // Bare digest or empty reference → no repo/tag to resolve.
    if image_full.is_empty() || image_full.starts_with("sha256:") {
        return ImageRef {
            registry: String::new(),
            repo: String::new(),
            tag: String::new(),
            digest: None,
            digest_only: true,
        };
    }

    // Split off a possible digest suffix (`repo:tag@sha256:...`), preserving
    // the real tag that precedes the `@`.
    let (name_part, digest) = match image_full.rfind('@') {
        Some(pos) => (&image_full[..pos], Some(image_full[pos + 1..].to_string())),
        None => (image_full, None),
    };

    // Determine the registry host from the first path segment, if any.
    let (registry, rest) = match name_part.find('/') {
        Some(pos) => {
            let first = &name_part[..pos];
            if first.contains('.') || first.contains(':') {
                (first.to_string(), &name_part[pos + 1..])
            } else {
                ("docker.io".to_string(), name_part)
            }
        }
        None => ("docker.io".to_string(), name_part),
    };

    // Strip an explicit `docker.io/` prefix if present.
    let rest = rest.strip_prefix("docker.io/").unwrap_or(rest);

    // Extract the tag after the last ':' (unless it is part of a port).
    let (repo, tag) = match rest.rfind(':') {
        Some(pos) if !rest[pos + 1..].contains('/') => (&rest[..pos], &rest[pos + 1..]),
        _ => (rest, "latest"),
    };

    // Docker Hub single-component names live under `library/`.
    let repo = if registry == "docker.io" && !repo.contains('/') {
        format!("library/{}", repo)
    } else {
        repo.to_string()
    };

    ImageRef {
        registry,
        repo,
        tag: tag.to_string(),
        digest,
        digest_only: false,
    }
}

/// Return the tag-based reference of an image, stripping any `@sha256:...`
/// digest suffix. Used to build clean `Config.Image` values and to retag
/// after pulling by digest.
///
/// Examples:
/// - `gitea/gitea:1.27.3@sha256:abc...` → `gitea/gitea:1.27.3`
/// - `nginx:alpine` → `nginx:alpine`
/// - `sha256:abc...` → `sha256:abc...` (no `@`)
pub fn tag_ref(image_full: &str) -> &str {
    match image_full.find('@') {
        Some(pos) => &image_full[..pos],
        None => image_full,
    }
}

/// Result of a remote digest check.
///
/// `degraded` is `true` when the registry could not provide the real config
/// digest and the manifest digest was reused as `config_digest`. A degraded
/// value MUST NOT be persisted as the running-image baseline, because
/// comparing a manifest digest against a config digest always reports a
/// spurious update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDigest {
    /// `Docker-Content-Digest` of the manifest (used to pull by digest).
    pub manifest_digest: String,
    /// Config digest (matches the local `ImageID`); untrusted when `degraded`.
    pub config_digest: String,
    /// Resolved tag.
    pub tag: String,
    /// `true` when `config_digest` is actually the manifest digest (fallback).
    pub degraded: bool,
}

/// Fetch both the manifest digest and config digest of a remote image from any registry.
///
/// Returns `(manifest_digest, config_digest, tag)` where:
/// - `manifest_digest` comes from the `Docker-Content-Digest` response header and is
///   used for pulling images via `image@manifest_digest` (Docker daemon requires a
///   manifest digest, not a config digest, in the `@digest` position).
/// - `config_digest` comes from `body["config"]["digest"]` and matches what Docker
///   stores locally as `ImageID`, so a byte-for-byte comparison is correct.
///
/// For multi-arch (manifest list) images this performs a second request to
/// resolve the platform-specific manifest and extract both the manifest digest
/// (from the platform manifest response's `Docker-Content-Digest` header) and
/// the config digest (from `body["config"]["digest"]`).
///
/// If the HTTP-based check fails with 401/403 (registry requires auth),
/// falls back to `docker.inspect_registry_image()` which uses the Docker
/// daemon's credentials (~/.docker/config.json).
///
/// Callers that need to know whether the result was degraded must use
/// [`check_remote_digest_with_docker_detailed`].
pub async fn check_remote_digest_with_docker(
    image_full: &str,
    docker: &Docker,
) -> Result<(String, String, String), String> {
    let digest = check_remote_digest_with_docker_detailed(image_full, docker).await?;
    Ok((digest.manifest_digest, digest.config_digest, digest.tag))
}

/// Like [`check_remote_digest_with_docker`] but also reports whether the
/// resolution was degraded (config digest unavailable, manifest reused).
pub async fn check_remote_digest_with_docker_detailed(
    image_full: &str,
    docker: &Docker,
) -> Result<RemoteDigest, String> {
    check_remote_digest_impl(image_full, Some(docker)).await
}

/// Outcome of a remote digest resolution.
///
/// `Degraded` is returned when the registry could not provide the real config
/// digest and the manifest digest is reused instead; comparing it against the
/// local image id may then produce a false positive.
#[derive(Debug, Clone, PartialEq, Eq)]
enum DigestResolution {
    Resolved {
        manifest_digest: String,
        config_digest: String,
        tag: String,
    },
    Degraded {
        manifest_digest: String,
        tag: String,
    },
}

/// Log level associated with a digest resolution outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DigestLogLevel {
    Info,
    Warn,
    Error,
}

/// Classify a digest resolution into its log level and message.
///
/// Pure so it can be unit-tested without touching a registry or Docker. Every
/// resolution path — HTTP success, daemon success, degraded fallback and total
/// failure — maps to exactly one level.
fn classify_digest_outcome(
    image_full: &str,
    repo: &str,
    tag: &str,
    outcome: &Result<DigestResolution, String>,
) -> (DigestLogLevel, String) {
    match outcome {
        Ok(DigestResolution::Resolved {
            manifest_digest,
            config_digest,
            ..
        }) => (
            DigestLogLevel::Info,
            format!(
                "check_remote_digest [{}:{}]: OK manifest_digest={} config_digest={}",
                repo,
                tag,
                short_digest(manifest_digest),
                short_digest(config_digest)
            ),
        ),
        Ok(DigestResolution::Degraded { manifest_digest, .. }) => (
            DigestLogLevel::Warn,
            format!(
                "check_remote_digest [{}:{}]: DEGRADED manifest_digest={} — no se pudo obtener el config digest; se usa el manifest digest para comparar (posible falso positivo)",
                repo,
                tag,
                short_digest(manifest_digest)
            ),
        ),
        Err(e) => (
            DigestLogLevel::Error,
            format!("check_remote_digest: FAILED image={}: {}", image_full, e),
        ),
    }
}

/// Resolve the remote digest of `image_full` while recording exactly one
/// outcome per invocation (`INFO` success, `WARN` degraded, `ERROR` failure).
async fn check_remote_digest_impl(
    image_full: &str,
    docker: Option<&Docker>,
) -> Result<RemoteDigest, String> {
    // Global 30s deadline covering the whole resolution, *including* waiting
    // for the semaphore permit (Issue #225). Without it a saturated semaphore
    // or a hung registry blocks the caller forever.
    tokio::time::timeout(
        DIGEST_TIMEOUT,
        check_remote_digest_inner(image_full, docker),
    )
    .await
    .map_err(|_| DIGEST_TIMEOUT_MSG.to_string())?
}

/// Inner body of [`check_remote_digest_impl`], bounded by the caller's timeout.
async fn check_remote_digest_inner(
    image_full: &str,
    docker: Option<&Docker>,
) -> Result<RemoteDigest, String> {
    let parsed = parse_image_ref(image_full);
    let repo = parsed.repo.clone();
    let tag = parsed.tag.clone();

    let outcome = resolve_remote_digest(image_full, docker).await;

    let (level, message) = classify_digest_outcome(image_full, &repo, &tag, &outcome);
    match level {
        DigestLogLevel::Info => tracing::info!("{}", message),
        DigestLogLevel::Warn => tracing::warn!("{}", message),
        DigestLogLevel::Error => tracing::error!("{}", message),
    }

    match outcome {
        Ok(DigestResolution::Resolved {
            manifest_digest,
            config_digest,
            tag,
        }) => Ok(RemoteDigest {
            manifest_digest,
            config_digest,
            tag,
            degraded: false,
        }),
        Ok(DigestResolution::Degraded {
            manifest_digest,
            tag,
        }) => Ok(RemoteDigest {
            config_digest: manifest_digest.clone(),
            manifest_digest,
            tag,
            degraded: true,
        }),
        Err(e) => Err(e),
    }
}

/// Inner resolver: performs the actual registry/daemon requests and returns the
/// raw outcome (no logging). Callers MUST go through
/// [`check_remote_digest_impl`] so the outcome is always recorded.
async fn resolve_remote_digest(
    image_full: &str,
    docker: Option<&Docker>,
) -> Result<DigestResolution, String> {
    let _permit = digest_semaphore()
        .acquire()
        .await
        .map_err(|e| format!("semaphore: {}", e))?;
    let client = http_client();
    let parsed = parse_image_ref(image_full);
    if parsed.digest_only {
        return Err("image referenced only by digest, cannot check".to_string());
    }
    // A digest-pinned reference (`repo:tag@sha256:...`) is checked by its tag,
    // never by the pin nor by the literal "digest".
    if let Some(ref digest) = parsed.digest {
        tracing::debug!(
            "check_remote_digest: imagen pinneada por digest {} — se consulta por tag '{}'",
            short_digest(digest),
            parsed.tag
        );
    }
    let registry_host = parsed.registry.clone();
    let repo = parsed.repo.clone();
    let tag = parsed.tag.clone();

    let creds = registry_auth::credentials_for_registry(&registry_host);

    tracing::info!(
        "check_remote_digest: image={} registry={} repo={} tag={}",
        image_full,
        registry_host,
        repo,
        tag
    );

    let resolution = match registry_host.as_str() {
        "docker.io" => {
            let token_url = format!(
                "https://auth.docker.io/token?service=registry.docker.io&scope=repository:{}:pull",
                repo
            );
            tracing::info!(
                "check_remote_digest [{}:{}]: docker.io, token_url={}",
                repo,
                tag,
                token_url
            );
            let token = fetch_token(client, &token_url, &repo, &tag, creds.as_ref()).await?;
            let (manifest_digest, config_digest) = fetch_manifest_digests(
                client,
                "registry-1.docker.io",
                &repo,
                &tag,
                Some(&token),
                creds.as_ref(),
            )
            .await?;
            DigestResolution::Resolved {
                manifest_digest,
                config_digest,
                tag,
            }
        }
        "ghcr.io" => {
            let token_url = format!(
                "https://ghcr.io/token?service=ghcr.io&scope=repository:{}:pull",
                repo
            );
            tracing::info!(
                "check_remote_digest [{}:{}]: ghcr.io, token_url={}",
                repo,
                tag,
                token_url
            );
            let token = fetch_token(client, &token_url, &repo, &tag, creds.as_ref()).await?;
            let (manifest_digest, config_digest) = fetch_manifest_digests(
                client,
                "ghcr.io",
                &repo,
                &tag,
                Some(&token),
                creds.as_ref(),
            )
            .await?;
            DigestResolution::Resolved {
                manifest_digest,
                config_digest,
                tag,
            }
        }
        other => {
            // Unknown registry: try Docker daemon FIRST (has credentials configured).
            if let Some(d) = docker {
                tracing::info!(
                    "check_remote_digest [{}:{}]: registry={} — intentando Docker daemon primero",
                    repo,
                    tag,
                    other
                );
                match d
                    .inspect_registry_image(
                        tag_ref(image_full),
                        registry_auth::to_docker_credentials(creds.as_ref(), &registry_host),
                    )
                    .await
                {
                    Ok(dist) => {
                        if let Some(manifest_digest) = dist.descriptor.digest {
                            tracing::info!(
                                "check_remote_digest [{}:{}]: Docker daemon OK manifest_digest={}",
                                repo,
                                tag,
                                short_digest(&manifest_digest)
                            );
                            // Got manifest digest from daemon. Now get config digest via HTTP.
                            match fetch_manifest_digests(
                                client,
                                other,
                                &repo,
                                &manifest_digest,
                                None,
                                creds.as_ref(),
                            )
                            .await
                            {
                                Ok((_, config_digest)) => {
                                    return Ok(DigestResolution::Resolved {
                                        manifest_digest,
                                        config_digest,
                                        tag,
                                    });
                                }
                                Err(_) => {
                                    // Try with auth flow
                                    match fetch_manifest_with_auth(
                                        client,
                                        other,
                                        &repo,
                                        &manifest_digest,
                                        creds.as_ref(),
                                    )
                                    .await
                                    {
                                        Ok((resp, _)) => {
                                            let body: serde_json::Value =
                                                resp.json().await.map_err(|e| {
                                                    format!("manifest parse failed: {}", e)
                                                })?;
                                            let config_digest = body["config"]["digest"]
                                                .as_str()
                                                .ok_or_else(|| "no config digest".to_string())?
                                                .to_string();
                                            return Ok(DigestResolution::Resolved {
                                                manifest_digest,
                                                config_digest,
                                                tag,
                                            });
                                        }
                                        Err(e) => {
                                            tracing::debug!(
                                                "check_remote_digest [{}:{}]: config digest no disponible tras daemon ({}); usando el manifest digest como fallback",
                                                repo,
                                                tag,
                                                e
                                            );
                                            // Fallback degradado: se usa el manifest digest como config
                                            // (posible falso positivo; el desenlace lo registra
                                            // `classify_digest_outcome` como WARN una sola vez).
                                            return Ok(DigestResolution::Degraded {
                                                manifest_digest,
                                                tag,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        tracing::info!(
                            "check_remote_digest [{}:{}]: Docker daemon falló (seguimos con HTTP): {}",
                            repo,
                            tag,
                            e
                        );
                    }
                }
            }

            // Fallback: HTTP probe + auth flow using fetch_manifest_with_auth
            match fetch_manifest_with_auth(client, other, &repo, &tag, creds.as_ref()).await {
                Ok((resp, manifest_digest)) => {
                    let body: serde_json::Value = resp
                        .json()
                        .await
                        .map_err(|e| format!("manifest parse failed: {}", e))?;

                    if body.get("manifests").is_some()
                        && body
                            .get("mediaType")
                            .and_then(|m| m.as_str())
                            .is_some_and(|m| {
                                m.contains("manifest.list") || m.contains("image.index")
                            })
                    {
                        // Manifest list: resolve platform-specific manifest
                        let manifests = body["manifests"]
                            .as_array()
                            .ok_or_else(|| "no manifests in list".to_string())?;
                        let platform = crate::models::current_platform();
                        let parts: Vec<&str> = platform.split('/').collect();
                        let (os, arch) = if parts.len() == 2 {
                            (parts[0], parts[1])
                        } else {
                            ("linux", "amd64")
                        };
                        let amd64_digest = manifests
                            .iter()
                            .find(|m| {
                                let plat = &m["platform"];
                                plat["architecture"].as_str() == Some(arch)
                                    && plat["os"].as_str() == Some(os)
                            })
                            .or_else(|| {
                                manifests.iter().find(|m| {
                                    let plat = &m["platform"];
                                    plat["architecture"].as_str() == Some("amd64")
                                        && plat["os"].as_str() == Some("linux")
                                })
                            })
                            .or_else(|| manifests.first())
                            .and_then(|m| m["digest"].as_str())
                            .ok_or_else(|| "no suitable platform manifest".to_string())?;

                        let (plat_resp, plat_manifest_digest) = fetch_manifest_with_auth(
                            client,
                            other,
                            &repo,
                            amd64_digest,
                            creds.as_ref(),
                        )
                        .await?;
                        let plat_body: serde_json::Value = plat_resp
                            .json()
                            .await
                            .map_err(|e| format!("platform manifest parse failed: {}", e))?;
                        let config_digest = plat_body["config"]["digest"]
                            .as_str()
                            .ok_or_else(|| "no config digest in platform manifest".to_string())?
                            .to_string();
                        DigestResolution::Resolved {
                            manifest_digest: plat_manifest_digest,
                            config_digest,
                            tag,
                        }
                    } else {
                        let config_digest = body["config"]["digest"]
                            .as_str()
                            .ok_or_else(|| "no config digest".to_string())?
                            .to_string();
                        DigestResolution::Resolved {
                            manifest_digest,
                            config_digest,
                            tag,
                        }
                    }
                }
                Err(e) => {
                    return Err(format!("manifest fetch failed: {}", e));
                }
            }
        }
    };

    Ok(resolution)
}

/// Challenge HTTP (RFC 7235) del registry: realm y service.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Challenge {
    realm: Option<String>,
    service: Option<String>,
}

/// Parsea un par `clave=valor` de un segmento del challenge, aplicándolo a
/// `challenge` si la clave es `realm` o `service`.
///
/// Descarta los esquemas sin par (`Bearer`, `Basic`) y admite tanto valores
/// entrecomillados (`realm="https://..."`) como sin comillas
/// (`Basic realm=Registry`).
fn apply_challenge_param(segment: &str, challenge: &mut Challenge) {
    let segment = segment.trim();
    // Drop a leading auth-scheme token (`Bearer`, `Basic`) when the segment
    // starts with `<scheme> `. The `=` of the first pair always comes after it;
    // a quoted value that happens to contain a space is guarded by the
    // `head.contains('=')` check (its `=` precedes the space).
    let segment = match segment.split_once(' ') {
        Some((head, rest)) if !head.contains('=') => rest.trim_start(),
        _ => segment,
    };
    let Some((key, value)) = segment.split_once('=') else {
        return;
    };
    let key = key.trim();
    let value = value.trim().trim_matches('"').trim();
    // Las claves del challenge no distinguen mayúsculas (RFC 7235) y un valor
    // vacío (`realm=""`) equivale a ausente: no se asigna `Some("")`.
    if value.is_empty() {
        return;
    }
    if key.eq_ignore_ascii_case("realm") {
        challenge.realm = Some(value.to_string());
    } else if key.eq_ignore_ascii_case("service") {
        challenge.service = Some(value.to_string());
    }
}

/// `true` si queda alguna comilla de cierre en `rest`. Se usa para no dejar que
/// una comilla sin cerrar absorba los pares posteriores del challenge.
fn has_closing_quote(rest: &str) -> bool {
    rest.contains('"')
}

/// Parsea el challenge de `Www-Authenticate`.
///
/// Separa por `,` **solo fuera de comillas** (las comas internas de un valor
/// entrecomillado no parten el par); cada segmento se procesa con
/// [`apply_challenge_param`].
fn parse_challenge(header: &str) -> Challenge {
    let mut challenge = Challenge::default();
    let mut in_quotes = false;
    let mut segment_start = 0;

    for (idx, ch) in header.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            // Una comilla sin cerrar no debe tragar los pares siguientes: si no
            // queda ninguna comilla de cierre, el par actual se corta aquí.
            ',' if in_quotes && !has_closing_quote(&header[idx + ch.len_utf8()..]) => {
                in_quotes = false;
                apply_challenge_param(&header[segment_start..idx], &mut challenge);
                segment_start = idx + 1;
            }
            ',' if !in_quotes => {
                apply_challenge_param(&header[segment_start..idx], &mut challenge);
                // Reset explícito al cerrar cada segmento: una comilla abierta
                // en un par no contamina el siguiente.
                in_quotes = false;
                segment_start = idx + 1;
            }
            _ => {}
        }
    }
    apply_challenge_param(&header[segment_start..], &mut challenge);
    challenge
}

/// Construye la URL del endpoint de token.
///
/// Usa el `realm` del challenge cuando existe; si falta, cae a
/// `{base}/token` (host del registry). El `service` sale del challenge o, si
/// falta, del `registry_host`. Añade el `scope` de pull.
fn token_url_for(challenge: &Challenge, base: &str, registry_host: &str, repo: &str) -> String {
    // Deja intactos `A-Za-z0-9-._~:/` y codifica el resto (espacio, `&`, `=`,
    // `+`, `#`, `%`, `?`, comillas, etc.) en `service` y `repo`.
    const QUERY_ENCODE_SET: &AsciiSet = &CONTROLS
        .add(b' ')
        .add(b'"')
        .add(b'#')
        .add(b'<')
        .add(b'>')
        .add(b'?')
        .add(b'`')
        .add(b'{')
        .add(b'}')
        .add(b'%')
        .add(b'&')
        .add(b'=')
        .add(b'+')
        .add(b'\\')
        .add(b'\'')
        .add(b'[')
        .add(b']')
        .add(b'@')
        .add(b'!')
        .add(b'$')
        .add(b'(')
        .add(b')')
        .add(b'*')
        .add(b',')
        .add(b';');

    let realm = challenge
        .realm
        .clone()
        .unwrap_or_else(|| format!("{base}/token"));
    let service = challenge.service.as_deref().unwrap_or(registry_host);
    let service = utf8_percent_encode(service, QUERY_ENCODE_SET);
    let repo = utf8_percent_encode(repo, QUERY_ENCODE_SET);
    format!("{realm}?service={service}&scope=repository:{repo}:pull")
}

/// Maximum number of retries for transient token-endpoint failures (Issue #225).
///
/// Kept at 3 so the backoff budget (2 + 4 + 8 = 14s) fits inside
/// [`DIGEST_TIMEOUT`] (30s). A larger budget would make the later retries
/// dead code and surface persistent 429s as a misleading "timeout".
const TOKEN_MAX_RETRIES: u32 = 3;

/// Exponential backoff (2, 4, 8s for the 3 retries) with small jitter for
/// token retries. Fits within [`DIGEST_TIMEOUT`].
fn token_retry_delay(attempt: u32) -> Duration {
    let base_ms = 2_000u64 << attempt.min(5);
    let jitter_ms = {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| u64::from(d.subsec_nanos()) % 500)
            .unwrap_or(0)
    };
    Duration::from_millis(base_ms + jitter_ms)
}

/// Obtiene un token Bearer del registry para el scope `repository:{repo}:pull`.
/// Comprueba el status HTTP antes de parsear el JSON y devuelve un preview
/// del body (truncado a 300 caracteres) en el mensaje de error.
async fn fetch_token(
    client: &reqwest::Client,
    token_url: &str,
    repo: &str,
    tag: &str,
    creds: Option<&RegistryCredentials>,
) -> Result<String, String> {
    tracing::debug!(
        "fetch_token [{}:{}]: obteniendo token desde {}",
        repo,
        tag,
        token_url
    );
    // Check cache first — tokens are valid for 5 minutes. The username is part
    // of the key so different users never reuse each other's token.
    let cache_username = creds.map(|c| c.username.as_str()).unwrap_or("");
    let cache_key = format!("{}:{}:{}", token_url, repo, cache_username);
    {
        let cache = token_cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = cache.get(&cache_key) {
            if cached.fetched_at.elapsed() < std::time::Duration::from_secs(300) {
                tracing::debug!("fetch_token [{}:{}]: usando token cacheado", repo, tag);
                return Ok(cached.token.clone());
            }
        }
    }
    // Retry transient failures (send errors and HTTP 429) with exponential
    // backoff + jitter (Issue #225). Non-429 HTTP errors fail fast.
    let mut attempt: u32 = 0;
    let token_resp = loop {
        let mut req = client.get(token_url);
        if let Some(c) = creds {
            req = req.basic_auth(c.username.as_str(), Some(c.password.as_str()));
        }
        match req.send().await {
            Ok(resp) if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS => {
                if attempt >= TOKEN_MAX_RETRIES {
                    let status = resp.status();
                    let preview: String = resp
                        .text()
                        .await
                        .unwrap_or_default()
                        .chars()
                        .take(300)
                        .collect();
                    let msg = format!(
                        "token status: {} preview: {} (tras {} reintentos)",
                        status, preview, attempt
                    );
                    tracing::warn!("fetch_token [{}:{}]: {}", repo, tag, msg);
                    return Err(msg);
                }
                let delay = token_retry_delay(attempt);
                tracing::warn!(
                    "fetch_token [{}:{}]: HTTP 429, reintentando en {:?} (intento {}/{})",
                    repo,
                    tag,
                    delay,
                    attempt + 1,
                    TOKEN_MAX_RETRIES
                );
                tokio::time::sleep(delay).await;
                attempt += 1;
            }
            Ok(resp) => break resp,
            Err(e) => {
                if attempt >= TOKEN_MAX_RETRIES {
                    tracing::warn!(
                        "fetch_token [{}:{}]: token request failed tras {} reintentos: {}",
                        repo,
                        tag,
                        attempt,
                        e
                    );
                    return Err(format!("token request failed: {}", e));
                }
                let delay = token_retry_delay(attempt);
                tracing::warn!(
                    "fetch_token [{}:{}]: token request failed ({}), reintentando en {:?} (intento {}/{})",
                    repo,
                    tag,
                    e,
                    delay,
                    attempt + 1,
                    TOKEN_MAX_RETRIES
                );
                tokio::time::sleep(delay).await;
                attempt += 1;
            }
        }
    };
    if !token_resp.status().is_success() {
        let status = token_resp.status();
        let preview: String = token_resp
            .text()
            .await
            .unwrap_or_default()
            .chars()
            .take(300)
            .collect();
        let msg = match creds {
            // Never echo the password: only the username is surfaced, and the
            // wording avoids the literal "token" so a password that happens to
            // be that word cannot leak into the message.
            Some(c) => format!(
                "credenciales rechazadas por el registry (status {}, usuario '{}'): \
                 comprobar las credenciales; preview: {}",
                status, c.username, preview
            ),
            None if status == reqwest::StatusCode::UNAUTHORIZED
                || status == reqwest::StatusCode::FORBIDDEN =>
            {
                format!(
                    "token status: {} preview: {} — no hay credenciales para este registry; \
                     configura una de: DOCKER_CONFIG, $HOME/.docker/config.json, \
                     /root/.docker/config.json, /run/secrets/alloy-registry-auth",
                    status, preview
                )
            }
            None => format!("token status: {} preview: {}", status, preview),
        };
        tracing::warn!("fetch_token [{}:{}]: {}", repo, tag, msg);
        return Err(msg);
    }
    let token_body: serde_json::Value = token_resp
        .json()
        .await
        .map_err(|e| format!("token parse failed: {}", e))?;
    let token = token_body["token"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "no token".to_string())?;
    // Store in cache
    {
        let mut cache = token_cache().lock().unwrap_or_else(|e| e.into_inner());
        cache.insert(
            cache_key,
            CachedToken {
                token: token.clone(),
                fetched_at: Instant::now(),
            },
        );
    }
    Ok(token)
}

/// Fetch manifest and config digests from a registry.
///
/// Returns `(manifest_digest, config_digest)` where:
/// - `manifest_digest` comes from the `Docker-Content-Digest` response header
/// - `config_digest` comes from `body["config"]["digest"]`
///
/// For manifest lists (multi-arch): resolves the platform-specific manifest
/// and extracts BOTH digests from the platform manifest response.
fn extract_manifest_digest(resp: &reqwest::Response) -> Option<String> {
    resp.headers()
        .get("docker-content-digest")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
}

/// Fetch both manifest digest and config digest from a registry.
///
/// Returns `(manifest_digest, config_digest)`.
/// Includes retries with exponential backoff on HTTP 429 (rate limit).
async fn fetch_manifest_digests(
    client: &reqwest::Client,
    registry_host: &str,
    repo: &str,
    reference: &str,
    token: Option<&str>,
    creds: Option<&RegistryCredentials>,
) -> Result<(String, String), String> {
    let base = endpoint_base(registry_host);
    let manifest_url = format!("{}/v2/{}/manifests/{}", base, repo, reference);
    tracing::debug!(
        "fetch_manifest_digests [{}:{}]: consultando manifiesto en {}",
        repo,
        reference,
        manifest_url
    );

    // Fetch manifest with retry on 429 (rate limit)
    let (manifest_resp, chain_token) = {
        let mut last_resp = fetch_manifest(client, &manifest_url, token).await?;
        let mut status = last_resp.status();
        let mut chain_token: Option<String> = None;

        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            // Token (if any) was not enough: run the shared auth chain.
            let (resp, tok) =
                authenticated_manifest(client, registry_host, repo, reference, creds).await?;
            last_resp = resp;
            chain_token = tok;
            status = last_resp.status();
        } else if status == 429 {
            for attempt in 1..=2 {
                let delay_secs = 2u64 * attempt;
                tracing::warn!(
                    "fetch_manifest_digests [{}:{}]: HTTP 429, reintentando en {}s (intento {}/2)",
                    repo,
                    reference,
                    delay_secs,
                    attempt
                );
                tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                last_resp = fetch_manifest(client, &manifest_url, token).await?;
                status = last_resp.status();
                if status != 429 {
                    break;
                }
            }
        }

        if !status.is_success() {
            tracing::warn!(
                "fetch_manifest_digests [{}:{}]: manifest HTTP {}",
                repo,
                reference,
                status
            );
            return Err(format!("manifest status: {}", status));
        }

        (last_resp, chain_token)
    };

    let manifest_digest = extract_manifest_digest(&manifest_resp)
        .ok_or_else(|| "no docker-content-digest header".to_string())?;

    let content_type = manifest_resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    tracing::debug!(
        "fetch_manifest_digests [{}:{}]: content-type={} docker-content-digest={}",
        repo,
        reference,
        content_type,
        &manifest_digest
    );

    let config_digest = if content_type.contains("manifest.list")
        || content_type.contains("image.index")
    {
        tracing::debug!(
            "fetch_manifest_digests [{}:{}]: manifest list detectado, buscando plataforma amd64/linux",
            repo,
            reference
        );
        let body: serde_json::Value = manifest_resp
            .json()
            .await
            .map_err(|e| format!("manifest list parse failed: {}", e))?;
        let manifests = body["manifests"]
            .as_array()
            .ok_or_else(|| "no manifests in list".to_string())?;
        // Use current platform from the system, falling back to amd64/linux
        let platform = crate::models::current_platform();
        let parts: Vec<&str> = platform.split('/').collect();
        let (os, arch) = if parts.len() == 2 {
            (parts[0], parts[1])
        } else {
            ("linux", "amd64")
        };
        let amd64_digest = manifests
            .iter()
            .find(|m| {
                let plat = &m["platform"];
                plat["architecture"].as_str() == Some(arch) && plat["os"].as_str() == Some(os)
            })
            .or_else(|| {
                // Fallback: any amd64/linux if current platform not found
                manifests.iter().find(|m| {
                    let plat = &m["platform"];
                    plat["architecture"].as_str() == Some("amd64")
                        && plat["os"].as_str() == Some("linux")
                })
            })
            .or_else(|| manifests.first())
            .and_then(|m| m["digest"].as_str())
            .ok_or_else(|| "no suitable platform manifest".to_string())?;

        let plat_url = format!("{}/v2/{}/manifests/{}", base, repo, amd64_digest);
        tracing::debug!(
            "fetch_manifest_digests [{}:{}]: consultando manifiesto de plataforma en {}",
            repo,
            reference,
            plat_url
        );
        // Reuse the token obtained by the auth chain; if the probe was already
        // authenticated (no challenge), re-run the chain for the sub-manifest.
        let plat_resp = match chain_token.as_deref() {
            Some(tok) => {
                let resp = fetch_manifest(client, &plat_url, Some(tok)).await?;
                if !resp.status().is_success() {
                    return Err(format!("platform manifest status: {}", resp.status()));
                }
                resp
            }
            None => {
                let (resp, _) =
                    authenticated_manifest(client, registry_host, repo, amd64_digest, creds)
                        .await?;
                resp
            }
        };
        let plat_body: serde_json::Value = plat_resp
            .json()
            .await
            .map_err(|e| format!("platform manifest parse failed: {}", e))?;
        plat_body["config"]["digest"]
            .as_str()
            .ok_or_else(|| "no config digest in platform manifest".to_string())?
            .to_string()
    } else {
        let body: serde_json::Value = manifest_resp
            .json()
            .await
            .map_err(|e| format!("manifest parse failed: {}", e))?;
        body["config"]["digest"]
            .as_str()
            .ok_or_else(|| "no config digest".to_string())?
            .to_string()
    };

    Ok((manifest_digest, config_digest))
}

/// Returns the base URL for a registry host.
///
/// In production a registry host never carries a scheme, so `https://` is
/// always assumed. Tests inject an explicit `http://<addr>` (local axum mock),
/// which is honoured only under `#[cfg(test)]` and used verbatim with any
/// trailing slash trimmed.
fn endpoint_base(host: &str) -> String {
    #[cfg(test)]
    {
        if host.contains("://") {
            return host.trim_end_matches('/').to_string();
        }
    }
    format!("https://{}", host)
}

/// Single authentication chain reused by every manifest entry point:
/// probe → 401/403 → parse challenge → fetch token (with creds) → retry Bearer.
///
/// Returns the successful manifest response together with the token actually
/// used (`None` when the probe already succeeded with 200 and no challenge, so
/// a follow-up sub-manifest request can reuse the same token).
async fn authenticated_manifest(
    client: &reqwest::Client,
    registry_host: &str,
    repo: &str,
    reference: &str,
    creds: Option<&RegistryCredentials>,
) -> Result<(reqwest::Response, Option<String>), String> {
    let base = endpoint_base(registry_host);
    let probe_url = format!("{}/v2/{}/manifests/{}", base, repo, reference);
    tracing::debug!(
        "authenticated_manifest [{}:{}]: registry={} probe_url={}",
        repo,
        reference,
        registry_host,
        probe_url
    );

    let probe = fetch_manifest(client, &probe_url, None).await?;
    let status = probe.status();

    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        // Parse Www-Authenticate to find the real token endpoint.
        let auth_header = probe
            .headers()
            .get("www-authenticate")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        tracing::warn!(
            "authenticated_manifest [{}:{}]: registry={} requiere auth, Www-Authenticate={:?}",
            repo,
            reference,
            registry_host,
            auth_header
        );

        let challenge = parse_challenge(auth_header);
        let token_url = token_url_for(&challenge, &base, registry_host, repo);
        tracing::info!(
            "authenticated_manifest [{}:{}]: realm={:?} service={:?} token_url={}",
            repo,
            reference,
            challenge.realm,
            challenge.service,
            token_url
        );
        let token = fetch_token(client, &token_url, repo, reference, creds).await?;

        // Retry with the bearer token.
        let auth_resp = fetch_manifest(client, &probe_url, Some(&token)).await?;
        if !auth_resp.status().is_success() {
            return Err(format!(
                "manifest status after auth: {}",
                auth_resp.status()
            ));
        }
        Ok((auth_resp, Some(token)))
    } else if status.is_success() {
        Ok((probe, None))
    } else {
        Err(format!("manifest status: {}", status))
    }
}

/// Fetch manifest response from registry, handling auth if needed.
///
/// 1. Probes `GET /v2/{repo}/manifests/{reference}` without auth
/// 2. If 401/403: parses `Www-Authenticate`, extracts realm, fetches token, retries with token
/// 3. If success: returns `(response, manifest_digest_from_header)`
async fn fetch_manifest_with_auth(
    client: &reqwest::Client,
    registry_host: &str,
    repo: &str,
    reference: &str,
    creds: Option<&RegistryCredentials>,
) -> Result<(reqwest::Response, String), String> {
    let auth_used = creds.is_some();
    let (resp, _) = authenticated_manifest(client, registry_host, repo, reference, creds).await?;
    let manifest_digest = extract_manifest_digest(&resp).ok_or_else(|| {
        if auth_used {
            "no docker-content-digest header after auth".to_string()
        } else {
            "no docker-content-digest header".to_string()
        }
    })?;
    Ok((resp, manifest_digest))
}

/// Realiza la petición GET al manifiesto con los Accept headers adecuados,
/// añadiendo `Authorization: Bearer <token>` solo si se proporciona token.
async fn fetch_manifest(
    client: &reqwest::Client,
    url: &str,
    token: Option<&str>,
) -> Result<reqwest::Response, String> {
    let mut req = client.get(url);
    if let Some(tok) = token {
        req = req.header("Authorization", format!("Bearer {}", tok));
    }
    req.header(
        "Accept",
        "application/vnd.docker.distribution.manifest.v2+json",
    )
    .header(
        "Accept",
        "application/vnd.docker.distribution.manifest.list.v2+json",
    )
    .header("Accept", "application/vnd.oci.image.manifest.v1+json")
    .header("Accept", "application/vnd.oci.image.index.v1+json")
    .send()
    .await
    .map_err(|e| format!("manifest request failed: {}", e))
}

/// Extrae los primeros 12 caracteres del digest después de ':'.
pub fn short_digest(digest: &str) -> String {
    digest
        .split(':')
        .next_back()
        .unwrap_or("")
        .chars()
        .take(12)
        .collect::<String>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_image_with_tag() {
        let parsed = parse_image_ref("nginx:latest");
        assert_eq!(parsed.registry, "docker.io");
        assert_eq!(parsed.repo, "library/nginx");
        assert_eq!(parsed.tag, "latest");
        assert!(parsed.digest.is_none());
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_with_version_tag() {
        let parsed = parse_image_ref("library/postgres:15-alpine");
        assert_eq!(parsed.registry, "docker.io");
        assert_eq!(parsed.repo, "library/postgres");
        assert_eq!(parsed.tag, "15-alpine");
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_with_digest() {
        let parsed = parse_image_ref(
            "nginx@sha256:abc123def456abc123def456abc123def456abc123def456abc123def456abc1",
        );
        assert_eq!(parsed.registry, "docker.io");
        assert_eq!(parsed.repo, "library/nginx");
        // No tag in the reference → defaults to `latest`, never the literal "digest".
        assert_eq!(parsed.tag, "latest");
        assert_eq!(
            parsed.digest.as_deref(),
            Some("sha256:abc123def456abc123def456abc123def456abc123def456abc123def456abc1")
        );
        assert!(!parsed.digest_only);
    }

    // ── Pinneado por Alloy: `repo:tag@sha256:...` ─────────────

    #[test]
    fn test_parse_image_tag_and_digest_preserves_tag() {
        let parsed = parse_image_ref(
            "gitea/gitea:1.27.3@sha256:87a6abc123def456abc123def456abc123def456abc123def456abc123def456ab",
        );
        assert_eq!(parsed.registry, "docker.io");
        assert_eq!(parsed.repo, "gitea/gitea");
        assert_eq!(parsed.tag, "1.27.3");
        assert_eq!(
            parsed.digest.as_deref(),
            Some("sha256:87a6abc123def456abc123def456abc123def456abc123def456abc123def456ab")
        );
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_registry_with_port() {
        let parsed = parse_image_ref("registry.example.com:5000/myimage:v2");
        assert_eq!(parsed.registry, "registry.example.com:5000");
        assert_eq!(parsed.repo, "myimage");
        assert_eq!(parsed.tag, "v2");
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_registry_with_port_and_digest() {
        let parsed = parse_image_ref(
            "registry.example.com:5000/myimage:v2@sha256:abc123def456abc123def456abc123def456abc123def456abc123def456abc1",
        );
        assert_eq!(parsed.registry, "registry.example.com:5000");
        assert_eq!(parsed.repo, "myimage");
        assert_eq!(parsed.tag, "v2");
        assert_eq!(
            parsed.digest.as_deref(),
            Some("sha256:abc123def456abc123def456abc123def456abc123def456abc123def456abc1")
        );
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_without_tag_defaults_latest() {
        let parsed = parse_image_ref("alpine");
        assert_eq!(parsed.registry, "docker.io");
        assert_eq!(parsed.repo, "library/alpine");
        assert_eq!(parsed.tag, "latest");
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_registry_path_with_tag() {
        let parsed = parse_image_ref("docker.io/library/redis:7.2");
        assert_eq!(parsed.registry, "docker.io");
        assert_eq!(parsed.repo, "library/redis");
        assert_eq!(parsed.tag, "7.2");
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_registry_path_with_digest() {
        let parsed = parse_image_ref(
            "docker.io/library/redis@sha256:fedcba0987654321fedcba0987654321fedcba0987654321fedcba0987654321",
        );
        assert_eq!(parsed.registry, "docker.io");
        assert_eq!(parsed.repo, "library/redis");
        assert_eq!(parsed.tag, "latest");
        assert_eq!(
            parsed.digest.as_deref(),
            Some("sha256:fedcba0987654321fedcba0987654321fedcba0987654321fedcba0987654321")
        );
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_empty() {
        let parsed = parse_image_ref("");
        assert!(parsed.digest_only);
        assert_eq!(parsed.registry, "");
        assert_eq!(parsed.repo, "");
        assert_eq!(parsed.tag, "");
    }

    // ── Nuevos casos del refactor registry-aware ─────────────

    #[test]
    fn test_parse_image_ghcr() {
        let parsed = parse_image_ref("ghcr.io/owner/repo:tag");
        assert_eq!(parsed.registry, "ghcr.io");
        assert_eq!(parsed.repo, "owner/repo");
        assert_eq!(parsed.tag, "tag");
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_sha256_digest_only() {
        let parsed = parse_image_ref(
            "sha256:abc123def456abc123def456abc123def456abc123def456abc123def456abc1",
        );
        assert!(parsed.digest_only);
        assert!(parsed.digest.is_none());
        assert_eq!(parsed.registry, "");
        assert_eq!(parsed.repo, "");
        assert_eq!(parsed.tag, "");
    }

    #[test]
    fn test_parse_image_postgres_17_alpine() {
        let parsed = parse_image_ref("postgres:17-alpine");
        assert_eq!(parsed.registry, "docker.io");
        assert_eq!(parsed.repo, "library/postgres");
        assert_eq!(parsed.tag, "17-alpine");
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_forgejo() {
        let parsed = parse_image_ref("forgejo.ellis.link/owner/repo:tag");
        assert_eq!(parsed.registry, "forgejo.ellis.link");
        assert_eq!(parsed.repo, "owner/repo");
        assert_eq!(parsed.tag, "tag");
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_docker_io_explicit() {
        let parsed = parse_image_ref("docker.io/atareao/alloy:latest");
        assert_eq!(parsed.registry, "docker.io");
        assert_eq!(parsed.repo, "atareao/alloy");
        assert_eq!(parsed.tag, "latest");
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_library_nginx_no_duplicate() {
        // Docker Hub con repo de un solo nombre → prefijo library/ una sola vez
        let parsed = parse_image_ref("library/nginx:latest");
        assert_eq!(parsed.registry, "docker.io");
        assert_eq!(parsed.repo, "library/nginx");
        assert_eq!(parsed.tag, "latest");
        assert!(!parsed.digest_only);
    }

    #[test]
    fn test_parse_image_alpine_tag_no_digest() {
        let parsed = parse_image_ref("nginx:alpine");
        assert_eq!(parsed.tag, "alpine");
        assert!(parsed.digest.is_none());
        assert!(!parsed.digest_only);
    }

    // ── tag_ref: referencia sin el sufijo @digest ─────────────

    #[test]
    fn test_tag_ref_strips_digest() {
        assert_eq!(
            tag_ref("gitea/gitea:1.27.3@sha256:87a6deadbeef"),
            "gitea/gitea:1.27.3"
        );
    }

    #[test]
    fn test_tag_ref_without_digest_unchanged() {
        assert_eq!(tag_ref("repo:tag"), "repo:tag");
        assert_eq!(tag_ref("nginx:alpine"), "nginx:alpine");
    }

    #[test]
    fn test_tag_ref_no_tag_no_digest() {
        assert_eq!(tag_ref("nginx"), "nginx");
    }

    #[test]
    fn test_tag_ref_bare_digest_unchanged() {
        assert_eq!(tag_ref("sha256:abc123"), "sha256:abc123");
    }

    #[test]
    fn test_short_digest_full() {
        let short =
            short_digest("sha256:abc123def456abc123def456abc123def456abc123def456abc123def456abc1");
        assert_eq!(short.len(), 12);
        assert_eq!(short, "abc123def456");
    }

    #[test]
    fn test_short_digest_no_colon() {
        let short = short_digest("plainstring");
        assert_eq!(short, "plainstring");
    }

    #[test]
    fn test_short_digest_exactly_12() {
        let short = short_digest("sha256:abcdef123456");
        assert_eq!(short, "abcdef123456");
    }

    #[test]
    fn test_short_digest_less_than_12() {
        let short = short_digest("sha256:abc");
        assert_eq!(short, "abc");
    }

    #[test]
    fn test_short_digest_empty() {
        let short = short_digest("");
        assert_eq!(short, "");
    }

    #[test]
    fn test_short_digest_different() {
        let local =
            short_digest("sha256:abc123def456abc123def456abc123def456abc123def456abc123def456abc1");
        let remote =
            short_digest("sha256:xyz789ghi012xyz789ghi012xyz789ghi012xyz789ghi012xyz789ghi012xyz7");
        assert_ne!(local, remote);
    }

    #[test]
    fn test_short_digest_same() {
        let d1 =
            short_digest("sha256:abc123def456abc123def456abc123def456abc123def456abc123def456abc1");
        let d2 =
            short_digest("sha256:abc123def456abc123def456abc123def456abc123def456abc123def456abc1");
        assert_eq!(d1, d2);
    }

    // ── Desenlace del check de digest (update-check-robustness) ──

    #[test]
    fn test_classify_digest_outcome_http_ok_is_info() {
        let outcome = Ok(DigestResolution::Resolved {
            manifest_digest: "sha256:aaaaaaaaaaaabbbb".into(),
            config_digest: "sha256:ccccccccccccdddd".into(),
            tag: "latest".into(),
        });
        let (level, msg) =
            classify_digest_outcome("nginx:latest", "library/nginx", "latest", &outcome);
        assert_eq!(level, DigestLogLevel::Info);
        assert!(msg.contains("OK"), "msg={msg}");
        assert!(msg.contains("manifest_digest="), "msg={msg}");
        assert!(msg.contains("config_digest="), "msg={msg}");
        assert!(msg.contains("library/nginx:latest"), "msg={msg}");
    }

    #[test]
    fn test_classify_digest_outcome_daemon_ok_is_info() {
        // El camino del daemon también resuelve a `Resolved`, por lo que
        // debe registrarse como INFO y no saltarse por un return temprano.
        let outcome = Ok(DigestResolution::Resolved {
            manifest_digest: "sha256:dddd".into(),
            config_digest: "sha256:eeee".into(),
            tag: "1.0".into(),
        });
        let (level, msg) =
            classify_digest_outcome("forgejo.ellis.link/a/b:1.0", "a/b", "1.0", &outcome);
        assert_eq!(level, DigestLogLevel::Info);
        assert!(msg.contains("OK"), "msg={msg}");
    }

    #[test]
    fn test_classify_digest_outcome_degraded_is_warn() {
        let outcome = Ok(DigestResolution::Degraded {
            manifest_digest: "sha256:ffff".into(),
            tag: "latest".into(),
        });
        let (level, msg) =
            classify_digest_outcome("forgejo.ellis.link/a/b:latest", "a/b", "latest", &outcome);
        assert_eq!(level, DigestLogLevel::Warn);
        assert!(msg.contains("DEGRADED"), "msg={msg}");
        assert!(msg.to_lowercase().contains("falso positivo"), "msg={msg}");
    }

    #[test]
    fn test_classify_digest_outcome_failure_is_error() {
        let outcome: Result<DigestResolution, String> =
            Err("manifest status: 403 Forbidden".into());
        let (level, msg) =
            classify_digest_outcome("forgejo.ellis.link/a/b:latest", "a/b", "latest", &outcome);
        assert_eq!(level, DigestLogLevel::Error);
        assert!(msg.contains("FAILED"), "msg={msg}");
        assert!(msg.contains("403"), "msg={msg}");
    }

    #[test]
    fn test_classify_digest_outcome_degraded_returns_equal_digests() {
        // El resultado degradado que se devuelve al caller iguala config y
        // manifest digest (posible falso positivo), documentado por el WARN.
        let outcome = Ok(DigestResolution::Degraded {
            manifest_digest: "sha256:abcd".into(),
            tag: "latest".into(),
        });
        let (level, _) =
            classify_digest_outcome("some.registry/x/y:latest", "x/y", "latest", &outcome);
        assert_eq!(level, DigestLogLevel::Warn);
        // El mapeo a la tupla pública se cubre en el helper de resolución;
        // aquí comprobamos que el enum degradado transporta el manifest.
        match outcome {
            Ok(DigestResolution::Degraded {
                manifest_digest, ..
            }) => {
                assert_eq!(manifest_digest, "sha256:abcd")
            }
            _ => panic!("expected degraded"),
        }
    }

    // ── Issue #225 (RED): semáforo, reintentos y timeout global ──────────
    //
    // Estas pruebas describen el comportamiento esperado tras el fix de
    // Issue #225 (`check` se cuelga en "0 / 0 — 🔍 Verificando..."). Con el
    // código actual DEBEN fallar (fase RED del ciclo TDD).
    //
    // Las pruebas que manipulan el semáforo global (`digest_semaphore`) se
    // serializan con este candado para que no interfieran entre sí cuando
    // `cargo test` las ejecuta en paralelo.

    /// Candado que serializa las pruebas que ocupan/observan el semáforo
    /// global de digests. Sin él, dos pruebas podrían agotar los permisos a la
    /// vez y bloquearse mutuamente.
    fn sem_test_lock() -> &'static tokio::sync::Mutex<()> {
        static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
    }

    /// S3: el semáforo de digests debe dimensionarse con
    /// [`DIGEST_SEMAPHORE_LIMIT`] y permitir al menos 8 peticiones concurrentes
    /// (antes 4), de modo que los triggers solapados (batch + chequeo manual +
    /// scheduler) no agoten el deadline.
    ///
    /// Verifica que todos los permisos están disponibles en reposo y que el
    /// límite configurado cumple el mínimo de 8. No hace falta adquirirlos en
    /// bucle: `Semaphore::new(DIGEST_SEMAPHORE_LIMIT)` ya fija el total.
    #[tokio::test]
    async fn test_digest_semaphore_limit_matches_constant() {
        let _guard = sem_test_lock().lock().await;
        let sem = digest_semaphore();

        assert_eq!(
            sem.available_permits(),
            DIGEST_SEMAPHORE_LIMIT,
            "en reposo todos los permisos del semáforo deben estar disponibles"
        );
    }

    /// S4: `fetch_token` debe reintentar con backoff exponencial + jitter
    /// ante HTTP 429 y acabar devolviendo el token.
    #[tokio::test]
    async fn test_fetch_token_retry_on_429() {
        use axum::{http::StatusCode, routing::get, Router};
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        // Mock: dos respuestas 429 seguidas y luego 200 con un token.
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_handler = hits.clone();
        let app = Router::new().route(
            "/token",
            get(move || {
                let hits = hits_handler.clone();
                async move {
                    let n = hits.fetch_add(1, Ordering::SeqCst);
                    if n < 2 {
                        (StatusCode::TOO_MANY_REQUESTS, "rate limited")
                    } else {
                        (StatusCode::OK, r#"{"token":"retried-token"}"#)
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock token server");
        let addr = listener.local_addr().expect("mock server addr");
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let token_url = format!(
            "http://{}/token?service=test&scope=repository:test:pull",
            addr
        );
        // Clave de caché única (el puerto aleatorio ya basta, pero el repo
        // lo hace explícito) para no chocar con tokens cacheados.
        let repo = format!("issue225-retry-{}", std::process::id());

        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(90),
            fetch_token(&client, &token_url, &repo, "latest", None),
        )
        .await;

        server.abort();

        let token = outcome
            .expect("fetch_token superó 90s sin reintentar (¿backoff demasiado largo?)")
            .expect("fetch_token debe reintentar ante 429 y acabar obteniendo el token");
        assert_eq!(token, "retried-token");
        assert!(
            hits.load(Ordering::SeqCst) >= 3,
            "debe haber reintentado al menos dos veces (429, 429, 200)"
        );
    }

    /// S5: `check_remote_digest_impl` debe abortar con `Err("timeout 30s
    /// exceeded")` cuando la resolución remota se queda colgada, en lugar de
    /// bloquearse indefinidamente.
    ///
    /// Simulamos un registry colgado ocupando todos los permisos del
    /// semáforo: `resolve_remote_digest` se queda esperando en `acquire()`.
    /// Sin el timeout global (código actual) la llamada nunca retorna.
    ///
    /// `start_paused` deja que Tokio auto-avance el reloj mientras el futuro
    /// está bloqueado en `acquire()` (sin I/O real), así el test termina en
    /// milisegundos en lugar de esperar 30s de wall-clock.
    #[tokio::test(start_paused = true)]
    async fn test_check_remote_digest_timeout_handled() {
        let _guard = sem_test_lock().lock().await;
        let sem = digest_semaphore();

        // Ocupa todos los permisos para forzar el bloqueo en `acquire()`.
        let available = sem.available_permits();
        let mut held = Vec::with_capacity(available);
        for _ in 0..available {
            held.push(sem.acquire().await.expect("permiso de semáforo"));
        }

        let outcome = tokio::time::timeout(
            DIGEST_TIMEOUT + Duration::from_secs(5),
            check_remote_digest_impl("nginx:latest", None),
        )
        .await;

        drop(held);

        match outcome {
            Ok(Err(e)) => assert!(
                e.contains(DIGEST_TIMEOUT_MSG),
                "se esperaba Err(\"{DIGEST_TIMEOUT_MSG}\"), se obtuvo Err({e})"
            ),
            Ok(Ok(_)) => {
                panic!("se esperaba timeout, pero check_remote_digest_impl completó la resolución")
            }
            Err(_) => panic!(
                "check_remote_digest_impl superó el deadline de prueba: falta el timeout global \
                 ({DIGEST_TIMEOUT:?}) que cubra `acquire()` (S5)"
            ),
        }
    }

    /// S5 (wrapper): igual que el anterior pero ejercitando la función
    /// pública `check_remote_digest_with_docker`, que debe propagar el mismo
    /// `Err(DIGEST_TIMEOUT_MSG)`.
    #[tokio::test(start_paused = true)]
    async fn test_check_remote_digest_global_timeout() {
        let _guard = sem_test_lock().lock().await;
        let sem = digest_semaphore();

        // Ocupa todos los permisos para forzar el bloqueo en `acquire()`.
        let available = sem.available_permits();
        let mut held = Vec::with_capacity(available);
        for _ in 0..available {
            held.push(sem.acquire().await.expect("permiso de semáforo"));
        }

        // Cliente Docker *lazy*: para una imagen de docker.io no se contacta
        // el daemon (se ignora), así que apuntar a un endpoint inalcanzable
        // es suficiente y no afecta a la prueba.
        let docker =
            Docker::connect_with_http("http://127.0.0.1:1", 120, bollard::API_DEFAULT_VERSION)
                .expect("cliente Docker lazy para tests");

        let outcome = tokio::time::timeout(
            DIGEST_TIMEOUT + Duration::from_secs(5),
            check_remote_digest_with_docker("nginx:latest", &docker),
        )
        .await;

        drop(held);

        match outcome {
            Ok(Err(e)) => assert!(
                e.contains(DIGEST_TIMEOUT_MSG),
                "se esperaba Err(\"{DIGEST_TIMEOUT_MSG}\"), se obtuvo Err({e})"
            ),
            Ok(Ok(_)) => panic!(
                "se esperaba timeout, pero check_remote_digest_with_docker completó la resolución"
            ),
            Err(_) => panic!(
                "check_remote_digest_with_docker superó el deadline de prueba: falta el timeout \
                 global ({DIGEST_TIMEOUT:?}) que cubra `acquire()` (S5)"
            ),
        }
    }

    // ── registry-auth-digest: token exchange autenticado ─────────────

    fn test_creds(username: &str, password: &str) -> RegistryCredentials {
        RegistryCredentials {
            username: username.to_string(),
            password: password.to_string(),
        }
    }

    /// 10. Con credenciales, `fetch_token` envía `Authorization: Basic ...`.
    #[tokio::test]
    async fn test_fetch_token_sends_basic_auth() {
        use axum::{
            http::{header, HeaderMap, StatusCode},
            routing::get,
            Router,
        };
        use std::sync::{Arc, Mutex};

        let seen: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let seen_handler = seen.clone();
        let app = Router::new().route(
            "/token",
            get(move |headers: HeaderMap| {
                let seen = seen_handler.clone();
                async move {
                    let auth = headers
                        .get(header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.to_string());
                    let ok = auth.as_deref().is_some_and(|a| a.starts_with("Basic "));
                    *seen.lock().unwrap_or_else(|e| e.into_inner()) = auth;
                    if ok {
                        (StatusCode::OK, r#"{"token":"basic-token"}"#)
                    } else {
                        (StatusCode::UNAUTHORIZED, r#"{"errors":[]}"#)
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock token server");
        let addr = listener.local_addr().expect("mock server addr");
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let token_url = format!(
            "http://{}/token?service=test&scope=repository:test:pull",
            addr
        );
        let repo = format!("red-basic-auth-{}", std::process::id());
        let creds = test_creds("user", "token");

        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            fetch_token(&client, &token_url, &repo, "latest", Some(&creds)),
        )
        .await;

        server.abort();

        let token = outcome
            .expect("fetch_token debe completar dentro de 30s")
            .expect("fetch_token debe aceptar credenciales y obtener el token");
        assert_eq!(token, "basic-token");

        let seen = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert!(
            seen.as_deref().is_some_and(|a| a.starts_with("Basic ")),
            "la petición de token debe incluir Authorization: Basic ... (visto: {seen:?})"
        );
    }

    /// 11. Sin credenciales, la ruta anónima no envía `Authorization`.
    #[tokio::test]
    async fn test_fetch_token_anonymous_sends_no_authorization() {
        use axum::{
            http::{header, HeaderMap, StatusCode},
            routing::get,
            Router,
        };
        use std::sync::{Arc, Mutex};

        let seen: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let seen_handler = seen.clone();
        let app = Router::new().route(
            "/token",
            get(move |headers: HeaderMap| {
                let seen = seen_handler.clone();
                async move {
                    let auth = headers
                        .get(header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.to_string());
                    let anon = auth.is_none();
                    *seen.lock().unwrap_or_else(|e| e.into_inner()) = auth;
                    if anon {
                        (StatusCode::OK, r#"{"token":"anon-token"}"#)
                    } else {
                        (StatusCode::BAD_REQUEST, r#"{"errors":[]}"#)
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock token server");
        let addr = listener.local_addr().expect("mock server addr");
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let token_url = format!(
            "http://{}/token?service=test&scope=repository:test:pull",
            addr
        );
        let repo = format!("red-anon-{}", std::process::id());

        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            fetch_token(&client, &token_url, &repo, "latest", None),
        )
        .await;

        server.abort();

        let token = outcome
            .expect("fetch_token debe completar dentro de 30s")
            .expect("la ruta anónima debe obtener el token");
        assert_eq!(token, "anon-token");

        let seen = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert!(
            seen.is_none(),
            "la ruta anónima no debe enviar Authorization (visto: {seen:?})"
        );
    }

    /// 12. Con credenciales y 401, el error es accionable y no filtra el password.
    #[tokio::test]
    async fn test_fetch_token_rejected_credentials_message() {
        use axum::{http::StatusCode, routing::get, Router};

        let app = Router::new().route(
            "/token",
            get(|| async {
                (
                    StatusCode::UNAUTHORIZED,
                    r#"{"errors":[{"code":"UNAUTHORIZED"}]}"#,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock token server");
        let addr = listener.local_addr().expect("mock server addr");
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let token_url = format!(
            "http://{}/token?service=test&scope=repository:test:pull",
            addr
        );
        let repo = format!("red-rejected-{}", std::process::id());
        let creds = test_creds("user", "s3cr3t");

        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            fetch_token(&client, &token_url, &repo, "latest", Some(&creds)),
        )
        .await;

        server.abort();

        let err = outcome
            .expect("fetch_token debe completar dentro de 30s")
            .expect_err("con credenciales y 401 fetch_token debe devolver Err");
        assert!(
            err.contains("credenciales rechazadas"),
            "el error debe indicar credenciales rechazadas: {err}"
        );
        assert!(
            err.contains("user"),
            "el error debe incluir el nombre de usuario: {err}"
        );
        assert!(
            !err.contains("s3cr3t"),
            "el error no debe filtrar el password: {err}"
        );
    }

    /// 13. Sin credenciales y 401, el error enumera las fuentes configurables.
    #[tokio::test]
    async fn test_fetch_token_missing_credentials_hint() {
        use axum::{http::StatusCode, routing::get, Router};

        let app = Router::new().route(
            "/token",
            get(|| async {
                (
                    StatusCode::UNAUTHORIZED,
                    r#"{"errors":[{"code":"UNAUTHORIZED"}]}"#,
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock token server");
        let addr = listener.local_addr().expect("mock server addr");
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let token_url = format!(
            "http://{}/token?service=test&scope=repository:test:pull",
            addr
        );
        let repo = format!("red-missing-hint-{}", std::process::id());

        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            fetch_token(&client, &token_url, &repo, "latest", None),
        )
        .await;

        server.abort();

        let err = outcome
            .expect("fetch_token debe completar dentro de 30s")
            .expect_err("sin credenciales y 401 fetch_token debe devolver Err");
        assert!(
            err.contains("DOCKER_CONFIG"),
            "el error debe mencionar DOCKER_CONFIG: {err}"
        );
        assert!(
            err.contains("/run/secrets/alloy-registry-auth"),
            "el error debe mencionar el secreto Podman: {err}"
        );
    }

    /// 14. La caché de tokens está separada por usuario (mismo `token_url`+`repo`).
    #[tokio::test]
    async fn test_token_cache_isolated_per_user() {
        use axum::{http::StatusCode, routing::get, Router};
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let hits = Arc::new(AtomicUsize::new(0));
        let hits_handler = hits.clone();
        let app = Router::new().route(
            "/token",
            get(move || {
                let hits = hits_handler.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    (StatusCode::OK, r#"{"token":"fixed-token"}"#)
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock token server");
        let addr = listener.local_addr().expect("mock server addr");
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let token_url = format!(
            "http://{}/token?service=test&scope=repository:test:pull",
            addr
        );
        let repo = format!("red-cache-per-user-{}", std::process::id());
        let creds_a = test_creds("alice", "pw-a");
        let creds_b = test_creds("bob", "pw-b");

        tokio::time::timeout(
            std::time::Duration::from_secs(30),
            fetch_token(&client, &token_url, &repo, "latest", Some(&creds_a)),
        )
        .await
        .expect("primera llamada dentro de 30s")
        .expect("primera llamada debe obtener token");

        tokio::time::timeout(
            std::time::Duration::from_secs(30),
            fetch_token(&client, &token_url, &repo, "latest", Some(&creds_b)),
        )
        .await
        .expect("segunda llamada dentro de 30s")
        .expect("segunda llamada debe obtener token");

        server.abort();

        assert!(
            hits.load(Ordering::SeqCst) >= 2,
            "cada usuario debe hacer su propio intercambio de token (hits={})",
            hits.load(Ordering::SeqCst)
        );
    }

    /// 15. Registro que exige challenge Bearer: `fetch_manifest_digests` con
    ///     `creds` recorre probe → 401 → token (Basic) → retry Bearer y obtiene
    ///     el manifest digest y el config digest.
    #[tokio::test]
    async fn test_manifest_digests_uses_credentials_on_challenge() {
        use axum::{
            http::{header, HeaderMap, HeaderValue, StatusCode},
            routing::get,
            Router,
        };

        const MANIFEST_DIGEST: &str = "sha256:aaaa1111";
        const CONFIG_DIGEST: &str = "sha256:bbbb2222";

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock registry");
        let addr = listener.local_addr().expect("mock server addr");
        let token_realm = format!("http://{}/token", addr);

        let token_route = get(|headers: HeaderMap| async move {
            let auth = headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if auth.starts_with("Basic ") {
                (StatusCode::OK, r#"{"token":"chal-token"}"#)
            } else {
                (StatusCode::UNAUTHORIZED, r#"{"errors":[]}"#)
            }
        });

        let manifests_route = get(move |headers: HeaderMap| {
            let token_realm = token_realm.clone();
            async move {
                let auth = headers
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if auth == "Bearer chal-token" {
                    let mut resp_headers = HeaderMap::new();
                    resp_headers.insert(
                        "docker-content-digest",
                        HeaderValue::from_static(MANIFEST_DIGEST),
                    );
                    (
                        StatusCode::OK,
                        resp_headers,
                        format!(
                            r#"{{"config":{{"digest":"{}","mediaType":"application/vnd.docker.container.image.v1+json"}}}}"#,
                            CONFIG_DIGEST
                        ),
                    )
                } else {
                    let mut resp_headers = HeaderMap::new();
                    resp_headers.insert(
                        "www-authenticate",
                        HeaderValue::from_str(&format!(
                            "Bearer realm=\"{}\",service=\"mock\"",
                            token_realm
                        ))
                        .expect("header válido"),
                    );
                    (StatusCode::UNAUTHORIZED, resp_headers, String::new())
                }
            }
        });

        let app = Router::new()
            .route("/token", token_route)
            .route("/v2/{repo}/manifests/{tag}", manifests_route);

        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let repo = format!("green-challenge-{}", std::process::id());
        let registry = format!("http://{}", addr);
        let creds = test_creds("user", "token");

        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            fetch_manifest_digests(&client, &registry, &repo, "latest", None, Some(&creds)),
        )
        .await;

        server.abort();

        let (manifest_digest, config_digest) = outcome
            .expect("fetch_manifest_digests debe completar dentro de 30s")
            .expect("debe autenticarse con las credenciales y obtener los digests");
        assert_eq!(manifest_digest, MANIFEST_DIGEST);
        assert_eq!(config_digest, CONFIG_DIGEST);
    }

    /// 16. `token_url_for` cae a `{base}/token` cuando el challenge no trae
    ///     `realm`, y usa el `realm` tal cual cuando existe.
    #[test]
    fn test_token_url_for_falls_back_to_base_token() {
        let url = token_url_for(
            &Challenge::default(),
            "https://registry.example",
            "registry.example",
            "lib/x",
        );
        assert_eq!(
            url,
            "https://registry.example/token?service=registry.example&scope=repository:lib/x:pull"
        );

        let with_realm = Challenge {
            realm: Some("https://auth.example/token".to_string()),
            service: None,
        };
        let url = token_url_for(
            &with_realm,
            "https://registry.example",
            "registry.example",
            "lib/x",
        );
        assert_eq!(
            url,
            "https://auth.example/token?service=registry.example&scope=repository:lib/x:pull"
        );
    }

    /// 17. La rama manifest-list reutiliza el token de la cadena auth para el
    ///     sub-manifiesto de plataforma: si el sub-manifiesto exigiera el token
    ///     y se pidiera sin él, el mock devolvería 401 y el test fallaría.
    #[tokio::test]
    async fn test_manifest_digests_reuses_chain_token_for_platform_manifest() {
        use axum::{
            extract::Path,
            http::{header, HeaderMap, HeaderValue, StatusCode},
            routing::get,
            Router,
        };

        const LIST_DIGEST: &str = "sha256:listdigest";
        const PLAT_DIGEST: &str = "sha256:platformdigest";
        const CFG_DIGEST: &str = "sha256:configdigest";

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock registry");
        let addr = listener.local_addr().expect("mock server addr");
        let token_realm = format!("http://{}/token", addr);

        let token_route = get(|headers: HeaderMap| async move {
            let auth = headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if auth.starts_with("Basic ") {
                (StatusCode::OK, r#"{"token":"plat-token"}"#.to_string())
            } else {
                (StatusCode::UNAUTHORIZED, String::new())
            }
        });

        let platform = crate::models::current_platform();
        let manifests_route = get(
            move |Path((_repo, tag)): Path<(String, String)>, headers: HeaderMap| {
                let token_realm = token_realm.clone();
                let platform = platform.clone();
                async move {
                    let auth = headers
                        .get(header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("");
                    if auth != "Bearer plat-token" {
                        let mut h = HeaderMap::new();
                        h.insert(
                            "www-authenticate",
                            HeaderValue::from_str(&format!(
                                "Bearer realm=\"{}\",service=\"mock\"",
                                token_realm
                            ))
                            .expect("header válido"),
                        );
                        return (StatusCode::UNAUTHORIZED, h, String::new());
                    }
                    if tag == "latest" {
                        let mut h = HeaderMap::new();
                        h.insert(
                            "docker-content-digest",
                            HeaderValue::from_static(LIST_DIGEST),
                        );
                        h.insert(
                            header::CONTENT_TYPE,
                            HeaderValue::from_static(
                                "application/vnd.docker.distribution.manifest.list.v2+json",
                            ),
                        );
                        let (os, arch) = platform.split_once('/').unwrap_or(("linux", "amd64"));
                        let body = format!(
                            r#"{{"mediaType":"application/vnd.docker.distribution.manifest.list.v2+json","manifests":[{{"platform":{{"architecture":"{}","os":"{}"}},"digest":"{}"}}]}}"#,
                            arch, os, PLAT_DIGEST
                        );
                        (StatusCode::OK, h, body)
                    } else if tag == PLAT_DIGEST {
                        let mut h = HeaderMap::new();
                        h.insert(
                            "docker-content-digest",
                            HeaderValue::from_static(PLAT_DIGEST),
                        );
                        let body = format!(r#"{{"config":{{"digest":"{}"}}}}"#, CFG_DIGEST);
                        (StatusCode::OK, h, body)
                    } else {
                        (StatusCode::NOT_FOUND, HeaderMap::new(), String::new())
                    }
                }
            },
        );

        let app = Router::new()
            .route("/token", token_route)
            .route("/v2/{repo}/manifests/{tag}", manifests_route);

        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = reqwest::Client::new();
        let repo = format!("green-list-{}", std::process::id());
        let registry = format!("http://{}", addr);
        let creds = test_creds("user", "token");

        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            fetch_manifest_digests(&client, &registry, &repo, "latest", None, Some(&creds)),
        )
        .await;

        server.abort();

        let (manifest_digest, config_digest) = outcome
            .expect("fetch_manifest_digests debe completar dentro de 30s")
            .expect("la cadena auth debe resolver el manifiesto de plataforma");
        assert_eq!(manifest_digest, LIST_DIGEST);
        assert_eq!(config_digest, CFG_DIGEST);
    }

    // ── registry-auth-challenge-parse (RED): parse_challenge / token_url_for ──

    #[test]
    fn test_parse_challenge_bearer_prefix() {
        let ch = parse_challenge(
            "Bearer realm=\"https://gitea.example/v2/token\",service=\"container_registry\",scope=\"*\"",
        );
        assert_eq!(ch.realm.as_deref(), Some("https://gitea.example/v2/token"));
        assert_eq!(ch.service.as_deref(), Some("container_registry"));
    }

    #[test]
    fn test_parse_challenge_without_scheme() {
        let ch = parse_challenge("realm=\"https://host/token\",service=\"s\"");
        assert_eq!(ch.realm.as_deref(), Some("https://host/token"));
        assert_eq!(ch.service.as_deref(), Some("s"));
    }

    #[test]
    fn test_parse_challenge_without_service() {
        let ch = parse_challenge("Bearer realm=\"https://host/token\"");
        assert_eq!(ch.realm.as_deref(), Some("https://host/token"));
        assert!(ch.service.is_none(), "sin service en el challenge: {ch:?}");
    }

    #[test]
    fn test_parse_challenge_basic() {
        let ch = parse_challenge("Basic realm=\"Gitea Container Registry\"");
        assert_eq!(ch.realm.as_deref(), Some("Gitea Container Registry"));
        assert!(ch.service.is_none());
    }

    #[test]
    fn test_token_url_for_uses_challenge_service() {
        let with_service = Challenge {
            realm: Some("https://h/v2/token".to_string()),
            service: Some("container_registry".to_string()),
        };
        assert_eq!(
            token_url_for(&with_service, "https://h", "gitea.example", "owner/repo"),
            "https://h/v2/token?service=container_registry&scope=repository:owner/repo:pull"
        );

        let without_service = Challenge {
            realm: Some("https://h/v2/token".to_string()),
            service: None,
        };
        assert_eq!(
            token_url_for(&without_service, "https://h", "gitea.example", "owner/repo"),
            "https://h/v2/token?service=gitea.example&scope=repository:owner/repo:pull"
        );
    }

    #[test]
    fn test_parse_challenge_quoted_values_with_commas() {
        let ch = parse_challenge("Bearer realm=\"https://h/t\",service=\"a,b\",scope=\"*\"");
        assert_eq!(ch.realm.as_deref(), Some("https://h/t"));
        assert_eq!(
            ch.service.as_deref(),
            Some("a,b"),
            "la coma interna de un valor entrecomillado no debe partir el par"
        );
    }

    #[test]
    fn test_parse_challenge_empty_header() {
        assert_eq!(parse_challenge(""), Challenge::default());
    }

    #[test]
    fn test_parse_challenge_uppercase_keys() {
        let ch = parse_challenge("Bearer REALM=\"https://h/t\",Service=\"svc\"");
        assert_eq!(ch.realm.as_deref(), Some("https://h/t"));
        assert_eq!(ch.service.as_deref(), Some("svc"));
    }

    #[test]
    fn test_parse_challenge_empty_realm_is_none() {
        let ch = parse_challenge("Bearer realm=\"\",service=\"svc\"");
        assert!(ch.realm.is_none(), "realm vacío debe ser None: {ch:?}");
        assert_eq!(ch.service.as_deref(), Some("svc"));
    }

    #[test]
    fn test_parse_challenge_unterminated_quote_keeps_later_pairs() {
        let ch = parse_challenge("Bearer realm=\"https://h/t,service=container_registry");
        assert_eq!(ch.realm.as_deref(), Some("https://h/t"));
        assert_eq!(
            ch.service.as_deref(),
            Some("container_registry"),
            "una comilla sin cerrar no debe absorber los pares siguientes: {ch:?}"
        );
    }

    #[test]
    fn test_token_url_for_percent_encodes_service_and_repo() {
        let ch = Challenge {
            realm: Some("https://h/v2/token".to_string()),
            service: Some("a&b".to_string()),
        };
        assert_eq!(
            token_url_for(&ch, "https://h", "host", "owner/my repo"),
            "https://h/v2/token?service=a%26b&scope=repository:owner/my%20repo:pull"
        );
    }
}
