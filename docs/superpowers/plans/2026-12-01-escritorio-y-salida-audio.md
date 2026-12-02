# Esquina del escritorio y selector de salida de audio — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Añadir a Bloom (1) una esquina inferior derecha que alterna el escritorio, como botón "smart" o como esquina caliente, elegible en Configuración, y (2) una lista de salidas de audio dentro del notch que cambia el dispositivo predeterminado de Windows.

**Architecture:** Toda la detección del ratón ya vive en el hook de bajo nivel de `services.rs` (`update_dock_interaction`); la esquina se engancha ahí: en modo botón el rectángulo que reporta el dock vuelve la ventana interactiva, en modo esquina caliente el backend mide la espera y alterna el escritorio por sí mismo. El audio es un módulo Rust nuevo (`audio_output.rs`) que lista endpoints, fija el predeterminado con `IPolicyConfig` y emite un evento cuando cambia; el notch lo consume con un hook y un componente nuevos.

**Tech Stack:** Rust + Tauri v2 + crate `windows` 0.62 (features ya presentes: `Win32_UI_Shell`, `Win32_System_Com`, `Win32_Media_Audio`, `Win32_Devices_FunctionDiscovery`); React 19 + TypeScript + framer-motion; `bun test`.

**Spec:** `docs/superpowers/specs/2026-12-01-escritorio-y-salida-audio-design.md`

## Global Constraints

- Setting nuevo: `bloom-desktop-corner`, valores `"button"` | `"hotcorner"` | `"off"`, por defecto `"button"`. Documentarlo en `SETTINGS.md`.
- Espera de la esquina caliente: 300 ms. No se repite hasta que el puntero salga de la zona.
- Alternar escritorio = `Shell.Application.ToggleDesktop` (`IShellDispatch4`), en un hilo propio con `CoInitializeEx`/`CoUninitialize`. Nunca COM dentro del hook.
- Predeterminado de audio: los tres roles (`eConsole`, `eMultimedia`, `eCommunications`).
- Evento backend→frontend nuevo: `audio-outputs-changed` (sin payload; el front vuelve a pedir la lista).
- Todo texto visible: `t()` con entradas en `src/i18n/locales/en.json` y `es.json`.
- No añadir crates, paquetes npm ni features de `windows` nuevas.
- Checks por área (ver `CLAUDE.md`): `bun run build`; i18n: `bun run i18n:check`, `bun run i18n:test`; Rust en `src-tauri`: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`.
- Commits solo si el usuario los pide; los pasos de commit de este plan quedan como puntos de control y se omiten si no hay permiso.

## Review Focus

1. **App a pantalla completa (p. ej. un juego):** la esquina caliente no debe dispararse ni el botón recibir clics mientras `fg_fs` sea verdadero → test en Task 2.
2. **Arrastrar algo con el botón apretado hasta la esquina:** la esquina caliente no se activa mientras haya un botón del ratón presionado → test en Task 2.
3. **Varios monitores / escala distinta:** la zona se calcula sobre el monitor del dock en píxeles físicos (`MH_CACHED_MON_POS/SIZE` × escala) → test en Task 2 con monitor desplazado y escala 1.5.
4. **Lista vacía o dispositivo desconectado entre listar y elegir:** `set_default_audio_output` devuelve error y la lista conserva la marca anterior → test en Task 4.
5. **Nombre de dispositivo larguísimo** (p. ej. "Altavoces (Realtek(R) Audio) – Monitor HDMI…"): se recorta con elipsis sin agrandar el notch → paso de CSS en Task 5 y checklist manual.

---

### Task 1: Comando `toggle_desktop` y lógica pura de la esquina (Rust)

**Files:**
- Create: `src-tauri/src/desktop_corner.rs`
- Modify: `src-tauri/src/main.rs` (registrar el módulo y el comando en `generate_handler!`, junto a `open_sound_settings`)

**Interfaces:**
- Produces:
  - `pub enum CornerMode { Button, HotCorner, Off }` y `pub fn parse_corner_mode(raw: Option<&str>) -> CornerMode` (desconocido o `None` → `Button`).
  - `pub fn in_corner(cursor: (i32, i32), mon_pos: (i32, i32), mon_size: (i32, i32), zone_px: i32) -> bool` — verdadero si el cursor está dentro del cuadrado de `zone_px` en la esquina inferior derecha del monitor (bordes incluidos).
  - `pub struct HotCornerDwell { entered_ms: Option<i64>, fired: bool }` con `pub fn update(&mut self, inside: bool, blocked: bool, now_ms: i64) -> bool` — devuelve `true` exactamente una vez cuando el puntero lleva ≥ 300 ms dentro y `blocked` es falso; salir de la zona reinicia; `blocked` reinicia la espera.
  - `pub fn toggle_desktop_async()` y `#[tauri::command] pub fn toggle_desktop()` que la llama.

- [ ] **Step 1: Escribir los tests en `#[cfg(test)] mod tests` de `desktop_corner.rs`**

```rust
#[test] fn parse_defaults_to_button() {
    assert_eq!(parse_corner_mode(None), CornerMode::Button);
    assert_eq!(parse_corner_mode(Some("hotcorner")), CornerMode::HotCorner);
    assert_eq!(parse_corner_mode(Some("off")), CornerMode::Off);
    assert_eq!(parse_corner_mode(Some("nonsense")), CornerMode::Button);
}
#[test] fn corner_on_offset_monitor() {
    // Segundo monitor a la derecha del primero, 2560x1440.
    assert!(in_corner((4479, 1439), (1920, 0), (2560, 1440), 6));
    assert!(in_corner((4474, 1434), (1920, 0), (2560, 1440), 6));
    assert!(!in_corner((4473, 1439), (1920, 0), (2560, 1440), 6));
    assert!(!in_corner((1919, 1079), (1920, 0), (2560, 1440), 6));
}
#[test] fn dwell_fires_once_after_300ms() {
    let mut d = HotCornerDwell::default();
    assert!(!d.update(true, false, 0));
    assert!(!d.update(true, false, 299));
    assert!(d.update(true, false, 300));
    assert!(!d.update(true, false, 900));   // sin repetir mientras siga dentro
    assert!(!d.update(false, false, 950));  // sale
    assert!(!d.update(true, false, 1000));
    assert!(d.update(true, false, 1300));   // vuelve a entrar y dispara otra vez
}
#[test] fn dwell_blocked_resets() {
    let mut d = HotCornerDwell::default();
    assert!(!d.update(true, false, 0));
    assert!(!d.update(true, true, 250));    // pantalla completa o botón apretado
    assert!(!d.update(true, false, 400));   // la espera empezó de nuevo en 400
    assert!(d.update(true, false, 700));
}
```

- [ ] **Step 2: Correr `cargo test --locked desktop_corner` en `src-tauri` — debe fallar por funciones no definidas.**

- [ ] **Step 3: Implementar lo de **Produces** en `desktop_corner.rs`.** `toggle_desktop_async` hace `std::thread::spawn`, `CoInitializeEx(None, COINIT_APARTMENTTHREADED)`, `CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_INPROC_SERVER)`, `ToggleDesktop()`, y `CoUninitialize()`. Si `SHUTTING_DOWN` está activo, no hace nada.

- [ ] **Step 4: Correr `cargo test --locked desktop_corner` — PASS. Luego `cargo fmt --check` y `cargo clippy --locked --all-targets -- -D warnings` — sin salida de error.**

- [ ] **Step 5: Commit** — `feat: add toggle_desktop command and corner hit logic`

### Task 2: Engancharlo al hook del ratón (Rust)

**Files:**
- Modify: `src-tauri/src/state.rs` (nuevo `pub static DESKTOP_CORNER_RECT: Mutex<Option<IntRect>>`)
- Modify: `src-tauri/src/commands.rs` (nuevo comando junto a `update_dock_rect`)
- Modify: `src-tauri/src/services.rs` (`update_dock_interaction`)
- Modify: `src-tauri/src/desktop_corner.rs` (función de decisión pura + tests)
- Modify: `src-tauri/src/main.rs` (registrar comando)

**Interfaces:**
- Consumes: `parse_corner_mode`, `in_corner`, `HotCornerDwell`, `toggle_desktop_async` (Task 1); `get_setting_str(app, "bloom-desktop-corner")`.
- Produces:
  - `#[tauri::command] pub async fn update_desktop_corner_rect(rect: Option<IntRect>)` — el dock manda el rectángulo actual del botón en píxeles CSS de la ventana del dock, o `null` si no lo dibuja.
  - `pub fn hot_corner_blocked(fg_fs: bool, mouse_button_down: bool) -> bool` (en `desktop_corner.rs`) = `fg_fs || mouse_button_down`.

- [ ] **Step 1: Test en `desktop_corner.rs`**

```rust
#[test] fn blocked_when_fullscreen_or_dragging() {
    assert!(hot_corner_blocked(true, false));
    assert!(hot_corner_blocked(false, true));
    assert!(!hot_corner_blocked(false, false));
}
```

- [ ] **Step 2: `cargo test --locked desktop_corner` — FAIL.**

- [ ] **Step 3: Implementar `hot_corner_blocked` y el enganche en `update_dock_interaction`.**
  - Leer el modo con `get_setting_str` una vez por llamada (es una lectura de caché).
  - `CornerMode::HotCorner`: un `static HOT_CORNER: Mutex<HotCornerDwell>` (usar `try_lock`; si falla, saltar). `inside = in_corner(cursor, mon_pos, mon_size, (6.0 * scale) as i32)`; `mouse_button_down` con `GetAsyncKeyState(VK_LBUTTON | VK_RBUTTON) < 0`. Si `update` devuelve `true` → `toggle_desktop_async()`. Esto va **antes** del `return` temprano de `fg_fs` y con `blocked` verdadero en ese caso, para que la espera se reinicie.
  - `CornerMode::Button`: si el cursor cae dentro de `DESKTOP_CORNER_RECT` (convertido a píxeles físicos igual que `DOCK_RECT`, con `pad = 4.0 * scale`) → `is_click_interactive = true`. No aplica cuando `fg_fs`.
  - `CornerMode::Off`: nada.
- [ ] **Step 4: Tests, fmt y clippy en `src-tauri` — PASS sin errores.**
- [ ] **Step 5: Commit** — `feat: wire desktop corner into dock hit-testing`

### Task 3: Botón "smart" en el dock y ajuste en Configuración (frontend)

**Files:**
- Create: `src/desktopCorner.ts` (parseo puro), `src/components/DesktopCornerButton.tsx`
- Test: `scripts/desktopCorner.test.ts`
- Modify: `src/Dock.tsx` (renderizar el botón, leer el setting con `useSettingsSync`, enviar `update_desktop_corner_rect`)
- Modify: `src/Dock.css` (estilos del botón)
- Modify: `src/settings/DockTab.tsx` (fila nueva después de la de `start-menu-icon`, mismo patrón `setting-item`)
- Modify: `src/i18n/locales/en.json`, `src/i18n/locales/es.json`, `SETTINGS.md`

**Interfaces:**
- Consumes: comandos `toggle_desktop` (Task 1) y `update_desktop_corner_rect` (Task 2).
- Produces: `export type DesktopCornerMode = "button" | "hotcorner" | "off"`; `export function parseDesktopCornerMode(raw: unknown): DesktopCornerMode` (cualquier otra cosa → `"button"`).

- [ ] **Step 1: Test `scripts/desktopCorner.test.ts`**

```ts
import { expect, test } from "bun:test";
import { parseDesktopCornerMode } from "../src/desktopCorner";
test("desktop corner mode parsing", () => {
	expect(parseDesktopCornerMode("hotcorner")).toBe("hotcorner");
	expect(parseDesktopCornerMode("off")).toBe("off");
	expect(parseDesktopCornerMode(null)).toBe("button");
	expect(parseDesktopCornerMode("Button ")).toBe("button");
	expect(parseDesktopCornerMode(42)).toBe("button");
});
```

- [ ] **Step 2: `bun test scripts/desktopCorner.test.ts` — FAIL (módulo inexistente).**
- [ ] **Step 3: Implementar `parseDesktopCornerMode`. — `bun test scripts/desktopCorner.test.ts` PASS.**
- [ ] **Step 4: `DesktopCornerButton`** — solo se monta en modo `"button"`. Anclado con `position: fixed; right: 0; bottom: 0`. Reposo: barra vertical de 4 × 36 px (× `scale` del dock), `opacity: 0.35`, radio completo. Hover: crece a 44 × 44 px con el mismo `transition` de resorte que usa el dock para sus íconos y muestra un ícono de escritorio (`lucide-react`, `Monitor`, ya es dependencia). Clic → `invoke("toggle_desktop")`. `aria-label`/`title` = `t("ui.dock.showDesktop")`. Cada vez que cambia su caja (montaje, hover, resize) manda `invoke("update_desktop_corner_rect", { rect })`; al desmontarse manda `{ rect: null }`. Oculto (`null`) cuando el dock está en pantalla completa con la misma condición que oculta el dock.
- [ ] **Step 5: Fila en `DockTab.tsx`** con `data-preview-id="desktop-corner"` y tres botones segmentados (Botón / Esquina caliente / Desactivado) que guardan `bloom-desktop-corner` por la ruta normal (`localStorage` + `invoke("save_setting")`). Claves i18n: `settings.dock.desktopCorner`, `settings.dock.desktopCornerDesc`, `settings.dock.desktopCornerButton`, `settings.dock.desktopCornerHot`, `settings.dock.desktopCornerOff`, `ui.dock.showDesktop`. Textos en es: "Esquina del escritorio", "Lleva el puntero a la esquina inferior derecha para ver el escritorio", "Botón", "Esquina caliente", "Desactivado", "Mostrar escritorio".
- [ ] **Step 6: Documentar `bloom-desktop-corner` en `SETTINGS.md` con el formato de las demás filas.**
- [ ] **Step 7: `bun run build`, `bun run i18n:check`, `bun run i18n:test` — sin errores.**
- [ ] **Step 8: Commit** — `feat: add smart desktop corner button and setting`

### Task 4: Módulo `audio_output.rs` (Rust)

**Files:**
- Create: `src-tauri/src/audio_output.rs`
- Modify: `src-tauri/src/main.rs` (módulo, comandos, y arrancar `setup_audio_output_notifications(app.handle().clone())` donde se arranca `setup_jack_notifications`)

**Interfaces:**
- Produces:
  - `#[derive(Serialize)] pub struct AudioOutput { id: String, name: String, form: &'static str, is_default: bool }` (serde `camelCase` → `isDefault`).
  - `pub fn form_from_factor(factor: u32) -> &'static str`: valores de `EndpointFormFactor`: `1` (Speakers) → `"speakers"`, `3` (Headphones) → `"headphones"`, `5` (Headset) → `"headset"`, `9` (DigitalAudioDisplayDevice, HDMI/DisplayPort) → `"display"`, resto (incluidos `0` RemoteNetworkDevice, `8` SPDIF, `10` Unknown) → `"other"`.
  - `#[tauri::command] pub fn list_audio_outputs() -> Vec<AudioOutput>` — activos (`eRender`, `DEVICE_STATE_ACTIVE`), ordenados con el predeterminado primero y luego por nombre.
  - `#[tauri::command] pub fn set_default_audio_output(id: String) -> Result<(), String>`.
  - `pub fn setup_audio_output_notifications(app: AppHandle)` — emite `audio-outputs-changed` (agrupando ráfagas con la misma espera que `jack.rs`) en `OnDefaultDeviceChanged` con `flow == eRender`, `OnDeviceAdded`, `OnDeviceRemoved`, `OnDeviceStateChanged`.

- [ ] **Step 1: Tests puros**

```rust
#[test] fn form_factor_mapping() {
    assert_eq!(form_from_factor(1), "speakers");
    assert_eq!(form_from_factor(3), "headphones");
    assert_eq!(form_from_factor(5), "headset");
    assert_eq!(form_from_factor(9), "display");
    assert_eq!(form_from_factor(10), "other");
    assert_eq!(form_from_factor(42), "other");
}
#[test] fn default_first_then_by_name() {
    let mut v = vec![out("b", "Zeta", false), out("a", "Alfa", false), out("c", "Monitor", true)];
    sort_outputs(&mut v);
    assert_eq!(v.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
}
#[test] fn set_unknown_id_is_error() {
    assert!(set_default_audio_output("{no-such-device}".into()).is_err());
}
```
(`out` es un helper del módulo de tests; `sort_outputs(&mut [AudioOutput])` es pública dentro del crate.)

- [ ] **Step 2: `cargo test --locked audio_output` — FAIL.**
- [ ] **Step 3: Implementar.** Reutilizar el patrón de `jack.rs`: `string_prop` (copiarla como privada o hacerla `pub(crate)` en `jack.rs`), `PKEY_Device_FriendlyName`, `PKEY_AudioEndpoint_FormFactor` con `PropVariantToUInt32`, `GetDefaultAudioEndpoint(eRender, eMultimedia)` para marcar el predeterminado. `set_default_audio_output` primero comprueba que el id esté en la lista de activos (si no → `Err`), luego usa `IPolicyConfig`, definida a mano porque Windows no la publica:

```rust
// CPolicyConfigClient; IPolicyConfig (Windows 7+). Interfaz no documentada
// pero estable: la usan el panel de sonido de Windows y EarTrumpet.
const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
#[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: windows::core::IUnknown {
    fn GetMixFormat(&self, id: PCWSTR, fmt: *mut *mut c_void) -> HRESULT;
    fn GetDeviceFormat(&self, id: PCWSTR, default: i32, fmt: *mut *mut c_void) -> HRESULT;
    fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
    fn SetDeviceFormat(&self, id: PCWSTR, a: *mut c_void, b: *mut c_void) -> HRESULT;
    fn GetProcessingPeriod(&self, id: PCWSTR, default: i32, a: *mut i64, b: *mut i64) -> HRESULT;
    fn SetProcessingPeriod(&self, id: PCWSTR, a: *mut i64) -> HRESULT;
    fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    fn SetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    fn GetPropertyValue(&self, id: PCWSTR, store: i32, key: *const PROPERTYKEY, v: *mut c_void) -> HRESULT;
    fn SetPropertyValue(&self, id: PCWSTR, store: i32, key: *const PROPERTYKEY, v: *mut c_void) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
    fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
}
```
  Los comandos corren con `CoInitializeEx(COINIT_MULTITHREADED)` y su `CoUninitialize` en el mismo hilo.
- [ ] **Step 4: `cargo test --locked audio_output`, `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` — PASS.**
- [ ] **Step 5: Commit** — `feat: list and switch audio outputs`

### Task 5: Lista de salidas en el notch (frontend)

**Files:**
- Create: `src/audioOutputs.ts` (tipos + helpers puros), `src/hooks/useAudioOutputs.ts`, `src/components/AudioOutputPanel.tsx`, `src/components/AudioOutputPanel.css`
- Test: `scripts/audioOutputs.test.ts`
- Modify: `src/App.tsx` (botón `classic-audio-output-btn` y acceso junto al control de volumen del Centro de control), `src/CompactMediaPlayer.tsx` (botón `cmp-btn-side`), `src/i18n/locales/en.json`, `es.json`

**Interfaces:**
- Consumes: `list_audio_outputs`, `set_default_audio_output`, evento `audio-outputs-changed`, `open_sound_settings` (Task 4 y existente).
- Produces:
  - `export interface AudioOutput { id: string; name: string; form: "speakers" | "headphones" | "headset" | "display" | "other"; isDefault: boolean }`
  - `export function markDefault(list: AudioOutput[], id: string): AudioOutput[]` — copia con solo `id` marcado.
  - `export function useAudioOutputs(): { outputs: AudioOutput[]; select(id: string): Promise<boolean>; refresh(): void }` — `select` marca de forma optimista con `markDefault` y, si el comando falla, restaura la lista anterior y devuelve `false`.
  - `<AudioOutputPanel open: boolean; onClose(): void />`

- [ ] **Step 1: Test `scripts/audioOutputs.test.ts`**

```ts
import { expect, test } from "bun:test";
import { markDefault, type AudioOutput } from "../src/audioOutputs";
const list: AudioOutput[] = [
	{ id: "a", name: "Altavoces", form: "speakers", isDefault: true },
	{ id: "b", name: "Audífonos", form: "headphones", isDefault: false }
];
test("markDefault moves the mark without mutating", () => {
	const next = markDefault(list, "b");
	expect(next.map((o) => o.isDefault)).toEqual([false, true]);
	expect(list[0].isDefault).toBe(true);
});
test("markDefault with unknown id leaves nothing marked", () => {
	expect(markDefault(list, "zzz").some((o) => o.isDefault)).toBe(false);
});
```

- [ ] **Step 2: `bun test scripts/audioOutputs.test.ts` — FAIL. Step 3: implementar `audioOutputs.ts` — PASS.**
- [ ] **Step 4: `useAudioOutputs`** — pide la lista al montarse y en cada `audio-outputs-changed`.
- [ ] **Step 5: `AudioOutputPanel`** — `AnimatePresence` + `motion.div` con el resorte que ya usa el notch para sus paneles. Fila por salida: ícono por `form` (`SpeakerIcon` / `HeadphonesIcon` de `src/icons`; `Monitor` y `Headset` de `lucide-react` para `display`/`headset`), nombre con `text-overflow: ellipsis; white-space: nowrap; overflow: hidden`, y un check en la predeterminada. Tocar una fila → `select(id)`; si devuelve `true` → `onClose()`, si `false` queda abierta. Última fila: `t("notch.audioOutput.moreSettings")` → `invoke("open_sound_settings")`. Lista vacía: una línea `t("notch.audioOutput.empty")`. Clics con `stopPropagation`, igual que los botones vecinos.
- [ ] **Step 6: Conectar** los dos botones de audífonos para que abran/cierren el panel en lugar de `open_sound_settings`, y añadir el mismo botón junto al slider de volumen del Centro de control (buscar `volume-slider-container` en `App.tsx`). El panel se cierra cuando el notch se contrae.
- [ ] **Step 7: i18n** — `notch.audioOutput.title` ("Salida de audio"), `notch.audioOutput.moreSettings` ("Más ajustes de sonido…"), `notch.audioOutput.empty` ("No hay salidas de audio"), con sus equivalentes en `en.json`.
- [ ] **Step 8: `bun run build`, `bun run i18n:check`, `bun run i18n:test` — sin errores.**
- [ ] **Step 9: Commit** — `feat: audio output picker in the notch`

### Task 6: Verificación final y prueba manual

- [ ] **Step 1:** `bun run build`; en `src-tauri`: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`; `bun test scripts/desktopCorner.test.ts scripts/audioOutputs.test.ts`. Todo en verde.
- [ ] **Step 2: Checklist manual con `bun run tauri dev`** (para el usuario):
  1. Modo Botón: la rayita aparece abajo a la derecha, crece al pasar el ratón, un clic muestra el escritorio y otro devuelve las ventanas.
  2. Modo Esquina caliente: dejar el puntero ~⅓ s en la esquina alterna el escritorio; pasar rápido no; con un juego a pantalla completa no hace nada.
  3. Modo Desactivado: ni rayita ni esquina.
  4. Notch → modo música → audífonos: la lista muestra tus salidas con la actual marcada; elegir otra cambia el sonido de verdad.
  5. Cambiar la salida desde el ícono de volumen de Windows: la marca del notch se actualiza sola.
  6. "Más ajustes de sonido…" abre la Configuración de Windows.
