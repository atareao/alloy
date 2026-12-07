# Proposal

## Why

Fix the LoginScreen card background to match the app theme using Ant Design's `var(--ant-color-bg-elevated)` CSS variable instead of the default white background. This ensures visual consistency when not logged in.

## What Changes

- Update `frontend/src/components/LoginScreen.tsx` card style to set `background: "var(--ant-color-bg-elevated)"`
- This CSS variable adapts to light/dark theme automatically

## Capabilities

### New Capabilities

- `ui/login-screen-bg`: Card background color adaptation to theme using Ant Design CSS variable

### Modified Capabilities

_(none - no existing specs modified)_

## Impact

- `frontend/src/components/LoginScreen.tsx` - card background style change
- No behavior changes, purely visual/refactor

