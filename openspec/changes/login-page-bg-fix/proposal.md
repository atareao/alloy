# Fix: fondo de la página de login sigue el tema

## Why
Al cerrar sesión, `LoginScreen` renderiza un `<Flex>` sin fondo tematizado (el `Layout` no se monta), por lo que `<body>` queda blanco y en dark theme se ve una card oscura sobre página clara.

## What Changes
- El `<Flex>` exterior de `frontend/src/components/LoginScreen.tsx` ocupa `100vh`, centra verticalmente (`align="center"`) y usa `background: var(--ant-color-bg-base)`.
- La Card mantiene `var(--ant-color-bg-elevated)` (contraste sutil sobre el base).
- Nuevo test en `frontend/src/LoginScreen.test.tsx` que asserta el fondo y el minHeight del contenedor exterior.

## Impact
- Affected specs: ninguno (skip_specs: true, cambio cosmético de UI).
- Affected code: `frontend/src/components/LoginScreen.tsx`, `frontend/src/LoginScreen.test.tsx`.
