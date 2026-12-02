# Bandeja en el dock y botón "atrás" del notch — diseño

Fecha: 2026-12-02 · Aprobado por el usuario.

## Bandeja en el dock

- Grupo al final del dock, a la derecha, tras una línea separadora (el mismo
  separador fino que ya usa el dock).
- Muestra todas las apps con ícono en la bandeja de Windows (`get_tray_apps`),
  en el orden que da el backend. Los íconos de sistema de Explorer (Bluetooth,
  red, volumen) ya los excluye el backend; también se excluye Bloom.
- Íconos más pequeños que los de las apps, sin nombre; el nombre en el tooltip
  al pasar el ratón.
- Clic = `activate_tray_icon` (la acción del clic en su ícono de bandeja);
  clic derecho = `show_tray_context_menu` (su menú nativo).
- Una app con ventana puede salir en el dock y en la bandeja, como en Windows.
- Ajuste `bloom-dock-tray-enabled` ("true"/"false", por defecto "true") en
  Configuración → Dock, "Bandeja en el dock".

## Botón "atrás" del notch

- Flechita ‹ arriba a la izquierda del notch abierto, visible solo si se llegó
  al panel actual desde otro panel del notch abierto.
- Clic = vuelve al panel anterior; encadenado, retrocede uno a uno.
- El historial se borra al cerrar el notch.
- No se muestra en Bluetooth ni Wi-Fi, que ya tienen su propio botón de volver.
