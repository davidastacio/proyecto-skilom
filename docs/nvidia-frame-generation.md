# Perfil NVIDIA y FSR 3 Frame Generation

Esta modificacion local incorpora un perfil para una RTX 3060 Ti y un backend
experimental de generacion de cuadros FSR 3. No ejecuta ningun juego para compilar
ni para correr las pruebas sinteticas. No hay resultados de rendimiento del juego.

## Cambios

- Seleccion explicita de NVIDIA y comprobacion de Shader Model 6.6 y mesh shaders.
- Seleccion numerica de proveedores FSR 3, sin exigir FSR 4.1.2 en una RTX 30.
  `VICTORY_FSR_VERSION=4.1.2` sigue disponible para hardware compatible.
- Perfil SDR con salida 1080p, 1440p o 4K y resolucion interna segun el preset.
  Los parches mantienen la comprobacion del hash y de los bytes originales de
  la version retail admitida. No se parchean ejecutables desconocidos.
- Limite de FPS renderizados con `-BaseFps`, independiente de la generacion.
- `VICTORY_CARD_AWAKE=0` en el perfil NVIDIA: desactiva el trabajo sintetico
  de GPU que el lanzador original activa para mantener altas las frecuencias.
- Swap chain de FSR 3, preparacion con profundidad y movimiento reales,
  callback de interpolacion y limpieza sincronizada al cambiar dimensiones.

## Uso futuro, cuando quieras probar el juego

No se activa Frame Generation de forma predeterminada. Desde PowerShell:

```powershell
$env:VICTORY_CONFIG = '..\VIctory-Belobug-AMD-instalacion\victory.toml'
$env:VICTORY_FIDELITYFX_DIR = '..\VIctory-Belobug-AMD-instalacion\fidelityfx'
scripts\play.ps1 -Exe 'D:\mi-juego\juego.exe' -Gpu nvidia -Upscale quality -Output 1920x1080 -BaseFps 30 -FrameGeneration fsr3
```

Las rutas relativas anteriores se resuelven desde la raiz del repositorio.
El juego debe estar fuera del arbol del codigo fuente. No se incluyen sus archivos.

Para comparar el mismo perfil sin generacion, usa `-FrameGeneration off`.
Para usar otra tasa base, cambia `-BaseFps` (por ejemplo, 45 o 60).
`-More` permite sobrescribir opciones concretas. `-Fsr4K` conserva el perfil
anterior; no se combina con `-Upscale`.

Bibliotecas PC necesarias en `VICTORY_FIDELITYFX_DIR`:

- `amd_fidelityfx_upscaler_dx12.dll`
- `amd_fidelityfx_framegeneration_dx12.dll` para generacion de cuadros

Referencia de ABI y bibliotecas: [AMD FSR SDK v2.4.0](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/tree/v2.4.0).
Las DLL se guardan fuera del repositorio. Los bindings se compilan sin SDK.
Solo se cargan desde una ruta absoluta y sus dependencias desde esa carpeta
y System32. No se descargan bibliotecas automaticamente al jugar.

Variables para invocaciones directas de `victory.exe run`:

| Variable | Valores |
| --- | --- |
| `VICTORY_D3D12_ADAPTER` | Nombre parcial o indice DXGI; `NVIDIA` en este perfil |
| `VICTORY_FSR` | `quality`, `balanced`, `performance`, `0` |
| `VICTORY_FSR_OUTPUT` | `1920x1080`, `2560x1440`, `3840x2160` |
| `VICTORY_FSR_VERSION` | `auto` (FSR 3 portable), `3`, `4.1.2` |
| `VICTORY_FRAME_GENERATION` | `off`, `fsr3` |
| `VICTORY_FRAME_INTERVAL_MS` | Milisegundos entre cuadros base; el lanzador deriva este valor de `-BaseFps` |

`VICTORY_FSR_4K` se conserva como alias del perfil anterior (4K por defecto).
`VICTORY_FSR` usa 1080p por defecto. FSR host requiere el perfil Series X, incluso
cuando la salida elegida es 1080p; no cambia el modelo de consola a Series S.

## Alcance y limites

La RTX 3060 Ti puede usar FSR 3 Frame Generation; no admite DLSS Frame Generation.
Esto no incorpora DLSS Super Resolution ni modifica el controlador NVIDIA.
Generar cuadros consume tiempo de GPU y VRAM. La menor resolucion interna y el
limite base son las medidas que pueden reducir la carga; no se promete que FG
reduzca consumo, latencia o tiempo de renderizado. Una base de 30 FPS no equivale
a la respuesta de 60 FPS renderizados. La calidad y la respuesta mejoran con una
tasa base mas alta y estable.

La primera implementacion admite presentacion SDR RGBA8/BGRA8/RGB10A2. Emplea FSR 3
no-ML con su descriptor de preparacion compatible: la API de upscaling proporciona
jitter, escala de movimiento, near/far y FOV, pero no los ejes y la posicion mundial
de la camara que exige MLFI. No se inventan esos datos ni se selecciona FSR 4 FG.
El HUD esta incluido en la imagen final; aun no se suministra una capa HUD-less,
por lo que puede presentar artefactos de interpolacion en el HUD.

La grabacion se sincroniza con las presentaciones anteriores. Async compute
permanece desactivado hasta disponer de un anillo de recursos temporales con
fences propios. Esa sincronizacion puede limitar el rendimiento; es una primera
integracion conservadora, no una optimizacion medida.

La primera presentacion es nativa. Si falta profundidad/movimiento valido, cambia
el tamano, hay multiples dispatches temporales para la misma presentacion o se
produce una discontinuidad, se omite la interpolacion o se reinicia su historial.
Un fallo del proveedor desactiva la generacion; si no puede desactivar sus
callbacks con seguridad, termina el proceso en lugar de usar recursos liberados.
Los FPS existentes del emulador siguen contando cuadros base; no se multiplican
para simular una cifra de FPS generados.

## Verificacion sin juego

Hay pruebas de seleccion de proveedor, ABI x64, convenciones de profundidad,
formatos SDR/HDR y modos de salida. La prueba GPU optativa crea una ventana
oculta y ocho imagenes de color plano con profundidad constante y movimiento
cero, usando el proveedor y swap chain reales de FSR 3. Incluye una presentacion
sin datos temporales, cambio de resolucion, reinicio y dispatch duplicado:

```powershell
cargo test --locked -p victory-gpu --lib --features diagnostics frame_generation
cargo test --locked -p victory-gpu --lib --features diagnostics synthetic_frames_use_the_real_fsr3_swap_chain -- --ignored --nocapture
cargo test --locked -p victory-hle --lib portable_provider_selection
cargo test --locked -p victory --bin victory output_modes
```

La prueba GPU requiere `VICTORY_FIDELITYFX_DIR`. Esta comprobacion no sustituye
una prueba de calidad visual, sincronizacion de escenas y rendimiento con el juego.
