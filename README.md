# Simplified 3D

Ecosistema de herramientas **lowpoly** para crear assets 3D sencillos. Los
proyectos se guardan como un único archivo `.glb` que también se abre en
Blender, Unity o Godot.

Dos programas en el mismo repositorio:

- **Simplified Modeler** (`simplified`): modela y pinta las formas.
- **Simplified Animator** (`simplified-animator`): abre esos proyectos, los
  muestra, crea un rig automático con un hueso por grupo o forma suelta y
  permite editarlo. Cada hueso mueve su pieza de forma rígida. La animación
  con claves llegará en el siguiente hito.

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

En el animador, abre un `.glb` y usa la sección **Rig**:

- **Crear corazón**: crea la raíz del esqueleto. También puedes hacer clic
  derecho en el visor con el rig vacío.
- **Crear un hueso**: clic derecho en el corazón (o en la punta de otro hueso)
  y otro clic derecho en el destino. El hueso nuevo cuelga de donde hiciste el
  primer clic y llega hasta el segundo punto.
- **Mover huesos**: arrastra cualquier hueso con el botón izquierdo. Se mueve
  el hueso y sus hijos, y el padre se queda quieto. Arrastrar el corazón mueve
  todo el esqueleto, también los huesos que cuelgan de otros huesos.
- **Girar y estirar**: arrastra el punto de la **punta** de un hueso. La cabeza
  se queda fija, el hueso gira, cambia de largo y sus hijos lo acompañan.
- **Mover la malla**: al mover un hueso, la pieza que controla se mueve entera
  con él, sin deformarla (animación rígida). Un hueso de grupo mueve todas las
  formas del grupo; un hueso de forma suelta mueve esa forma. Si el hueso es
  estructural (creado a mano y sin pieza asignada), solo mueve a sus hijos.
- **Volver al reposo**: el botón devuelve todos los huesos a su pose de
  reposo y la malla a su forma original. Se puede deshacer como cualquier
  cambio del rig.
- **Seleccionar**: clic izquierdo sobre un hueso (o en la lista) y edita su
  nombre, posición, rotación o largo en el editor. En **Posición en el mundo**
  puedes escribir coordenadas exactas (X, Y, Z) y usar **Al origen**.
- **Deshacer/rehacer**: botones en el editor o `Ctrl+Z` / `Ctrl+Mayús+Z`
  (`Cmd` en macOS). Al abrir otro proyecto el historial empieza de cero.
- **Borrar**: selecciona un hueso y pulsa **Borrar hueso**. Sus hijos pasan al
  padre. El corazón con hijos no se borra, para no dejar ramas sin raíz.
- **Panel desplazable**: la ventana del editor tiene barra de desplazamiento,
  así que siempre puedes llegar a los campos de abajo aunque la ventana sea
  pequeña.

También puedes pulsar **Crear rig automático** para obtener una raíz y un
hueso por cada grupo (o por cada forma suelta).

## Modelo humanoide de prueba

En `ejemplos/` hay un humanoide lowpoly listo para probar el rig:

- **`ejemplos/humanoide.glb`**: el modelo con un esqueleto de **16 huesos** ya
  montado (corazón en la cadera, tronco, cuello, cabeza, brazos y piernas).
- **`ejemplos/humanoide_sin_rig.glb`**: el mismo modelo sin esqueleto, para
  crear los huesos a mano o con **Crear rig automático**.

![Vista previa del humanoide](ejemplos/humanoide.png)

Para regenerarlos (por ejemplo, después de cambiar medidas):

```bash
cargo run --offline --example humanoide -p simplified-animator
```

Los dos archivos se abren igual que cualquier otro proyecto: **Abrir…** y
navega hasta `ejemplos/`.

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
