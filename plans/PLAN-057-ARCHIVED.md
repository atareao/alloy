# PLAN-057 — Acotar y coalescer el refetch de JWKS

- **Issue:** #308 (follow-up de #304/#306)
- **Rama:** `feature/jwks-refetch-rate-limit` (desde `develop`)
- **Change OpenSpec:** `openspec/changes/jwks-refetch-rate-limit/`
- **Fecha:** 2026-12-11

## Objetivo

Evitar que un `kid` controlado por el cliente provoque un `fetch_jwks()` por
petición (amplificación contra el IdP) y que una rotación genere una estampida
de fetches concurrentes. Resultado: como máximo un refresco en vuelo
(single-flight) y como máximo un refresco por `kid` desconocido cada
`min_refetch_interval` (5 s por defecto), sin romper el refresco por TTL ni el
auto-fetch del arranque.

## Estado de partida

- `JwtValidator { cache: Arc<RwLock<JwksCache>>, issuer, client_id, ttl }`.
- `needs_refresh(kid, now)` es puro: caché vacía, TTL vencido o kid ausente de la caché.
- `validate_token`: si `needs_refresh` ⇒ un `fetch_jwks()` y validación.
- Tests de integración con `LocalJwks` (contador de hits) y costuras
  `#[cfg(test)] seed_cache` / `cache_len`.
- 776 tests verdes.

## Diseño

### Estado nuevo en `JwtValidator`
- `refresh_gate: Arc<tokio::sync::Mutex<()>>` — single-flight. Se mantiene
  durante el `fetch_jwks().await` (tokio Mutex, no std).
- `last_refresh: Arc<std::sync::Mutex<Option<Instant>>>` — instante del último
  refresco **disparado desde `validate_token`**. `fetch_jwks()` directo no lo
  escribe.
- `min_refetch_interval: Duration` — por defecto 5 s
  (`DEFAULT_MIN_REFETCH_INTERVAL`).

### Algoritmo de `validate_token`
1. Leer `kid` de la cabecera.
2. Tomar `now`; si `needs_refresh(kid, now)`:
   a. `let _gate = self.refresh_gate.lock().await;`
   b. Re-evaluar `needs_refresh(kid, Instant::now())` bajo el gate (double-check).
   c. Calcular `expired` (TTL) y `unknown_kid` (kid presente y ausente de caché).
   d. Permitir fetch si `expired` **o** (`unknown_kid` **y**
      `throttle_allows(now)`, es decir, `last_refresh` es `None` o
      `now - last >= min_refetch_interval`), o si la necesidad no es por kid
      (caso caché vacía inicial).
   e. Si se permite: registrar `last_refresh = now` y `fetch_jwks().await?`.
   f. Si no se permite: continuar sin fetch; la validación fallará con
      `no matching JWK found for token` si el kid sigue ausente.
3. Validar como hoy (RS256 + issuer + audience + exp; kid ⇒ clave exacta; sin
   kid ⇒ iteración).

Decisiones: el registro de `last_refresh` se hace **antes** del fetch para que
un fallo de red también cuente como intento (evita reintentos en bucle);
el gate serializa y el double-check evita repeticiones.

### Costuras de test
- `with_limits(issuer, client_id, ttl, min_refetch_interval)`.
- `with_ttl` delega en `with_limits(..., DEFAULT_MIN_REFETCH_INTERVAL)`.
- `#[cfg(test)] seed_last_refresh(Instant)` para forzar ventana vencida/activa
  sin sleeps (los tests de coalescencia usan concurrencia real).

### Alternativas descartadas
- Token bucket por IP: el validador no conoce la IP; añade estado por request.
- Cachear negativamente el `kid`: crecería sin cota con entradas del atacante.
- Worker periódico: no elimina la amplificación por request.

## Tests (TDD)

Todos en `backend/src/state.rs`, módulo `#[cfg(test)]`, con `LocalJwks`:

1. `concurrent_unknown_kids_share_single_refetch`: cache fresca `"old"`, N=10
   `tokio::spawn` con kid `attacker-i`; se unen; `hits == 1`; todas `Err`.
2. `unknown_kid_within_throttle_window_does_not_refetch`: `with_limits(ttl 60s,
   window 60s)`; sembrar `last_refresh = now`; token con kid desconocido ⇒
   `Err` y `hits == 0`.
3. `unknown_kid_after_throttle_window_refetches`: sembrar `last_refresh` hace
   61 s; servidor sirve `"new"`; token `"new"` ⇒ `Ok`, `hits == 1`, caché `"new"`.
4. `ttl_expiry_bypasses_throttle`: `with_limits(ttl 0, window 60s)`, sembrar
   `last_refresh = now`; token con kid conocido ⇒ refetch permitido, `hits == 1`.
5. `startup_fetch_does_not_arm_throttle`: `fetch_jwks()` directo, servidor
   cambia a `"new"`, token `"new"` ⇒ `hits == 2` (1 arranque + 1 rotación).
6. Regresión: los 6 tests existentes deben seguir verdes; si
   `rotation_new_kid_refetches_once_and_validates` falla por el throttle,
   revisar que `fetch_jwks()` directo no arma `last_refresh`.

## Pasos

1. SDD: proposal + delta de spec + tasks (hecho) → aprobación → `.approved`.
2. RED: escribir los 5 tests; ejecutar y confirmar que fallan por la razón
   correcta (hits de más o `Ok` donde se espera `Err`).
3. GREEN: implementar gate + throttle con el mínimo cambio; `cargo test`.
4. REFACTOR: extraer `decide_refresh(expired, unknown_kid, last, now, window)`
   puro y cubrirlo con unit tests; clippy.
5. Docs, auditoría `@rust-reviewer` (foco concurrencia y orden de locks:
   gate tokio → luego RwLock std, nunca al revés; no sostener `RwLock` en awaits).
6. Commit → PR → merge → `openspec archive` (después del commit) → plan
   archivado → `HANDOFF.md`.
7. Release `v0.36.6` después (incluye #305, #307, #308).

## Riesgos

- Ventana de 5 s puede retrasar un login legítimo justo tras una rotación; es
  el trade-off aceptado y queda documentado.
- Deadlock si se toma el gate desde `fetch_jwks()` público: **no** hacerlo; el
  gate vive solo en `validate_token`.
- No sostener el `RwLock` de caché mientras se espera el gate ni durante el fetch.
- Tests de concurrencia: usar `tokio::join!`/`JoinSet` y `hits` con `SeqCst`;
  evitar sleeps salvo la ventana real mínima (preferir `seed_last_refresh`).
