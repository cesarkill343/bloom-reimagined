# Canción sonando en el notch, oculta hasta pasar el ratón — diseño

Fecha: 2026-12-01

## Por qué

El usuario quiere ver la canción que suena, al estilo de la actividad en vivo
de Claude ("pensando…" con logo y contador), pero sin que el notch esté siempre
a la vista: su notch está en modo `peek` y quiere que todo, incluidas las
integraciones de agentes, aparezca solo al pasar el ratón.

## Qué existe hoy

- En modo `peek` el notch se oculta; se asoma 3 s al empezar o cambiar una
  canción (`triggerEventPeek(3000)`).
- Con música, el notch colapsado ya muestra una actividad "music": portada y
  visualizador, sin título.
- Las alertas de agentes (`agentAlert`) fuerzan el notch visible aunque esté en
  `peek` (`isHidden` exige `!agentAlert && !agentAlertOnScreen`).

## Objetivos

1. La actividad de música colapsada muestra **portada + título — artista +
   visualizador**, ensanchándose con resorte como la píldora del agente; el
   título largo se recorta con elipsis.
2. En modo `peek`, las alertas de agentes **ya no fuerzan** el notch visible:
   se ven al pasar el ratón. Excepción (decisión mía, corregible): cuando el
   agente **necesita tu respuesta** (`attention`) se asoma unos segundos, igual
   que una canción nueva, para no perder la pregunta.
3. Se mantiene el asomo breve de 3 s al cambiar de canción, y durante ese
   asomo la píldora antepone **"Ahora suena:"** al título
   (`notch.music.nowPlaying`, "Now playing:" en inglés). Al pasar el ratón
   después, se ve solo título — artista.

## No objetivos

- Detectar solo Spotify: la píldora sirve para cualquier reproductor que
  Windows reconozca (Spotify, navegador, etc.). Limitarla a Spotify exigiría
  leer la app de origen en el backend; queda fuera salvo que se pida.
- Cambiar los modos `fixed` y `smart`.

## Enfoques

- **A (elegido):** extender la actividad "music" existente con el título.
  Reutiliza su lógica de prioridad (temporizador, agente, burbuja).
- **B:** una integración "Spotify" nueva en la lista de agentes. Descartado: las
  integraciones de agentes funcionan con ganchos de cada herramienta, no con el
  reproductor de Windows, y duplicaría lo que ya hace el modo música.

## Construcción

- `src/App.tsx`: píldora colapsada en modo "music" con título/artista
  (`TitleMarquee` o elipsis) y ancho calculado como `agentActivityWidth`.
- `src/App.tsx`: `isHidden` en `peek` deja de exceptuar `agentAlert` y
  `agentAlertOnScreen`; una alerta `attention` nueva llama a
  `triggerEventPeek(4000)`.
- Pruebas: la regla de visibilidad se extrae a una función pura con test
  (`notchHiddenFor(...)`) en `scripts/`.
