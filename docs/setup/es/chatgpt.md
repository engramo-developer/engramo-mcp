# Conecta EngrAmo a ChatGPT

[← Todas las guías](README.md)

Funciona en chatgpt.com y en las apps de ChatGPT. Lo configuras una vez y está disponible en todos los sitios
donde inicias sesión en ChatGPT. Tardas unos 2 minutos.

> Esta conexión no tiene audio en las tarjetas. Para el audio, consulta
> [Claude Desktop con audio](claude-desktop-audio.md) o [Antigravity con audio](antigravity-audio.md).

## Qué necesitas

- Una cuenta de ChatGPT
- Una cuenta de EngrAmo (créala en <https://study.engramo.app> si no la tienes)

## Pasos

EngrAmo está en el directorio de aplicaciones de ChatGPT, así que no hay que configurar nada a mano.

1. En un ordenador, abre <https://chatgpt.com> e inicia sesión.
2. Abre **Apps** (Aplicaciones) en la barra lateral (o **Settings → Apps & Connectors**) y busca **EngrAmo**.
3. Haz clic en **EngrAmo** y luego en **Connect** (Conectar).
4. Se abre la página de inicio de sesión de EngrAmo. Entra con tu **correo y contraseña de EngrAmo**.
5. Haz clic en **Approve** (Aprobar) para que ChatGPT pueda usar tu cuenta de EngrAmo.
6. Vuelves a ChatGPT y EngrAmo aparece como conectado.

## Comprueba que funciona

1. Abre un chat nuevo.
2. Haz clic en **+** junto al cuadro de mensaje, abre **More** (Más) y elige **EngrAmo**.
3. Escribe:

   ```text
   Muéstrame mis catálogos de EngrAmo.
   ```

ChatGPT te pide confirmación antes de cambiar algo en tu cuenta (por ejemplo, al crear tarjetas). Haz clic
en **Confirm** (Confirmar).

## Si no encuentras EngrAmo en el directorio

En un espacio de trabajo Business o Enterprise, puede que un administrador tenga que permitir EngrAmo antes.
Si el directorio no está disponible para ti, puedes añadir EngrAmo por su dirección en el **modo desarrollador**
(no está en todos los planes):

1. En ChatGPT, abre **Settings** (Configuración) → **Apps & Connectors** (en algunas versiones,
   **Connectors**) → **Advanced settings** (Configuración avanzada) y activa **Developer mode** (Modo
   desarrollador).
2. De vuelta en **Apps & Connectors**, haz clic en **Create** (Crear).
3. Rellena:
   - **Name** (Nombre): `EngrAmo`
   - **MCP server URL** (URL del servidor MCP): `https://mcp.engramo.app/`
   - **Authentication** (Autenticación): `OAuth`
4. Marca la casilla que confirma que confías en esta aplicación, haz clic en **Create** y sigue desde el
   paso 4 de arriba.

## Desconectar

En ChatGPT: **Settings → Apps & Connectors → EngrAmo → Disconnect** (Desconectar). O en la app de EngrAmo:
**Settings → Connected apps**.
