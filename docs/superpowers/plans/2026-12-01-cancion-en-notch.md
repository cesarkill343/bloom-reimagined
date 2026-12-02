# Canción en el notch — plan de implementación

> **For agentic workers:** executed inline (superpowers:executing-plans).

**Goal:** La píldora colapsada de música muestra título — artista (con "Ahora suena:" durante el asomo de cambio de canción), y en modo `peek` las alertas de agentes dejan de forzar el notch visible salvo un asomo breve en `attention`.

**Spec:** `docs/superpowers/specs/2026-12-01-cancion-en-notch-design.md`

## Global Constraints
- Textos con `t()`: `notch.music.nowPlaying` = "Now playing:" / "Ahora suena:".
- Asomo de cambio de canción: 3000 ms (existente). Asomo de `attention`: 4000 ms.
- Ancho de la píldora con canción: 300 px (título con elipsis).
- `fixed` y `smart` no cambian.

## Review Focus
1. Alerta de agente activa en `peek` sin hover → notch oculto (test Task 1).
2. Alerta de agente en `smart`/`fixed` → sigue visible como antes (test Task 1).
3. Título vacío o sin música → se ve la hora como siempre (Task 2, manual).
4. Título larguísimo → elipsis sin agrandar más de 300 px (Task 2, CSS).
5. Cambio de canción con el notch abierto → no altera el panel abierto (Task 2, manual).

### Task 1: Regla de visibilidad pura
**Files:** Create `src/notchVisibility.ts`; Test `scripts/notchVisibility.test.ts`; Modify `src/App.tsx` (`isHidden`, efecto de `attention`).
**Produces:** `export function isNotchHidden(s: { revealing: boolean; agentAlertShowing: boolean; deviceAlertOnScreen: boolean; notchMode: string; isOverlapped: boolean; interacting: boolean; eventPeek: boolean }): boolean`
- [ ] Test: peek+agent sin hover → `true`; peek+agent+hover → `false`; smart+agent+overlapped → `false`; peek+eventPeek → `false`; device alert siempre `false`.
- [ ] RED, implementar, GREEN; usar en `App.tsx`; `attention` nueva → `triggerEventPeek(4000)` en peek.

### Task 2: Píldora con la canción
**Files:** Modify `src/App.tsx`, `src/App.css`, `src/i18n/locales/en.json`, `es.json`.
- [ ] Estado `nowPlayingFlash` (3000 ms) activado en el efecto de cambio de pista existente.
- [ ] En modo music colapsado con título: reemplazar la hora por `[Ahora suena:] título — artista` con elipsis; `getDynamicWidth` → 300.
- [ ] `bun run build`, i18n checks, `bun test scripts/`.
