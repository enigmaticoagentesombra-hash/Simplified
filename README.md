# Simplified 3D

Ecosistema de herramientas **lowpoly** para crear assets 3D sencillos. Los
proyectos se guardan como un único archivo `.glb` que también se abre en
Blender, Unity o Godot.

Dos programas en el mismo repositorio:

- **Simplified Modeler** (`simplified`): modela y pinta las formas.
- **Simplified Animator** (`simplified-animator`): abre esos proyectos, los
  muestra, crea un rig automático con un hueso por grupo o forma suelta y
  permite editarlo. La animación con claves llegará en el siguiente hito.

Hecho en Rust con `egui`/`eframe` y OpenGL (`glow`).

## Requisitos

- Rust **1.88 o superior** (edición 2024). El archivo `rust-toolchain.toml`
  fija la versión **1.100.1**; si usas `rustup`, se instala sola al entrar en la
  carpeta del proyecto.
- Un controlador de **OpenGL 3.3** o superior.
- En Linux, las bibliotecas de ventana y OpenGL. En Ubuntu/Debian:

  ```bash
  sudo apt-get install -y \
    libxkbcommon-dev libwayland-dev libx11-dev \
    libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
  ```

  En otras distribuciones instala los paquetes equivalentes de X11/Wayland,
  xkbcommon y OpenGL.

- En Windows y macOS solo hace falta Rust: las bibliotecas del sistema ya
  vienen con el sistema operativo.

## Ejecutar

```bash
git clone git@github.com:enigmaticoagentesombra-hash/Simplified.git
cd Simplified
cargo run --release
```

El ejecutable del modelador queda en `target/release/simplified` (o
`simplified.exe` en Windows).

Para abrir el animador:

```bash
cargo run -p simplified-animator --release
```

El ejecutable queda en `target/release/simplified-animator` (o
`simplified-animator.exe` en Windows).

En el animador, abre un `.glb` y pulsa **Crear rig automático** dentro de la
sección **Rig**. Se crea una raíz y un hueso por cada grupo (o por cada forma
suelta). Haz clic en un hueso de la lista para seleccionarlo y cambiar su
nombre, posición, rotación o largo.

## Plataformas

- **Linux:** es la plataforma donde se ha probado a fondo (X11).
- **Windows y macOS:** el código está pensado para ser multiplataforma y la
  integración continua compila y ejecuta los tests en los tres sistemas.
  Aun así, la revisión visual de la interfaz se ha hecho en Linux.
- En macOS, OpenGL está obsoleto (aunque sigue funcionando). Si el sistema
  bloquea el ejecutable descargado, hay que permitirlo desde *Ajustes de
  seguridad* o quitar la cuarentena con `xattr`.

## Dónde se guardan los proyectos

Los proyectos `.glb` se guardan en `simplified_proyectos/`, junto al
repositorio. También puedes elegir otra carpeta desde el diálogo **Guardar**
de la propia aplicación.

## Controles básicos

- Arrastrar con el botón izquierdo en el visor: girar la cámara.
- Botón derecho o central: desplazar.
- Rueda: acercar o alejar.
- Doble clic: restablecer la vista.
- `Ctrl+Z` / `Ctrl+X`: deshacer / rehacer.

La documentación técnica y el detalle de la interfaz están en
[`AGENTS.md`](AGENTS.md).

## Licencia

Consulta [`LICENSE`](LICENSE). La fuente Inter incluida usa la licencia SIL OFL
(ver `crates/simplified-ui/assets/Inter-LICENSE.txt`).
