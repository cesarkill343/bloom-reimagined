# Botón de escritorio y selector de salida de audio — diseño

Fecha: 2026-12-01

## Por qué

Bloom reemplaza la barra de tareas de Windows, y con ella se pierde el rincón
"Mostrar escritorio" de la esquina inferior derecha. Además, cambiar la salida
de audio (altavoces, audífonos, HDMI, Bluetooth) hoy obliga a abrir la
Configuración de Windows: el botón de audífonos del notch solo abre
`ms-settings:sound`.

## Objetivos

1. Recuperar "ir al escritorio" desde la esquina inferior derecha, con el
   estilo de Bloom (animación de resorte, controles directos).
2. Elegir la salida de audio de toda la PC desde el notch, sin abrir Windows.

## No objetivos

- Selector de micrófono (entrada). Solo salidas.
- Volumen por dispositivo o por aplicación.
- Imitar Aero Peek (ventanas transparentes al pasar el ratón).

## Anti-objetivos

- Que la esquina se active sin querer mientras se usa la PC normalmente.
- Que el selector de audio rompa la sensación del notch (ventanas emergentes
  nativas, saltos sin animación).

## Enfoques considerados

**Escritorio:** A) píldora "smart" visible en la esquina; B) esquina caliente
invisible; C) ícono al final del dock. **Decisión del usuario:** ofrecer A y B,
elegibles desde Configuración. C se descarta porque no queda en la esquina.

**Audio:** A) lista de salidas dentro del notch; B) botón que alterna a la
siguiente salida. **Decisión del usuario:** A.

## Diseño

### 1. Escritorio en la esquina

- Vive dentro de la ventana `dock` (ya ocupa todo el ancho inferior); su
  rectángulo se suma a la región de ventana del dock para que reciba el ratón.
- Ajuste nuevo en Configuración → Dock, "Esquina del escritorio", con tres
  valores: **Botón** (A, por defecto), **Esquina caliente** (B), **Desactivado**.
  Se guarda como `bloom-desktop-corner` (`button` | `hotcorner` | `off`) y se
  sincroniza igual que los demás ajustes `bloom-*`.
- **Botón:** en reposo, una rayita fina y semitransparente pegada a la esquina.
  Al pasar el ratón crece con resorte (framer-motion, mismos parámetros que el
  dock) y muestra un ícono de escritorio. Clic = alternar escritorio.
- **Esquina caliente:** zona invisible de pocos píxeles en la esquina. Se activa
  si el puntero permanece ~300 ms (mi decisión, para evitar activaciones
  accidentales). Una vez activada, no se repite hasta que el puntero salga.
- Alternar escritorio: comando Rust nuevo `toggle_desktop` que usa
  `Shell.Application.ToggleDesktop` (COM `IShellDispatch4`), el mismo efecto
  que Win+D: un segundo uso restaura las ventanas.
- Textos en `es.json` y `en.json` (los demás idiomas caen al inglés).

### 2. Selector de salida de audio en el notch

- Rust, módulo nuevo `audio_output.rs`:
  - `list_audio_outputs()` → `[{ id, name, form, is_default }]`, con
    `IMMDeviceEnumerator::EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)`,
    nombre desde `PKEY_Device_FriendlyName` y tipo desde `PKEY_AudioEndpoint_FormFactor`
    (altavoz, audífonos, HDMI/pantalla, auriculares con micrófono…).
  - `set_default_audio_output(id)` → usa la interfaz no documentada pero estable
    `IPolicyConfig` para fijar el predeterminado en los tres roles
    (consola, multimedia, comunicaciones).
  - Emite `audio-output-change` cuando Windows cambia el predeterminado
    (`IMMNotificationClient::OnDefaultDeviceChanged`), para que el notch se
    actualice si se cambia desde fuera.
- Frontend: el botón de audífonos del modo música (`App.tsx`) y el de
  `CompactMediaPlayer.tsx` dejan de abrir Configuración y despliegan, dentro
  del notch y con animación de resorte, una lista de salidas: ícono según el
  tipo, nombre, marca en la activa. Un toque la activa y cierra la lista.
  También se añade el mismo acceso junto al control de volumen del Centro de
  control.
- Última fila de la lista: "Más ajustes de sonido…", que conserva el
  comportamiento anterior (`open_sound_settings`).
- Si `set_default_audio_output` falla, la lista no cambia la marca y se queda
  abierta (sin mensajes técnicos).

## Queda a criterio de quien lo construya

- Medidas exactas de la píldora y de la zona caliente según la escala de DPI.
- Íconos concretos por tipo de dispositivo (preferir los que ya usa Bloom en
  `src/icons` y `src/devices`).
- Cómo encaja la lista dentro de la altura del notch en el modo compacto.
