# Proyecto Skilom

Fork experimental de [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD),
basado en [VIctory](https://github.com/Marvisak/VIctory). Desarrollo orientado a
NVIDIA RTX 30 y a integrar FSR 3 Frame Generation en Windows.

**Estado: prototipo para pruebas. No se ha validado el inicio de una partida ni
el rendimiento del juego. No hay una promesa de que sea jugable, mas rapido o
de menor consumo.** Las pruebas sinteticas de reescalado e interpolacion en NVIDIA
pasaron; eso no sustituye las pruebas con el juego.

## Descargar y probar sin compilar

1. Abre [Releases](https://github.com/davidastacio/proyecto-skilom/releases) y descarga
   `proyecto-skilom-v0.1.0-experimental-windows-x64.zip` (o la version mas nueva).
   El ZIP de Windows es distinto de los archivos automaticos **Source code**.
2. Extrae el ZIP completo en una carpeta de tu usuario. No lo ejecutes dentro del ZIP.
3. Abre **Abrir Skilom.cmd**. Solo comprueba version y configuracion; no inicia el
   juego ni una prueba de GPU. Skilom usa una consola, sin menu grafico.
4. Para el perfil NVIDIA, ejecuta **Preparar FSR.cmd**. Este paso separado descarga
   dos DLL del SDK oficial AMD 2.4.0 y verifica sus sumas SHA256 y firmas de AMD.
5. Si decides probar el juego, arrastra su ejecutable compatible sobre
   **Probar juego NVIDIA.cmd**, o abre ese acceso y escribe la ruta completa.

Necesitas tus propios archivos de la version **Xbox Series compatible**. No es
un lanzador para cualquier ejecutable de PC. El perfil FSR esta limitado a la
version retail identificada por el codigo y rechaza versiones desconocidas.
No se incluyen juegos, claves, DLL de consola ni recursos derivados del juego.

Primer perfil: NVIDIA, FSR 3 Quality, salida 1080p, limite de 30 FPS base,
Frame Generation **off**, sin las opciones mas nuevas del renderer y sin el
trabajo artificial que mantiene ocupada la GPU. Este perfil sigue siendo
experimental y no garantiza el inicio del juego.

Windows 10/11 x64, CPU con AVX2 y GPU DX12 con Shader Model 6.6 y mesh shaders.
Si falta `VCRUNTIME140.dll`, instala el [runtime Microsoft Visual C++ x64](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist).
El proyecto de origen reporta unos 30 GB de memoria privada y 10.5 GB de VRAM en
su escena de prueba y recomienda actualmente 64 GB de RAM. Son medidas del
proyecto original en otra maquina, no resultados de Skilom. Una PC con 16 GB de
RAM puede experimentar mucha paginacion, falta de memoria y bloqueos.

## Frame Generation opcional

Empieza con el modo desactivado. Para comparar mas adelante, desde la carpeta
del ZIP extraido:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Skilom.ps1 -GameExe 'D:\mi-juego\juego.exe' -FrameGeneration fsr3
```

El mismo comando con `-FrameGeneration off` conserva el perfil sin interpolacion.
Opciones: `-BaseFps 30`, `-Upscale quality|balanced|performance`,
`-Output 1920x1080|2560x1440|3840x2160`. Las opciones mas nuevas del renderer
requieren `-ExperimentalPatches`.
El perfil predeterminado elige NVIDIA; para otra GPU puedes usar `-Gpu amd`
o `-Gpu auto` desde Skilom.ps1.

FSR 3 FG no es DLSS FG. Generar cuadros tambien consume GPU y VRAM. La integracion
actual usa sincronizacion conservadora, admite SDR y no separa el HUD; puede
perder rendimiento o producir artefactos. No actives otro generador de cuadros
al mismo tiempo para evaluar este backend.

## Reportar una prueba

Los datos, caches y registros se guardan por usuario en `%LOCALAPPDATA%\Skilom`.
Los registros de intentos de juego estan en `logs`. **La version, el commit y
el enlace al codigo correspondiente estan en VERSION.txt dentro de la descarga.**

Abre un [reporte de prueba](https://github.com/davidastacio/proyecto-skilom/issues/new?template=prueba.yml)
con CPU/RAM, GPU/VRAM, controlador, Windows, perfil usado, version del juego,
si llego al menu o a una partida, error y fragmento del registro. Distingue los
FPS base de los generados. No adjuntes archivos del juego, claves ni datos privados.

## Desarrollo y actualizaciones

Requiere Git, MSVC C++ Build Tools/Windows SDK y el Rust fijado en rust-toolchain.toml.

```powershell
git clone https://github.com/davidastacio/proyecto-skilom.git
cd proyecto-skilom
cargo build --locked --profile diag -p victory --features diagnostics
cargo xtask policy
```

Para preparar una descarga local (salida fuera del repositorio):

```powershell
scripts\package-windows.ps1 -Version v0.1.0-experimental -OutputDirectory ..\skilom-dist
```

El codigo y las mejoras se publican en `main`. Despues de revisar un reporte,
los siguientes cambios se pueden subir con `git push origin main`. Las versiones
descargables se identifican mediante un tag nuevo para no confundir los registros.
El workflow **Windows download** compila paquetes desde un tag `v*` o una ejecucion
manual y los guarda como artefactos. Las descargas publicas estan en Releases.

Detalles de la integracion: [NVIDIA y FSR 3 Frame Generation](docs/nvidia-frame-generation.md).

## Creditos y licencia

Skilom conserva la base y autoria de VIctory y de sus forks. No atribuye a Skilom
las cifras de rendimiento del proyecto de origen. Consulta [UPSTREAM.md](UPSTREAM.md)
para su README y creditos, y [LICENSE](LICENSE) para GPL-3.0-or-later. Las notas
de la API FidelityFX se conservan en [docs/fidelityfx-license.txt](docs/fidelityfx-license.txt).
Las bibliotecas de terceros se obtienen por separado de su proveedor oficial.

No esta afiliado ni respaldado por el desarrollador o editor del juego.
