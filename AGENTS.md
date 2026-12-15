# Simplified 3D - Proyecto

App en Rust para modelar y pintar assets 3D simples.

## Estructura del repositorio (workspace)
Un solo repositorio con un **workspace de Cargo** y dos tipos de piezas:
- **`apps/`**: programas que se ejecutan (tienen `main()`).
- **`crates/`**: bibliotecas reutilizables (`simplified-core`, `simplified-geometry`, `simplified-io`, `simplified-materials`, `simplified-render`, `simplified-ui`; `simplified-animation` llegará en la fase 6).

```
Simplified/
├── Cargo.toml                      ← workspace: lista de miembros
├── Cargo.lock                      ← uno solo para todo el workspace
├── AGENTS.md
├── LICENSE
├── simplified_proyectos/           ← proyectos .glb (ignorada por git)
├── apps/
│   ├── simplified-modeler/         ← modelador y pintor (ejecutable `simplified`)
│   │   ├── Cargo.toml
│   │   └── src/main.rs
│   └── simplified-animator/        ← animador (ejecutable `simplified-animator`)
│       ├── Cargo.toml
│       └── src/main.rs
└── crates/
    ├── simplified-core/            ← formas, grupos y materiales (datos)
    ├── simplified-geometry/        ← mallas por procedimiento (sin dependencias)
    ├── simplified-io/              ← leer/escribir proyectos .glb
    ├── simplified-materials/       ← shaders GLSL del visor (sin ventana)
    ├── simplified-render/          ← texturas, mallas, grupos y cielo del visor
    └── simplified-ui/              ← tema, botones, diálogo de archivos y rutas
```

Reglas del workspace:
- `cargo build`, `cargo test`, `cargo clippy` y `cargo run` se ejecutan **desde la raíz** y afectan a todos los miembros; hay un solo `target/`.
- El paquete es `simplified-modeler` pero el ejecutable sigue siendo `simplified` (`[[bin]] name = "simplified"`), así que la ruta no cambia: `target/debug/simplified`. El animador se lanza con `cargo run -p simplified-animator`.
- `default-members = ["apps/simplified-modeler"]` para que `cargo run` arranque el modelador sin elegir paquete.
- Lo que es ventana, botón o "dónde guardo" se queda en la app; lo que es dato, cálculo o formato irá a un crate.

## Estado actual
- 9 tipos de forma: Cubo, Cuboide, Pirámide Cuadrada, Esfera, Cilindro, Cono, Cápsula, Plano y Polígono extruido (Pirámide Triangular eliminada)
- Múltiples formas independientes en la escena, cada una con su propio nombre, posición y texturas
- Cada forma tiene caras independientes con textura pintable
- Resolución de textura variable (8×8, 16×16, 32×32)
- **Una sola ventana**: el visor 3D se dibuja dentro de la misma ventana de eframe/egui (OpenGL con `glow`), y el editor flota encima como panel egui anclado arriba a la derecha
- Editor con 4 pestañas: Lienzo, Forma, Avanzado, Proyecto. Se oculta con la ✕ y se recupera con el botón "Editor"
- Guardado/carga de proyectos en un solo archivo `.glb` (mallas + texturas embebidas + metadatos de edición en `extras`)
- El `.glb` se abre directamente en Blender/Unity; también la app lo vuelve a cargar para seguir editando
- Papelera con recuperación de **48 h** para formas y grupos (borrar no destruye), con confirmación opcional guardada en `ajustes.json`

## Controles 3D (afectan toda la escena)
- Ratón sobre el visor: arrastrar con el botón izquierdo gira la cámara; con el derecho o el central se desplaza; la rueda acerca/aleja; doble clic restablece la vista
- Flechas: mover X/Y
- W/S: mover Z
- Q/E: rotar Y | R/T: rotar X | Y/U: rotar Z
- +/-: escalar

## Atajos de edición
- Ctrl+Z: deshacer
- Ctrl+X (también Ctrl+Y y Ctrl+Shift+Z): rehacer. Se acepta Ctrl+X porque se pidió así, aunque en otros programas suele ser "cortar"
- Los atajos se ignoran mientras hay un campo de texto con el foco (ahí Ctrl+Z deshace el texto)

## UI - Pestaña Lienzo
- Selector de cara: Cubo/Cuboide (6), Pirámide (5), Cilindro (6 = tapa, base, 4 lados), Cono (5 = base, 4 lados); Esfera, Cápsula y Plano tienen 1 cara pintable
- Lienzo de pintura con coordenadas del píxel bajo el mouse
- Preview de pincel (círculo guía)
- Pintado con clic izquierdo, pincel variable (0-8)
- Gotero: clic derecho en un píxel para tomar su color
- Paleta de 8 colores + selector personalizado + colores guardados
- Botones ± para tamaño de pincel
- Botón "Limpiar cara" (rellena la cara con el color de relleno) y "Llenar todo" (rellena TODAS las caras con el color seleccionado), ambos deshabilitados si la forma está bloqueada

## UI - Pestaña Forma
Tiene 3 subpestañas (selectable_labels con `self.subtab`: 0 Formas, 1 Agrupaciones, 2 Extrusión)

### Subpestaña Básico
- Lista de todas las formas con nombre y tipo
- Botón X para eliminar forma
- Botón + en la parte inferior derecha (menú contextual) para añadir: Cubo, Cuboide, Pirámide, Esfera, Cilindro, Cono, Cápsula, Plano
- Selección de forma activa (clic en el nombre)
- Controles de posición: X/Y/Z con botones ± (paso 0.10, mantén presionado para repetir) + DragValue editable con teclado
- Controles de rotación: X/Y/Z en grados con botones ± (paso 0.10°, mantén presionado para repetir) + DragValue editable con teclado
- Cada clic suma **un solo paso**: `btn_held` guarda el `egui::Id` del botón que empezó la pulsación; antes el temporizador era compartido y los botones no pulsados lo reiniciaban, así que un clic podía sumar 3 o 4 pasos de golpe
- Parámetros específicos según tipo (todos con botones ± + DragValue): Escala (cubo), Ancho/Alto/Profundo (cuboide), Escala (pirámide), Radio/Segmentos (esfera), Radio/Alto/Segmentos (cilindro), Radio base/Alto/Segmentos (cono), Ancho/Alto/Segmentos (cápsula), Ancho/Alto (plano)
- Selector de material (Plástico/Metal/Mate/Espejo)
- Slider de Transparencia (0 opaco → 1 transparente); se aplica a cualquier material
- Botones Bloquear/Ocultar por forma (`FormaData.bloqueada/oculta`). Bloqueada: la edición (nombre/posición/rotación/parámetros/material/transparencia), el pintado y Limpiar/Llenar todo se deshabilitan; se muestra aviso. Ocultas: se sacan del render (`set_visible(!oculta)` por frame sobre el nodo de la forma; sin rebuild, los índices de `shape_groups` no cambian)

### Subpestaña Agrupaciones
- `GrupoData { id, nombre, posicion, rotacion(grados→rad), escala, exportar_como_grupo }`; `FormaData.grupo: Option<usize>` (índice en `SharedState.grupos`) y `SharedState.grupos: Vec<GrupoData>`. Los `id` son estables y los usará el rig; no sustituyen a los índices de `grupo`, que siguen siendo la referencia rápida dentro de la app.
- Cada grupo tiene su casilla **"Exportar como agrupación"** justo debajo del campo de nombre. Encendida (por defecto): el GLB guarda el grupo como nodo padre con sus formas dentro. Apagada: cada forma se exporta como objeto suelto en la raíz del GLB, con la transformación del grupo ya aplicada (posición/rotación/escala horneadas) para que no se mueva de sitio
- Crear grupo (`crear_grupo`), borrar grupo (`borrar_grupo` reindexa y desagrupa miembros), renombrar
- Añadir/quitar formas a/de un grupo (`asignar_grupo(forma_idx, Option<usize>)`)
- Editar posición/rotación/escala del grupo (se aplica a todas sus formas, que se mueven/rotan/escalan juntas)
- Las subpestañas se renderizan en `ui_forma_tab`; el contenido de Formas es `ui_forma`, el de grupos `ui_grupos` y el de extrusión `ui_extrusion`

### Subpestaña Extrusión
- Convierte una silueta 2D dibujada por el usuario en un sólido con grosor. El contorno vive en el plano **X/Y** (vista frontal) y se extruye en **Z**; el plano X/Z queda para más adelante.
- Entradas: opción **«Polígono»** al final del menú **+** de Formas, botón centrado **«Crear polígono»** cuando no hay ninguno, y **«Nuevo polígono»** cuando ya existen. En la lista de Formas, cada polígono lleva un botón **✎** que abre su editor.
- El polígono es un **borrador** (`UiApp::poligono_borrador: Option<BorradorPoligono>`) mientras se dibuja: no entra en `ProjectData` ni en el historial. En la lista de Formas aparece como fila fantasma con la etiqueta «borrador».
- Lienzo 2D con cuadrícula e imán (`poligono_ajuste`, por defecto 0.25): clic izquierdo añade un vértice; clic en el primero (o botón «Cerrar contorno») cierra; clic derecho borra el último; arrastrar un vértice lo mueve. En el editor de un polígono ya creado se puede seguir añadiendo, borrando y moviendo vértices.
- El lienzo trabaja en **coordenadas del mundo**: la vista se centra en el polígono al abrirlo (`UiApp::poligono_centro`), pero la cuadrícula y el imán van sobre múltiplos del mundo. Al confirmar no se recentra la vista, así que los vértices y la cuadrícula se quedan exactamente donde estaban.
- Al confirmar («Listo») se valida el contorno (mínimo 3 puntos, área > 0, sin lados cruzados), se centra en su rectángulo envolvente y se crea `FormaData::nuevo_poligono`. La posición de la forma es ese centro: queda donde se dibujó, pero gira sobre su propio eje. Los puntos se guardan relativos al centro.
- El grosor (`poligono_profundidad`) se reparte simétrico entre `-grosor/2` y `+grosor/2`. Con grosor **0** el contorno es un **plano** de una sola cara que se ve por los dos lados (no tiene tapas ni lados). La **escala** (`poligono_escala`, 1.0 por defecto) multiplica el contorno al generar la malla; el editor 2D lo muestra a tamaño real y al guardar lo devuelve a su tamaño base, así que se puede agrandar o encoger sin perder los puntos. Las caras pintables son **2 tapas + un lado por arista = N+2**, o **1** si es plano; `FormaData::num_caras()` y `refrescar_poligono()` ajustan `pixeles` y `cara_sel` al cambiar el contorno o el grosor sin borrar lo ya pintado.
- Geometría en `simplified-geometry`: `contorno_valido`, `normalizar_contorno`, `limpiar_contorno`, `centro_contorno`, `triangular_contorno` (ear clipping) y `mallas_poligono` (2 tapas + N lados). Se integra en `mallas_forma`, así que el visor y el GLB funcionan sin rutas especiales.
- El sólido 3D solo aparece al confirmar; no hay vista previa 3D en vivo mientras se dibuja. Solo lowpoly: sin curvas, redondeos ni chaflanes.

## UI - Pestaña Avanzado
- Selector de resolución: 8×8, 16×16, 32×32
- Editor de colores de la paleta (8 colores editables)
- Selector de color de relleno (usado por "Limpiar cara")
- Scroll vertical en todas las pestañas

## UI - Pestaña Proyecto
- **Guardar** abre un diálogo de archivos propio (egui) para elegir carpeta y nombre; por defecto empieza en la carpeta del proyecto actual o en `simplified_proyectos/`. Solo muestra carpetas y archivos `.glb`; si el archivo ya existe pide confirmación antes de reemplazarlo. Escribe un solo `.glb` con mallas, texturas embebidas y el estado del editor en `extras`.
- **Cargar** abre el mismo diálogo en modo abrir (también se puede hacer doble clic en un `.glb`).
- El campo de nombre del proyecto se usa como nombre inicial del diálogo; al guardar se actualiza con el nombre real del archivo.
- "Guardar cambios" sobrescribe el mismo `.glb` sin preguntar.
- Ocultar es temporal: el archivo se guarda con todas las formas visibles mediante `proyecto_para_guardar` (la copia, no el estado vivo) y al abrir se llama a `hacer_visible_todo`, así que `oculta` nunca se persiste.
- Autosave: si hay un proyecto ya guardado (`project_path`), EL autoguardado está activo (`autosave_activo`, por defecto desactivado, con toggle ON/OFF en la pestaña Proyecto) y `state.dirty` hace un cambio, se exporta automáticamente tras un debounce de 1.5s (se detecta el flanco de `dirty` con `prev_dirty`; campos `autosave_pend`/`autosave_start`/`prev_dirty` en `UiApp`). Abrir un proyecto no marca `dirty`, así que no se reescribe solo.
- Lista de proyectos guardados de `simplified_proyectos/` (solo archivos `.glb`), como atajo además del diálogo.
- Los proyectos antiguos (carpeta JSON+PNG+OBJ+MTL) ya no se listan ni se cargan

## Atajos
- Teclas 1-8: seleccionar color de paleta al instante

## Tooltips
- **Actualmente desactivados/eliminados** (se reañadirán después): no hay `on_hover_text` ni configuración de `tooltip_delay`
- Si se reañaden: usar `Response::on_hover_text` (posiciona relativo al widget; para widgets grandes usar `on_hover_text_at_pointer` para que aparezca bajo el cursor), configurar `ctx.style_mut(|s| s.interaction.tooltip_delay = 1.0)` y `show_tooltips_only_when_still = false` (el default true cancela los globos con micro-movimientos del ratón), y añadir claves `_tip` en `Texts`/`TEXTS` (es/en/fr)
- El visor 3D ya vive dentro de la misma ventana que el editor, pero el `PaintCallback` es un rectángulo pintado con OpenGL: no es un widget egui, así que no puede llevar tooltips ni hover propios

## Visualización 3D
- **Ejes del origen**: tres líneas fijas en el mundo (no les afecta la transformación de la escena) que van de `-LARGO_EJES` a `+LARGO_EJES` (`1.5`) sobre X, Y y Z. Colores estándar: **X rojo, Y verde, Z azul**. Se dibujan con `ProgramaEjes` (shader propio con color por vértice) y prueba de profundidad, así que el cubo las tapa donde está delante. El generador `vertices_ejes()` es una función pura con test.
- La forma activa se dibuja con bordes cian `[0,1,1]`
- La cara seleccionada de la forma activa tiene bordes blancos `[1,1,1]`
- Las formas inactivas tienen bordes negros `[0,0,0]`
- Cada forma tiene su propio grupo en el grafo de escena con traslación individual
- Al cambiar parámetros, las mallas se reconstruyen (old nodes se desvinculan con `unlink()`)

## Materiales
- `MaterialTipo` enum: Plastico, Metal, Mate, Espejo (campo `material` en `FormaData`; por defecto `Plastico`)
- Selector en la pestaña Forma (selectable_labels); al cambiar se setea `shape_dirty` para reconstruir (re-asigna material)
- Reflectividad por material en el GLB: `MaterialTipo::factor_pgr() -> (metallic, roughness)`: plástico (0.0,0.7), metal (1.0,0.4), mate (0.0,1.0), espejo (1.0,0.05) → escrito en `pbrMetallicRoughness`
- Viewport: `simplified-materials` expone los shaders GLSL 330 (`PBR_VERTEX_SRC`, `PBR_FRAGMENT_SRC`, `CIELO_VERTEX_SRC`, `CIELO_FRAGMENT_SRC`) y `parametros(tipo, transparencia)`. `simplified-render` compila esos shaders con `glow` y pasa los parámetros como uniforms; no hay ventana ni material de kiss3d
- El shader custom (`PBR_VERTEX_SRC`/`PBR_FRAGMENT_SRC` embebidos como string const) añade 3 uniforms: `u_spec` (cobertura especular), `u_shine` (brillo/exponente) y `u_mirror` (fuerza de un reflejo "falso de cielo" vía fresnel ~pow(1-ndv,3) muestreando un gradiente de cielo en `normal.y`). La textura se modula y se mezcla con ese cielo
- Parámetros por material: plástico (0.35, 24, 0.08), metal (0.42, 90, 0.5), mate (0.04, 2, 0.0), espejo (0.35, 300, 0.85). Orden de reflectividad: mate < plástico < metal < espejo (espejo con el fresnel más fuerte y brillo más agudo)
- La malla usa 3 atributos por vértice (posición, normal, UV). La superficie y los bordes de selección se dibujan con el mismo programa: `u_lineas = 0` sombrea la textura, `u_lineas = 1` pinta un color plano para las aristas
- Transparencia: `FormaData.transparencia: f32` (0 opaco a 1). `parametros()` lo convierte en `alfa`, con mínimo 0.15 para no perder la forma. `separar_para_dibujo()` deja primero las opacas (escriben profundidad) y después las transparentes (`alfa < 0.999`) ordenadas de atrás hacia delante, con blending (`SRC_ALPHA, ONE_MINUS_SRC_ALPHA`) y **sin escribir profundidad** para que no se tapen entre ellas; los bordes se pintan sin blending para que queden nítidos
- Export GLB: si `transparencia>0` se añade `baseColorFactor:[1,1,1,1-transp]` y `alphaMode:"BLEND"` al material

## Arquitectura
- `FormaTipo` enum (en `simplified-core`): Cubo, Cuboide, PirCuadrada, Esfera, Cilindro, Cono, Capsula, Plano, Poligono
- `FormaData` struct (en `simplified-core`): id estable, nombre, tipo, posición [x,y,z], parámetros por tipo (`segmentos` compartido por esfera/cilindro/cono/cápsula, `esfera_radio`, `cilindro_radio/alto`, `cono_radio/alto`, `capsula_ancho/alto`, `plano_ancho/alto`, `poligono_puntos`/`poligono_profundidad`/`poligono_escala`), vértices/derivados, pixeles por cara, cara_sel, `material`. `num_caras()`/`refrescar_poligono()` mantienen las N+2 caras del polígono sincronizadas con su contorno (1 si `poligono_plano()`: grosor 0)
- `SharedState` con `formas: Vec<FormaData>`, `forma_activa: usize`, `shape_dirty: bool`, `grupos: Vec<GrupoData>`
- Grupos: `FormaData.grupo: Option<usize>`; el visor calcula `modelo = grupo * forma` para cada forma, así que los grupos no necesitan nodos propios
- **Un solo hilo** (el de eframe). El estado va en `Arc<Mutex<SharedState>>` porque el callback de pintado de `egui_glow` necesita `Send + Sync`; el renderer va en `Arc<Mutex<Renderer>>` por el mismo motivo
- Cada frame: `sincronizar_visor()` sube mallas/texturas/plan de dibujo y luego `egui::PaintCallback` llama a `Renderer::dibujar()` con el `glow::Context` que entrega `painter.gl()`
- `Renderer` **no** guarda el `Arc<glow::Context>` (ese tipo no es `Send + Sync`); guarda solo los handles de OpenGL y recibe `&glow::Context` en cada llamada. `UiApp.gl` es una copia solo para pasársela a `sincronizar`/`destruir`
- Las texturas 3D se voltean verticalmente al subirse a GPU (`voltear_vertical`) para corregir coordenadas Y (UI top-left → OpenGL bottom-left)
- Al cambiar resolución se redimensionan los píxeles
- Exportación GLB: `simplified_io::exportar_glb(&ProjectData, &Path)` (antes recibía `SharedState`; la app lo empaqueta con `SharedState::a_proyecto()`). Cada forma = un nodo (translation + rotation, cuaternión = `from_euler_angles` de nalgebra); cubo/cuboide/pirámide = un primitive por cara con su material/textura; esfera/cápsula/plano = un primitive por malla; cilindro y cono = un primitive por cara (tapa/base/lados) con su textura; el polígono = un primitive por tapa/lado usando `mallas_forma` (nunca caras de más de 4 vértices); el plano usa `doubleSided: true`
- Exportación GLB y grupos: si `grupo.exportar_como_grupo` está encendido, cada grupo = un nodo con `translation`/`rotation`/`scale` y `children` = nodos de sus formas; las formas sin grupo cuelgan de la raíz. Si está apagado, no se crea nodo de grupo: `transformar_forma_en_grupo()` hornea la transformación del grupo en cada forma y todas cuelgan de la raíz como objetos separados. Las formas ocultas se exportan visibles porque `oculta` no se persiste: al guardar se llama a `hacer_visible_todo`
- Mallas por procedimiento (`MallaDatos` con pos/uvs/normals/indices): viven en el crate `crates/simplified-geometry` (`malla_esfera`, `malla_capsula`, `malla_plano`, `mallas_cilindro` (6 caras), `mallas_cono` (5 caras), `mallas_poligono` (2 tapas + N lados)); el crate no tiene dependencias y lleva sus propios tests. `default_shape_data`, `face_count`, `crear_pixeles`, `malla_forma` y `mallas_forma` viven en `simplified-core` (dependen de `FormaTipo`/`FormaData`); los polos de esfera y cápsula usan abanicos de triángulos (sin triángulos degenerados); las normales laterales del cono son `[alto/slant, radio/slant]` rotadas; los triángulos quedan con winding hacia afuera (CCW desde fuera) para el backface culling del visor (`push_cuad` usa la diagonal `[a,c,b,c,d,b]`)
- Orientación de UV vertical consistente: v=0 abajo, v=1 arriba (cilindro/cono/plano/esfera/cápsula); las UV de las tapas/base usan proyección circular `[0.5+0.5cos, 0.5+0.5sin]`
- El fondo ya no es una sky dome: es un triángulo grande sin VBO (`gl_VertexID`) con un degradado vertical suave (`CIELO_*_SRC`)
- `GpuMalla::crear` empaqueta cada vértice como `[px,py,pz, nx,ny,nz, u,v]` (8 floats) en un VBO y guarda dos EBO: uno de triángulos y otro de líneas (sin la diagonal de los quads)
- Texturas embebidas como PNG en el chunk BIN; las imágenes NO se voltean (convención glTF: v=0 arriba)
- El estado editable completo (`ProjectData` con `formas`/pixeles) viaja en `extras` del GLB para poder reabrir y editar
- Formato GLB v2: header 12B + chunk JSON (padding espacios) + chunk BIN (padding ceros); índices u32, componentes f32; el length total del header debe ser `as u32`
- Test `roundtrip_glb` (en `simplified-io`) verifica exportar→importar y validez del header; `mallas_validas` (en `simplified-core`) verifica índices, normales unitarias y sin triángulos degenerados; `exportar_grupos_como_jerarquia` (en `simplified-io`) comprueba que los grupos salen como nodos con `children`; `proyecto_se_abre_todo_visible` (en la app) que un proyecto se abre sin formas ocultas; `redimensionar_escala_proporcional` (en `simplified-core`) que 8↔16↔32 escala la textura sin deformarla

## Dependencias
egui = "0.28", eframe = "0.28" (con `glow`), `egui_glow = "0.28"`, `glow = "0.13"`, `nalgebra` (matrices del visor), `image = "0.24"`, serde, serde_json; crates internos por ruta: `simplified-core` (datos + serde), `simplified-geometry` (sin dependencias externas), `simplified-io` (image + serde_json), `simplified-materials` (solo simplified-core), `simplified-render` (glow + bytemuck + nalgebra + core + geometry + materials), `simplified-ui` (egui + io). **kiss3d ya no se usa en ningún crate**

## Correcciones recientes (dic 2026)
- **Icono**: eliminado. `main()` apuntaba a `Icono/Simplified3D.png` (inexistente) y además tenía `run_native(...)` sin `;` y `hilo_3d.ok()` (método inexistente): el proyecto no compilaba.
- **Nombre**: paquete `modelador3d` → `simplified`, luego `simplified-modeler`; el binario sigue siendo `target/debug/simplified`.
- **Proyectos**: `simplified_ui::carpeta_proyectos()` = raíz del repo + `simplified_proyectos` (la ruta se normaliza con `canonicalize` para que el diálogo de archivos suba de carpeta sin quedarse atrapado en los `..`); ya no se usa el Escritorio. La carpeta `simplified_proyectos/` está en `.gitignore`.
- **Ocultar**: `oculta` no se persiste; `hacer_visible_todo()` se llama al guardar (manual y autosave) y en `aplicar_proyecto`.
- **Lienzo**: el pintado exige botón izquierdo (`pointer.primary_down()`); el clic derecho solo usa el gotero (antes pintaba y luego copiaba el color recién pintado).
- **Resolución**: `redimensionar_pixeles` escala proporcionalmente (vecino más cercano) en vez de recortar/estirar la esquina; al cambiar resolución el hilo 3D recrea las texturas de **todas** las formas (antes solo la activa, dejando el resto con textura de tamaño viejo).
- **Texturas al pintar**: se hace `tex_sub_image2d` sobre la textura existente para todos los tipos (antes esfera/cápsula/plano creaban una textura nueva por fotograma, fugando memoria).
- **Limpieza**: eliminado `colores_ini` (código muerto); la etiqueta "Nombre:" usa la traducción (`self.tx().nombre`).
- **Limpieza de código (2ª pasada)**: `cargo fmt` en todo el archivo; `ui_forma` deduplicado con `param_f32()` y `param_segmentos()` (una fila de parámetro en vez de copiarla para cada tipo); selector de material en bucle; eliminados los campos muertos `activa_dirty` y `nuevo_tex_size` (se escribían pero nunca se leían); `cargo clippy` sin avisos; mapa del archivo en la cabecera (`//!`) y banners de sección para Geometría y Persistencia.
- **Limpieza de código (3ª pasada)**: las filas de posición, rotación y escala se comparten en `ui_posicion`/`ui_rotacion`/`ui_escala` (usadas por formas, grupos y planos); `paso_un_decimal`/`paso_dos_decimales` centralizan el redondeo de los botones − / +; `muestra_color`, `rellenar_pixeles` y `color_de_forma` quitan copias en las listas; `repartir_capas` unifica el reparto de Z de `reapilar_capas` y `mover_capa`; `ui_lista_planos` se divide en `ui_datos_plano` y `ui_capas_plano`, y los botones de capa usan el enum `AccionCapa` en vez de siete `Option`. Sin cambios de comportamiento (88 tests, clippy y fmt en verde).

## Plan del ecosistema Simplified (decidido, en ejecución)
- Un solo repositorio (monorepo) con un **workspace** de Cargo y dos aplicaciones.
- Crates previstos: `simplified-core`, `simplified-geometry`, `simplified-render`, `simplified-materials`, `simplified-io`, `simplified-animation`; apps `simplified-modeler` (la actual) y `simplified-animator` (futura).
- Regla: `core` y `geometry` no dependen de egui ni de OpenGL (solo datos y funciones puras) para que ambas apps los compartan.
- Animación **por huesos** (rig + skinning), exportable en glTF (`skins` + `animations`), con animaciones prefabricadas como modo fácil.
- Lo avanzado es siempre "ignorable": oculto por defecto, pero el dato se guarda.
- Migración incremental: primero mover (workspace), después extraer crates, sin reescribir; cada fase termina con `cargo test` en verde.
- Próximo paso técnico pendiente: decidir cómo conviven el pintado por cara (actual) y los pesos de huesos por vértice (animación) antes de empezar `simplified-animation`.

## Fase 1 completada: workspace
- `Cargo.toml` de la raíz: `[workspace] resolver = "3"`, `members = ["apps/simplified-modeler"]`, `default-members = ["apps/simplified-modeler"]`.
- Movido con `git mv` (conserva historial): `src/` → `apps/simplified-modeler/src/` y `Cargo.toml` → `apps/simplified-modeler/Cargo.toml`.
- `apps/simplified-modeler/Cargo.toml`: paquete renombrado a `simplified-modeler`, con `[[bin]] name = "simplified"` para no cambiar la ruta del ejecutable.
- `proyectos_dir()` sube dos niveles (`CARGO_MANIFEST_DIR/../..`) para seguir usando `Simplified/simplified_proyectos`; `mi_proyecto.glb` y `prueba.glb` siguen ahí.
- Sin cambios de lógica: build, clippy (0 avisos) y los 6 tests pasan desde la raíz.
- Las carpetas `crates/` y `apps/simplified-animator/` **no** se crean vacías: cada crate nacerá con contenido real en su fase.

## Fase 2 completada: simplified-geometry
- Nuevo crate `crates/simplified-geometry` (lib, **cero dependencias**: ni egui, ni kiss3d, ni nalgebra, ni serde).
- Movidos tal cual desde `main.rs`: `MallaDatos` (campos `pub`), `push_cuad` (privado), `malla_esfera`, `mallas_cilindro`, `mallas_cono`, `malla_capsula`, `malla_plano`.
- La app los importa con `use simplified_geometry::{...}` y añade la dependencia por ruta en `apps/simplified-modeler/Cargo.toml`.
- Se quedan en la app (dependen de tipos del proyecto): `default_shape_data`, `face_count`, `crear_pixeles`, `malla_forma`, `mallas_forma`. Pasaron a `simplified-core` en la fase 3.
- Tests nuevos del crate (4): `todas_las_mallas_son_validas` (índices en rango, normales unitarias, UVs en [0,1], sin triángulos degenerados, para seg = 3/4/8/24/64), `numero_de_caras_por_tipo` (6 cilindro / 5 cono), `la_esfera_respeta_el_radio`, `el_plano_va_de_menos_a_mas`.
- `main.rs` bajó de 3.767 a ~3.490 líneas; la geometría quedó en 392 líneas con documentación y tests propios.

## Fase 3 completada: simplified-core
- Nuevo crate `crates/simplified-core` (lib) con el **modelo de datos** y las operaciones puras. Depende de `simplified-geometry` y de `serde` (derive); no depende de egui, eframe ni kiss3d.
- Movidos tal cual desde `main.rs` (comprobado que los cuerpos son idénticos, ignorando `pub` y formato): `FormaTipo`, `GrupoData`, `MaterialTipo` (+ `factor_pgr`), `FormaData` (+ `new`/`actualizar_vertices`), `default_shape_data`, `face_count`, `crear_pixeles`, `malla_forma`, `mallas_forma`, `redimensionar_pixeles`.
- Todos los campos de `FormaData`/`GrupoData` y las funciones son `pub`; `GrupoData` implementa `Default` y `new()` delega en él (sugerencia de clippy).
- La app importa con `use simplified_core::{...}`; de geometría solo necesita `MallaDatos` y `malla_esfera` (sky dome).
- `SharedState` se queda en la app: es estado de la interfaz (dirty, mensaje, paleta, proyecto abierto), no modelo de datos.
- Tests movidos al crate: `redimensionar_escala_proporcional` y `mallas_validas`; nuevos: `crear_pixeles_rellena_todo`, `el_cubo_tiene_seis_caras_y_ocho_vertices`, `cambiar_la_escala_regenera_el_cubo`.
- `main.rs` bajó de ~3.487 a ~3.090 líneas; `simplified-core` son 455 líneas documentadas y probadas.

## Fase 4 completada: simplified-io y simplified-materials
- **`crates/simplified-io`**: todo el formato `.glb`. Contiene `ProjectData` (con campos `pub`), `sanitize_filename`, `exportar_glb`, `importar_glb` y los ayudantes privados (`align4`, `push_buffer_view`, `push_accessor`, `add_png_image`, `add_material_gltf`, `normal_de_cara`, `euler_a_quaternion`, `add_primitive_gltf`). Depende de `simplified-core`, `image` y `serde_json`; no conoce la interfaz.
- **Cambio de firma**: `exportar_glb(&ProjectData, &Path)` ya no recibe `SharedState` (el crate no debe conocer el estado de la app). La app lo empaqueta con `SharedState::a_proyecto()`, que clona formas, grupos, paleta, `fill_color`, `forma_activa` y `tex_size`.
- **`crates/simplified-materials`**: los shaders GLSL y `parametros()`. Depende solo de `simplified-core`; no conoce la interfaz ni el `.glb`.
- Se quedan en la app: `SharedState`, `proyectos_dir`, `listar_proyectos` (saben qué carpeta usa el modelador), `hacer_visible_todo` y `aplicar_proyecto` (reglas de la interfaz al abrir un proyecto).
- Tests: `roundtrip_glb`, `exportar_grupos_como_jerarquia` y `quaternion_es_unidad` se mudaron a `simplified-io` (adaptados a `ProjectData`); nuevos `rechaza_archivos_que_no_son_proyectos` y `sanitiza_nombres_de_archivo`. La app conserva `proyecto_se_abre_todo_visible`.
- Verificación desde la raíz: build OK, clippy --workspace 0 avisos, **15 tests** en verde (5 core + 4 geometry + 5 io + 1 app). `simplified-materials` no tiene tests propios porque necesita contexto OpenGL (se prueba abriendo la app).
- `main.rs` baja de ~3.090 a **~2.175 líneas**. Código de bibliotecas: core 455, geometry 392, io 648, materials 335.
- Mapa de dependencias final de esta fase:
  `app → core → geometry`; `app → io → core`; `app → materials → core`; la app también usa `geometry` (`MallaDatos`, `malla_esfera`).

## Fase 4b completada: simplified-render
> **Histórico**: esta fase describía el renderer sobre kiss3d; la Fase 5 lo reemplazó por OpenGL directo (`glow`). Se conserva como registro.
- **`crates/simplified-render`**: el dibujo de la escena sobre kiss3d. Contiene `crear_textura` y `subir_textura` (subida de píxeles a la GPU con filtrado `NEAREST`), `mesh_desde_datos` y `crear_mesh_cara` (conversión de `MallaDatos`/caras al `Mesh` de kiss3d), `ShapeGroup` (nodo + nodos hijos + texturas), `rebuild_shapes` y `agregar_cielo` (cúpula de fondo).
- **Cambio de firma**: `rebuild_shapes(formas: &[FormaData], grupos: &[GrupoData], tex_size: usize, root: &mut SceneNode)` ya no recibe `SharedState` (mismo criterio que `exportar_glb` en la fase 4). La app le pasa los datos y sigue siendo dueña de los flags `shape_dirty`/`res_dirty`/`dirty`.
- Depende de `kiss3d`, `image`, `simplified-core`, `simplified-geometry` y `simplified-materials`; no conoce la interfaz ni el `.glb`.
- Se quedan en la app: `usar_kiss3d` (ventana, cámara `ArcBall`, atajos de teclado, bucle de render), la sincronización por frame de transforms/visibilidad/bordes de selección, y los bucles que responden a `res_dirty` y `dirty` (recrear y subir texturas), porque dependen de los flags de la app.
- Movido sin reescribir: cuerpos de `crear_textura`, `subir_textura`, `mesh_desde_datos`, `crear_mesh_cara`, `rebuild_shapes` y el bloque del cielo son idénticos a los anteriores (comprobado ignorando `pub`, imports y `state`→parámetros).
- Tests nuevos del crate (3, no necesitan OpenGL porque crear un `Mesh` solo reserva datos en RAM): `cara_triangular_tiene_tres_vertices`, `cara_cuadrada_tiene_cuatro_vertices` y `mesh_desde_datos_conserva_los_vertices`.
- Verificación desde la raíz: build OK, clippy --workspace 0 avisos, **18 tests** en verde (5 core + 4 geometry + 5 io + 3 render + 1 app).
- `main.rs` baja de ~2.175 a **~1.939 líneas**. Código de bibliotecas: core 455, geometry 392, io 648, materials 335, render 323.
- Mapa de dependencias final: `app → {core, io, render}`; `io → core`; `render → {core, geometry, materials}`; `materials → core`; `core → geometry`. El animador podrá dibujar su escena con `simplified-render` y poner sus propios controles encima.

## Correcciones pequeñas (antes del animador)
- **Confirmación al borrar**: el botón `X` de formas y grupos ya no borra al instante. Abre una ventana centrada («¿Seguro que quieres borrar «nombre»?» + Borrar/Cancelar). Desde la papelera esta confirmación se puede desactivar (ver «Papelera» al final). El estado vive en `UiApp::borrado_pendiente: Option<BorradoPendiente>` (`Forma(idx)` / `Grupo(idx)`); al confirmar se reindexan `forma_activa`/`grupo_activo` igual que antes y se marcan `shape_dirty` + `dirty`.
- **Etiqueta de idioma traducida**: `"Language:"` pasó a ser el campo `Texts::idioma` (Idioma / Language / Langue). Se añadieron también `confirmar_borrado`, `seguro_borrar`, `borrar` y `cancelar` a las tres tablas de textos.
- **Carrera de texturas resuelta**: `FormaData.revision: u64` (en `simplified-core`, con `#[serde(skip)]`, no se guarda en el `.glb`) sube cada vez que cambian los píxeles mediante `SharedState::marcar_pixeles()`. `ShapeGroup.revision` (en `simplified-render`) guarda la versión que hay en la GPU; el bucle del visor sube las texturas de **cada** forma cuya revisión no coincida, no solo la activa. Así, pintar la forma A y cambiar a B en el mismo frame ya no puede subir los píxeles de A a la textura de B. Al recrear texturas por cambio de resolución se sincroniza `sg.revision`.
- **Autoguardado**: añadir, copiar y borrar formas (y borrar grupos) ahora marcan `dirty`, así que también disparan el autoguardado; antes solo marcaban `shape_dirty` y esos cambios no se guardaban solos.
- Tests nuevos: `la_revision_es_interna_y_no_se_guarda` (core) y `pintar_sube_la_revision_de_la_forma_activa` (app). Total **20 tests** (6 core + 4 geometry + 5 io + 3 render + 2 app).
- Pendiente conocido y prioritario: `simplified_proyectos/mi_proyecto.glb` no podía abrirse (error `missing field segmentos`); **resuelto** con el sistema de versión + migración de proyectos (ver la sección siguiente).

## Deshacer / rehacer
- Implementado con **fotos completas** del documento (`ProjectData` clonado), no con diferencias por acción. Es lo más simple y lo más difícil de romper; el límite es `LIMITE_HISTORIAL = 50` fotos.
- Estado en `UiApp`: `historial: Vec<ProjectData>`, `historial_pos`, `huella_vista`, `cambio_pendiente`, `ultimo_cambio`. Los snapshots incluyen formas (con píxeles), grupos, paleta, color de relleno, resolución y forma activa; **no** incluyen el nombre del proyecto ni la ruta.
- Cambios detectados con `SharedState::huella()`, un hash barato de todos los campos editables. Para los píxeles no recorre la imagen: usa `FormaData::revision`, que sube al pintar/rellenar. Regla: cualquier código nuevo que toque píxeles debe llamar a `marcar_pixeles()` (o subir la revisión) para que el historial y el visor lo noten.
- Las acciones se agrupan por tiempo: `actualizar_historial(now)` cierra la acción cuando pasan **0,5 s sin cambios**. Así un trazo de pincel o un arrastre de slider es **un solo** paso de deshacer, no cientos de pasos por frame.
- `deshacer()` cierra primero la acción pendiente y luego retrocede; `rehacer()` hace lo mismo (una edición nueva invalida la rama de rehacer). `restaurar()` aplica el snapshot, marca `shape_dirty` + `res_dirty` (para que el visor reconstruya mallas y texturas) y ajusta `grupo_activo`.
- Abrir un proyecto llama a `reiniciar_historial()`: el estado cargado pasa a ser la foto inicial.
- Guardar ya **no** llama a `hacer_visible_todo` sobre el estado vivo. `proyecto_para_guardar(&state)` clona el proyecto y pone `oculta = false` solo en la copia; así guardar/autoguardar no cambia lo que se ve ni ensucia el historial. `hacer_visible_todo` queda solo para `aplicar_proyecto`.
- Tests: `deshacer_y_rehacer_recuperan_posicion_y_pixeles`, `deshacer_cierra_la_accion_pendiente` y `guardar_no_cambia_la_visibilidad_en_vivo`. Total **23 tests** (6 core + 4 geometry + 5 io + 3 render + 5 app).
- Limitación conocida: las fotos completas ocupan memoria (cada una incluye todos los píxeles); con proyectos muy grandes y 50 pasos puede notarse. Si hiciera falta, se puede bajar el límite o pasar a diferencias por acción más adelante.

## Versión y migración de proyectos
- **Formato versionado**: `ProjectData.version_proyecto: u32` viaja dentro de `extras` (no en un chunk aparte). `VERSION_PROYECTO` vive en `simplified-io` y hoy vale **9**. Los archivos anteriores a este cambio no tienen el campo y se leen como versión **0**.
- **Migración antes de convertir**: `importar_glb` no deserializa directamente a `ProjectData`. Primero clona el `extras` como `serde_json::Value` y llama a `migrar_extras`, que trabaja con el JSON en crudo (los nombres de campo pueden haber cambiado), y solo después hace `serde_json::from_value`. Así los errores de campos nuevos no dependen de `#[serde(default)]` disperso por todas las estructuras.
- **Paso 0 → 1**:
  - Renombra `esfera_segmentos` → `segmentos` (nombre antiguo del mismo dato).
  - Rellena con los valores de `FormaData::new` los campos que faltan en cada forma (`material`, `transparencia`, `grupo`, `bloqueada`, `oculta`, `segmentos`, parámetros de cilindro/cono/cápsula/plano, etc.). No se duplican números: se serializa una forma nueva y se copian solo las claves ausentes.
  - Añade valores por defecto de nivel superior si faltan (`forma_activa`, `tex_size`, `paleta`, `fill_color`, `grupos`).
  - Escribe `version_proyecto = 1`.
- **Paso 1 → 2**: añade `papelera: []` si falta (los proyectos guardados antes de la papelera no la tienen).
- **Paso 2 → 3**: añade `exportar_como_grupo: true` a cada grupo que no lo tenga (los grupos antiguos se exportaban como nodo padre, así que el valor correcto es `true`).
- **Paso 3 → 4**: añade `poligono_puntos` (un cuadrado de 1×1) y `poligono_profundidad` (1.0) a las formas que no los tengan. El bucle genérico de campos de `FormaData::new` ya los rellena; el paso queda documentado para que la migración sea explícita.
- **Paso 4 → 5**: añade `poligono_escala: 1.0` a las formas antiguas. Otra vez lo rellena el bucle genérico con los valores de `FormaData::new`.
- **Paso 5 → 6**: añade `es_plano: false` a cada grupo que no lo tenga (los planos 2D se añadieron en la versión 6).
- **Paso 6 → 7**: añade `id` a formas y grupos, `siguiente_id: 1`, `rig: {}` y `animaciones: []`. Después de deserializar, `ProjectData::normalizar_ids()` conserva los ids válidos y reparte ids nuevos a los que estén a cero o repetidos (también dentro de la papelera); deja `siguiente_id` por encima del id más alto. `importar_glb` y `aplicar_proyecto` llaman a esta función, así ningún archivo antiguo ni retocado a mano puede dejar ids duplicados.
- **Paso 7 → 8**: añade la lista de huesos dentro del rig. Un archivo v7 trae `rig: {}`, así que se completan `huesos: []` y `siguiente_id: 1`; después de deserializar, `RigData::normalizar_ids()` reparte ids únicos a los huesos que vengan sin id o repetidos. El contador de huesos es independiente del de formas y grupos.
- **Paso 8 → 9**: añade `rig.reposo: []`, la pose de reposo (bind) que usa la deformación rígida. Después de deserializar, `RigData::normalizar_ids()` llama a `asegurar_reposo`, que completa cada hueso con su pose actual; un archivo v8 se abre sin deformarse. La papelera, las formas y los grupos no cambian.
- **Regla para el futuro**: cualquier campo nuevo o renombrado en `ProjectData`, `FormaData` o `GrupoData` debe subir `VERSION_PROYECTO` y añadir su paso en `migrar_extras`. Un archivo con versión mayor que la actual se rechaza con un mensaje claro («se guardó con una versión más nueva… actualiza el programa») en vez de intentar leerlo a medias.
- **Copia de seguridad**: `importar_glb` marca `ProjectData.migrado_desde` (campo `#[serde(skip)]`, no se guarda) cuando hubo migración. La app lo pasa a `SharedState.migrado_sin_convertir`. La primera vez que se guarde ese proyecto, `guardar_proyecto` llama a `copia_de_seguridad(path)`, que crea `archivo.glb.bak` solo si no existe, y después escribe el archivo nuevo. Así el original queda intacto aunque la migración tenga algún fallo.
- **Sello de versión al guardar**: `exportar_glb` escribe siempre `extras.version_proyecto = VERSION_PROYECTO`, aunque quien construya el `ProjectData` se olvide de ponerlo. `ruta_copia_de_seguridad` centraliza el nombre `.bak`.
- **Abrir no guarda**: `aplicar_proyecto` ya no marca `dirty = true`. Antes, abrir un proyecto armaba el autoguardado y lo reescribía a los 1,5 s sin que el usuario tocara nada; ahora la escena se reconstruye con `shape_dirty`/`res_dirty` y el autoguardado solo se arma con una edición real.
- **Verificado con los archivos reales** (solo lectura): `mi_proyecto.glb` (v0, 1 cubo, sin `material`/`segmentos`/`grupos`) se abre y se vuelve a guardar correctamente; `prueba.glb` (v0 con todos los campos) también, conservando 2 formas y 1 grupo. Ninguno se modificó.
- Tests nuevos en `simplified-io`: `migra_un_proyecto_antiguo_sin_perder_datos`, `un_proyecto_actual_no_se_marca_como_migrado`, `rechaza_proyectos_de_una_version_futura` y `la_copia_de_seguridad_se_crea_una_sola_vez`. Total **27 tests** (6 core + 4 geometry + 9 io + 3 render + 5 app), clippy 0 avisos.

## Diálogo de archivos (guardar / abrir)
- Implementado **dentro de la app con egui**, sin dependencias nuevas ni programas externos. En Linux no hace falta GTK ni `xdg-desktop-portal`, y sigue funcionando con `cargo build --offline`.
- Estado en `UiApp::dialogo: Option<DialogoArchivo>`. `DialogoArchivo` guarda el modo (`Abrir`/`Guardar`), la carpeta actual, la lista de entradas, el nombre escrito, la selección, si toca confirmar sobrescritura y el último error.
- `listar_para_dialogo` muestra **carpetas primero** y luego solo archivos `.glb` (sin distinguir mayúsculas), ordenados alfabéticamente; oculta los nombres que empiezan por punto. Se cachea la lista y solo se vuelve a leer al entrar o subir de carpeta (no cada frame).
- Navegación: botón `..` para subir (deshabilitado en la raíz); clic en una carpeta entra; clic en un `.glb` lo selecciona. En modo abrir, doble clic abre directamente; en modo guardar, rellena el nombre.
- Guardar: `nombre_archivo_glb` recorta espacios, acepta `.glb` en mayúsculas o minúsculas sin duplicar la extensión, pasa el nombre por `sanitize_filename` (evita `/`, `..` y caracteres raros) y usa `mi_proyecto.glb` si queda vacío. Si el destino existe, el botón pasa a **Reemplazar** y muestra la pregunta; no sobrescribe al primer clic.
- Al guardar se actualizan `project_path` y `project_name`; al abrir se usa `cargar_proyecto`, el mismo camino que la lista de proyectos (mensaje de migración incluido).
- El diálogo se dibuja después del panel central con `mostrar_dialogo(ctx)`. Se saca de `self` con `.take()` mientras se dibuja para no pelearse con el préstamo mutable del resto de la app; si la acción falla, se vuelve a guardar y el error se muestra dentro del propio diálogo.
- Tests nuevos: `el_nombre_de_archivo_siempre_termina_en_glb`, `el_dialogo_lista_carpetas_y_solo_glb` y `el_dialogo_de_archivos_se_dibuja_sin_panicos` (este último dibuja con `egui::Context::default()` sin ventana real). Total **30 tests** (6 core + 4 geometry + 9 io + 3 render + 8 app), clippy 0 avisos.

## Papelera y confirmación al borrar
- Borrar una forma o un grupo ya **no destruye nada**: se mueve a `SharedState.papelera` (`Vec<ElementoPapelera>`, en `simplified-core`). El estado se guarda dentro del proyecto (`ProjectData.papelera`), así que sobrevive a cerrar y abrir.
- **48 horas**: cada elemento guarda `eliminada` (segundos Unix) y se descarta solo cuando pasan `SEGUNDOS_PAPELERA = 48*3600`. Funciones en `simplified-core`: `expirado`, `horas_restantes` y `limpiar_papelera`. Se limpia al abrir el proyecto, al guardar y cada frame en la pestaña Proyecto. Un reloj atrasado nunca borra de más (`saturating_sub`).
- **Confirmación opcional**: `Ajustes { confirmar_borrado }` (por defecto `true`) se guarda en `simplified_proyectos/ajustes.json`. Si está desactivada, el botón `X` mueve a la papelera directamente; si está activada, aparece la ventana de confirmación. En ambos casos acaba en la papelera.
- **Restaurar**: una forma vuelve al final de la escena y sin grupo (los índices pueden haber cambiado). Un grupo se recrea al final y se vuelven a enlazar por nombre solo las formas **sin grupo**, para no robarle miembros a otro grupo. Un grupo no borra a sus formas: al borrarlo, sus miembros quedan sueltos.
- La papelera aparece en la pestaña Proyecto con cada elemento, las horas que le quedan y un botón **Restaurar**; **Vaciar papelera** pide confirmación antes de borrar de verdad.
- Como la papelera y el borrado/restauración entran en `huella()`, deshacer/rehacer también los recupera.
- Tests: core (`la_papelera_expira_a_las_48_horas`, `las_horas_restantes_se_redondean_hacia_arriba`, `limpiar_la_papelera_quita_solo_lo_expirado`), io (`migra_un_proyecto_v1_a_la_papelera_vacia`, `la_papelera_expirada_no_sobrevive_al_abrir`, `los_ajustes_se_leen_y_se_guardan`), app (`borrar_mueve_a_la_papelera_y_restaurar_devuelve`, `restaurar_un_grupo_vuelve_a_enlazar_sus_miembros`, `sin_confirmacion_el_borrado_va_directo_a_la_papelera`, `la_pestana_proyecto_se_dibuja_con_papelera`). Total **49 tests** (9 core + 4 geometry + 14 io + 2 materials + 8 render + 12 app), clippy 0 avisos.

## Aspecto visual (tema oscuro con acento cian)
- El editor egui usa un tema **oscuro moderno con acento cian**. No se cambió la organización de pestañas ni de secciones: solo la piel (colores, tipografía, espacios, esquinas y jerarquía de botones).
- La paleta vive en constantes al principio de `apps/simplified-modeler/src/main.rs` (`FONDO`, `SUPERFICIE`, `ENTRADA`, `BORDE`, `TEXTO`, `TEXTO_SUAVE`, `ACENTO`, `ACENTO_OSCURO`, `PELIGRO`, `AVISO`). Para cambiar el tema se tocan esas constantes, no cada widget.
- `configurar_estilo(ctx)` se llama **una sola vez** al arrancar (dentro del cierre de `eframe::run_native`) y ajusta `egui::Visuals` (fondo, ventanas, selección, widgets), `Spacing` (7 px entre controles, botones de 30 px de alto, márgenes de ventana de 14 px) y los tamaños de texto. Las esquinas son redondeadas (8 px en widgets, 12 px en ventanas).
- **Tipografía**: se incrusta la variable **Inter** (`assets/InterVariable.ttf`) con `include_bytes!` y se pone primero en la familia proporcional; si falta un glifo, egui cae a las fuentes del sistema. La licencia SIL OFL está en `assets/Inter-LICENSE.txt`. No hace falta instalar nada ni descargar fuentes en tiempo de ejecución.
- La ventana del editor arranca en **440×720** (mínimo 360×500) para que quepan las filas de posición/rotación y las pestañas sin apretarse.
- Ayudantes reutilizables en `main.rs`: `encabezado()` (título con barra cian), `subencabezado()` (etiqueta pequeña gris para agrupar controles), `boton_primario()` (acción principal rellena de cian) y `boton_pestana()` (pestaña/opción: rellena si está activa, gris si no). Las pestañas principales, las subpestañas, los materiales, los idiomas, el tamaño de lienzo, el autoguardado y las caras usan `boton_pestana()` para que se vean como un mismo sistema.
- Los botones `−` y `+` de posición/rotación/parámetros son compactos (`btn_repeat()` reduce el ancho solo para textos de un carácter) y las filas de caras y de acciones del proyecto usan `horizontal_wrapped`, de modo que nada se corta si la ventana se estrecha.
- El lienzo de pintura se centra horizontalmente en el panel; antes quedaba pegado a la izquierda.
- Este cambio empezó siendo solo del **editor egui**; después el visor se integró en la misma ventana (ver «Fase 5»).
- Verificación tras el cambio visual: `cargo build`, `cargo clippy --workspace --all-targets` (0 avisos) y `cargo test --workspace` (**49 tests**) siguen pasando. Se revisó a ojo con capturas de las cuatro pestañas en X11.

## Fase 5 completada: una sola ventana (visor glow + editor flotante)
- **Decisión**: en vez de mantener dos ventanas nativas (kiss3d + eframe), el visor 3D se pinta **dentro** de la ventana de eframe. Así el editor y la escena viven en la misma ventana del sistema operativo, que era el objetivo.
- **Renderer nuevo** (`simplified-render`): habla OpenGL directamente con `glow`. Ya no depende de `kiss3d`. Piezas principales: `Renderer` (programa PBR, programa del cielo, caché de mallas/texturas y plan de dibujo), `Escena` (préstamo de `formas`/`grupos`/`tex_size`/forma activa), `RaizEscena` (transformación global de los atajos), `CamaraOrbital` (yaw/pitch/distancia), `GpuMalla`, `GpuTextura` y `PlanForma`.
- **Cámara orbital**: izquierdo gira, derecho/central desplaza, rueda acerca/aleja, doble clic restablece. Vista inicial `(3, 2.5, 3)` mirando al origen, igual que antes.
- **Dibujo**: cada frame `dibujar()` limpia color y profundidad, pinta el degradado de fondo con un triángulo sin VBO y luego las formas. Las transparentes van al final, de atrás hacia delante. Los bordes de selección usan un EBO de líneas que no incluye la diagonal de los quads.
- **Bug corregido (importante)**: `glClear` respeta la máscara de profundidad. Antes se apagaba `depth_mask` antes de limpiar, así que el buffer de profundidad no se limpiaba y, a partir del segundo fotograma, la prueba `LESS` descartaba todas las formas (el fondo sí se veía). Ahora se limpia con la máscara encendida y se apaga después, solo para el cielo.
- **Integración con egui**: el visor es un `egui::PaintCallback` que ocupa todo el `CentralPanel`. El callback usa `info.viewport_in_pixels()` y `painter.gl()`. `egui_glow::CallbackFn` exige `Send + Sync`; por eso el `Renderer` va en `Arc<Mutex<...>>` y nunca guarda el `Arc<glow::Context>` (ese tipo no cumple `Send + Sync`).
- **Editor flotante**: `egui::Window` con id `editor_flotante`, anclado a `RIGHT_TOP` con 8 px de margen, `default_width(420)`, altura ligada al alto de la ventana y `constrain(true)`. La ✕ lo oculta y queda un botón "Editor" arriba a la izquierda para recuperarlo. Los atajos de escena se ignoran cuando hay un campo de texto con foco.
- **Scroll interno**: las pestañas usan `ScrollArea` con `max_height = alto_ventana - 220` para que el panel nunca crezca más que la ventana. Sin ese límite, el `ScrollArea` medía su contenido con altura infinita en el primer frame y la ventana crecía fuera de la pantalla (se veía cortada por abajo).
- **Autoguardado**: `st.dirty` se **consume** al principio de cada `update` (se lee y se pone a `false`), en vez de que lo limpiara el viejo hilo de kiss3d. El flanco arma `autosave_pend` con su debounce de 1,5 s.
- **Limpieza**: eliminados `usar_kiss3d`, la ventana secundaria, el hilo de render y el `Drop` con limpieza de GPU. `UiApp::on_exit` llama a `renderer.destruir(gl)` mientras el contexto sigue vivo.
- **Verificación en X11** (pantalla 1366×768): la app abre en una sola ventana, el cielo llena el fondo, el cubo por defecto se ve con bordes cian y la cara seleccionada en blanco, la cámara gira/desplaza/acerca, las flechas mueven la escena, el editor queda anclado a la derecha, se oculta y se recupera, las cuatro pestañas se ven completas y los proyectos reales de `simplified_proyectos/` no se tocaron (solo se listaron).
- **Tests**: `cargo test --offline --workspace` en verde (45: 9 core + 4 geometry + 12 io + 2 materials + 12 app + 6 render) y `cargo clippy --offline --workspace --all-targets` con 0 avisos.

## Pulido: transparencias, exportación por grupo y pasos
- **Transparencias corregidas**: antes el bucle dibujaba primero las transparentes y después las opacas (al revés de lo que decía el comentario) y las transparentes escribían profundidad, así que se tapaban entre ellas. Ahora `separar_para_dibujo()` dibuja primero las opacas y luego las transparentes de atrás hacia delante con `depth_mask(false)`. El orden usa el centro transformado por `RaizEscena`, no solo por el grupo/forma.
- **Exportar como agrupación**: `GrupoData.exportar_como_grupo` (por defecto `true`) se edita con una casilla debajo del nombre del grupo. Encendida: nodo padre con `children`. Apagada: `transformar_forma_en_grupo()` compone `T·R·S` del grupo con `T·R` de la forma, hornea el resultado en el nodo de la forma y la cuelga de la raíz como objeto suelto. La rotación se compone multiplicando cuaterniones `[x,y,z,w]`; la posición aplica la escala del grupo y luego su rotación. `VERSION_PROYECTO` subió a **3** y `migrar_extras` añade la marca a los grupos viejos.
- **Pasos de − / +**: un clic suma exactamente `PASO_POSICION = 0.10`, `PASO_ROTACION = 0.10°` o `PASO_ESCALA = 0.10`. El bug era que `btn_held` compartía `btn_start`/`btn_last` entre todos los botones; los botones no pulsados los reiniciaban cada frame y el pulsado volvía a entrar por la rama de "primer clic", sumando varias veces. Ahora `btn_activo: Option<egui::Id>` identifica el botón que mantiene la pulsación.
- Tests nuevos: `exportar_grupo_desactivado_deja_objetos_sueltos`, `migra_grupos_viejos_con_exportacion_activada` (io) y `las_transparentes_se_dibujan_despues_y_de_lejos_a_cerca` (render). Verificado en X11: un clic en posición suma 0.10, la transparencia deja ver los ejes a través del cubo y la casilla aparece debajo del nombre del grupo.

## Extrusión 2D completada
- **Modelo de datos**: `FormaTipo::Poligono` + `FormaData.poligono_puntos: Vec<[f32; 2]>` (contorno local, plano X/Y), `FormaData.poligono_profundidad: f32` y `FormaData.poligono_escala: f32`. `num_caras()` devuelve `2 + puntos.len()` con grosor y `1` si `poligono_plano()` (grosor 0); `refrescar_poligono()` ajusta `pixeles`/`cara_sel` conservando lo pintado; `nuevo_poligono()` y `contorno_centrado()` construyen la forma y separan el contorno de su centro.
- **Geometría** (`simplified-geometry`): `ErrorContorno`, `area_firmada`, `limpiar_contorno`, `normalizar_contorno` (deja CCW), `centro_contorno`, `contorno_valido`, `triangular_contorno` (ear clipping para cóncavas) y `mallas_poligono`. Devuelve `2 tapas + N lados`; con grosor `0.0` devuelve una sola tapa plana. Las tapas usan los triángulos y los lados `(dy, -dx)` como normal exterior. Se rechazan <3 puntos, área cero, lados cruzados y grosor negativo. `mallas_forma` aplica `poligono_escala` a los puntos antes de extruir.
- **Integración**: `mallas_forma` añade la rama `Poligono`, así el visor y el exportador GLB usan la misma ruta genérica (un primitive por malla, nunca caras de más de 4 vértices). La cara `i` de `pixeles` corresponde a la malla `i`.
- **UI**: tercera subpestaña Extrusión con lista/estado vacío, editor 2D con cuadrícula, imán, arrastre de vértices, clic derecho para borrar el último y cierre haciendo clic en el primero o con «Cerrar contorno». El borrador no entra en el proyecto hasta «Listo». El botón **✎** de la lista de Formas abre el editor de un polígono existente.
- **Cuadrícula estable**: el editor de contorno usa coordenadas del mundo y dibuja la cuadrícula sobre múltiplos de `poligono_ajuste`. `poligono_centro` solo desplaza la vista (se pone en la posición del polígono al abrirlo desde la lista); confirmar un borrador deja el centro en el origen, así que no hay salto ni desalineación. La posición de la forma puede quedar entre líneas (p. ej. 0.625) porque es el centro de su rectángulo, pero `posición + punto local` siempre cae sobre la cuadrícula.
- **Redimensionar**: control **«Escala»** (0.1 a 5.0, con − / +) en el editor de Extrusión y en los parámetros de la forma activa (pestaña Formas). El editor 2D muestra el contorno a tamaño real (mundo); al guardar se divide por la escala y los puntos base no se deforman. Al recentrar tras mover vértices, el desplazamiento del centro se suma a la posición **multiplicado por la escala**.
- **Centrado**: al crear o editar se guarda el contorno relativo a su rectángulo envolvente y la posición se ajusta a ese centro; moverse en pantalla no cambia, pero la rotación usa el eje propio. El lienzo compensa ese centro con `poligono_centro`, así que la cuadrícula sigue anclada al mundo.
- **Persistencia**: `VERSION_PROYECTO = 5`. Un proyecto v3 con un polígono sin campos se migra al cuadrado por defecto de 1×1, grosor 1.0 y escala 1.0. `huella()` incluye el contorno, el grosor y la escala para que undo/redo detecte los cambios.
- **Verificación**: `cargo build`, `cargo clippy --offline --workspace --all-targets` (0 avisos) y `cargo test --offline --workspace` (**70 tests**: 13 core + 15 geometry + 16 io + 2 materials + 16 app + 8 render).

## Planos 2D (fases 1, 2 y 3 completadas)
- **Idea («Dibujar Planos»)**: crear planos con la forma que el usuario dibuje (la Extrusión sin grosor) y apilarlos en **capas** (esclerótica → iris → pupila) para arte 2D dentro del visor: ojos, estilo Paper Mario, novelas gráficas. Las tres fases están hechas.
- **Fase 1 (hecha)**: un polígono con `poligono_profundidad = 0.0` es un plano.
  - `mallas_poligono` acepta grosor `0.0` y devuelve **una sola malla** (la tapa frontal) en `Z = 0`; el grosor negativo sigue rechazado.
  - `FormaData::poligono_plano()` centraliza la regla (`tipo == Poligono && grosor <= 0`); `num_caras()` devuelve **1** y `refrescar_poligono()` deja un solo `pixeles`.
  - El visor desactiva el culling (`descartar_caras`) igual que con `FormaTipo::Plano`, y el shader PBR invierte la normal con `gl_FrontFacing` para que el plano se vea y se ilumine por los dos lados.
  - El GLB marca el material como `doubleSided`.
  - En el editor de Extrusión el control «Grosor» admite **0.0** (`param_f32_rango`) y el texto de ayuda explica que 0 = plano.
- **Fase 2 (hecha)**: un **plano** es un `GrupoData` normal con `es_plano: bool` (serde `default = false`), y sus **capas** son formas `FormaTipo::Poligono` con grosor `0.0` y `grupo = Some(índice)`.
  - **Modelo**: no hay struct nuevo. `SharedState` gana `plano_sel: Option<usize>` y los helpers `crear_plano()` (nombre «Plano N»), `es_plano()`, `plano_de_forma()`, `siguiente_z_capa()` y `rellenar_forma()`. Cada capa se apila en **Z local** del grupo con `PASO_CAPA = 0.02`. El renderer ya componía `matriz_grupo * matriz_forma`, así que las capas heredan la transformación del plano sin tocar `simplified-render`.
  - **UI**: cuarta subpestaña **Planos** (`subtab = 3`, `ui_planos`) con lista de planos y, para el seleccionado, transformación (posición/rotación/escala), paleta de color y lista de capas (muestra de color, editar, rellenar, borrar). El lienzo reutiliza `ui_borrador_poligono`/`ui_editar_poligono` con grosor fijo `0.0`. La entrada **«Nuevo plano»** del menú **+** crea el grupo y abre un borrador para la capa base. Las capas se ocultan de las listas de Formas/Extrusión y los paneles de Agrupaciones; se editan solo desde Planos.
  - **Coordenadas del lienzo**: `plano_a_local`/`plano_a_mundo` convierten entre mundo y el espacio local del plano (traslación, rotación Z y escala XY). Las rotaciones X/Y no se representan en el lienzo 2D.
  - **Papelera**: `ElementoPapelera::Capa` y `ElementoPapelera::Plano`; borrar un plano mueve también todas sus capas y restaurarlo las recupera. Igual que con las formas, no se permite dejar la escena sin nada (`no_se_puede_borrar_ultima`).
  - **Persistencia**: `VERSION_PROYECTO = 6`; `migrar_extras` añade `es_plano: false` a los grupos v5 y anteriores. `huella()` incluye `es_plano` para que undo/redo detecte el cambio de tipo de grupo.
- **Fase 3 (hecha)**: gestión completa de capas.
  - **Reordenar**: la lista se muestra de arriba (frente) a abajo (fondo), como en un programa de dibujo. Las flechas ↑/↓ intercambian la capa con su vecina y se deshabilitan en los extremos. El orden visual lo define la **Z local**, no el índice del vector de formas: reordenar el vector rompería los índices que guardan los grupos.
  - **Duplicar**: clona contorno, escala, textura y transformación, la coloca justo encima del original, la deja visible y le da el siguiente nombre libre («Capa N»).
  - **Ocultar/mostrar**: usa el campo `oculta` que el visor ya respetaba; la capa sigue en la lista (con el nombre atenuado y el botón «Mostrar») y no se borra.
  - **Reapilado automático**: `capas_ordenadas`, `reapilar_capas`, `mover_capa` y `alternar_oculta` viven en `SharedState`. Al añadir, borrar, restaurar, duplicar o mover una capa se reparte la Z con `PASO_CAPA`; la capa del fondo queda en 0. La separación se calcula con `paso_capa(g) = PASO_CAPA / escala_z`, así que al escalar el plano en Z la distancia **en el mundo** sigue siendo 0.02 y no aparece *z-fighting*.
  - **Papelera**: borrar una capa intermedia reapila las demás; restaurarla la vuelve a encajar en su plano (si existe) y la reparte otra vez.
- **Fase 4 (idea futura)**: *billboard* (que el plano mire siempre a la cámara), animación de capas y separación adaptativa según la distancia de la cámara.
- **Decisión**: los planos quedan fijos mirando al frente; el modo *billboard* (mirar siempre a la cámara) queda para más adelante.
- **Verificación**: 88 tests (16 core + 16 geometry + 19 io + 2 materials + 27 app + 8 render), clippy y fmt en verde.

## Animador (hitos 0 a 3 completados)
- **Qué es**: segundo programa del ecosistema. Abre los mismos `.glb` del modelador, los muestra con el visor compartido, crea y edita un rig rígido, mueve las piezas con los huesos y exporta una copia. Todavía no anima con claves: la línea de tiempo llega en el siguiente hito.
- **`crates/simplified-ui`**: interfaz compartida. Contiene la paleta (`FONDO`…`AVISO`), `configurar_estilo` (fuente Inter incluida en `crates/simplified-ui/assets/`), `encabezado`, `subencabezado`, `boton_primario`, `boton_pestana`, `DialogoArchivo`/`ModoDialogo`/`AccionDialogo`, `nombre_archivo_glb`, `raiz_workspace`, `carpeta_proyectos` y `listar_proyectos`. No conoce el estado de ninguna app: el diálogo solo devuelve la ruta elegida (`RespuestaDialogo`) y cada app decide qué hacer con ella. Depende de `egui` y `simplified-io`.
- **Modelador adaptado**: `apps/simplified-modeler` usa `simplified-ui` para el tema, los botones, el diálogo y las rutas; el comportamiento y la apariencia no cambian. Los tests del diálogo se mudaron al crate compartido.
- **`apps/simplified-animator`**: paquete `simplified-animator`, binario del mismo nombre. Una ventana con visor 3D a pantalla completa, cámara orbital (girar, desplazar, rueda, doble clic) y un editor flotante con las secciones **Proyecto** y **Rig**. Proyecto muestra nombre, número de formas, grupos y huesos, resolución de textura, ruta, mensaje, **Abrir…** y **Exportar copia…**. Rig se describe en el hito 3.
- **Exportar copia**: abre el diálogo en la carpeta del proyecto actual con el nombre `<proyecto>_copia`; escribe una copia y no toca el archivo original. El proyecto se mantiene en memoria tal como se abrió.
- **Rutas**: las dos apps comparten `simplified_proyectos/`. `raiz_workspace()` normaliza la ruta con `canonicalize`, así el botón «..» del diálogo funciona bien desde el primer nivel.
- **Ejecución**: `cargo run` sigue abriendo el modelador; `cargo run -p simplified-animator` abre el animador. La CI compila y prueba las dos apps con `--workspace` sin pasos extra.
- **Humanoide de prueba**: `apps/simplified-animator/examples/humanoide.rs` genera `ejemplos/humanoide.glb` (19 formas, 16 grupos y un rig de 16 huesos) y `ejemplos/humanoide_sin_rig.glb` con `cargo run --offline --example humanoide -p simplified-animator`. Sirve para probar el rig en una figura reconocible; el ejemplo reabre los archivos y comprueba ids, jerarquía, articulaciones y caja envolvente. Los `.glb`, la vista previa y `ejemplos/README.md` viven en `ejemplos/`.
- **Verificación**: se abrió un `.glb`, se exportó una copia a una carpeta temporal, se reabrió la copia y se comprobó que formas, píxeles y resolución coinciden. En un proyecto antiguo la copia sale migrada a la versión actual, como ya hacía el modelador.

## Datos v7 (hito 2 completado)
- **Ids estables**: `FormaData.id` y `GrupoData.id` (`simplified_core::IdElemento = u64`) identifican cada pieza aunque se reordenen, renombren o agrupen. `0` significa «sin asignar»; la app asigna ids al crear y al migrar. El rig y las animaciones apuntarán a estos ids, no a índices de lista.
- **Contador**: `ProjectData.siguiente_id` guarda el último id repartido + 1. `SharedState::nuevo_id()` lo incrementa y nunca reutiliza el id de algo que siga en la papelera. El contador se guarda en el `.glb` y se restaura con el historial.
- **Rig y animaciones vacíos en v7**: `ProjectData.rig: RigData` se guardaba como `{}` y `ProjectData.animaciones` como `[]`. En aquel momento eran structs vacíos; H3 añadió los huesos y H4 añadirá las claves. El modelador no los edita, pero `SharedState` los conserva en `a_proyecto`, `aplicar_proyecto` y `restaurar`, así que abrir y guardar no borra el trabajo del animador.
- **Migración de aquel hito**: el paso 6 → 7 añadió los campos nuevos y `ProjectData::normalizar_ids()` reparte ids únicos a formas, grupos y papelera, conservando los que ya sean válidos. Se llama en `importar_glb` y en `aplicar_proyecto`. Hoy `VERSION_PROYECTO` es **9** (ver la sección de versión y migración).
- **Deshacer más completo**: `restaurar` ahora recupera también `papelera`, `siguiente_id`, `rig` y `animaciones`. Antes, deshacer un borrado devolvía la forma a `formas` pero la dejaba también en la papelera, con el mismo id; ahora una foto del historial es un documento completo y coherente.
- **Verificación de aquel hito**: se abrió `mi_proyecto.glb` (v0) en el modelador sin guardarlo y se comprobó que el cubo y sus píxeles siguen igual; el archivo real no se modificó. Un `.glb` exportado contenía `version_proyecto: 7`, ids conservados, `siguiente_id` correcto, `rig: {}` y `animaciones: []`. Total **95 tests** (16 core + 16 geometry + 22 io + 2 materials + 28 modeler + 8 render + 3 ui), `clippy` sin avisos.

## Rig rígido (hito 3 completado)
- **Modelo de datos**: `HuesoData` (`simplified-core`) guarda `id` (`IdHueso = u64`), `nombre`, `padre: Option<IdHueso>`, `elemento: Option<IdElemento>`, `posicion`, `rotacion` (radianes) y `largo`. `RigData` contiene `huesos: Vec<HuesoData>`, `siguiente_id` y `reposo: Vec<ReposoHueso>`. `posicion`/`rotacion` son la **pose actual relativa al padre**; `reposo` guarda la pose de reposo (bind) contra la que se calcula la deformación. Todavía no hay claves de animación.
- **Qué mueve cada hueso**: `elemento` apunta al `id` estable de un grupo o de una forma. Como los ids de formas y grupos son únicos entre sí, no hace falta distinguir el tipo. La raíz no mueve nada (`elemento: None`): al moverla se mueve todo el esqueleto. La animación es **rígida**: cada grupo o forma se mueve entero con su hueso; el skinning suave por vértice queda para más adelante.
- **Auto-rig**: `RigData::automatico(formas, grupos)` crea una raíz en el origen y un hueso por grupo colgando de ella. Las formas que no pertenecen a ningún grupo reciben su propio hueso para que nada quede sin controlar. Los huesos heredan la posición y rotación de reposo del grupo/forma y reciben nombres únicos («Torso», «Torso (2)»…). La raíz se dibuja con largo 1.0 y los demás con 0.5.
- **Convención del hueso**: la cola avanza sobre el eje **Y local**, igual que en Blender. `segmentos_rig` compone la jerarquía con las mismas matrices que el visor y devuelve los segmentos en coordenadas del mundo; los huesos hijos con posición relativa al padre se mueven con él.
- **Ids de hueso**: `RigData::normalizar_ids()` reparte ids únicos a los huesos que vengan a cero o repetidos y deja `siguiente_id` por encima del mayor. Se llama al importar. El contador es independiente del de formas y grupos.
- **Dibujo**: `simplified-render` gana `dibujar_segmentos` y un VBO dinámico. Los huesos se pintan **sin prueba de profundidad** para que no queden escondidos dentro de la malla mientras se editan; el resto en naranja y el seleccionado en cian. El visor aplica también la transformación global de la escena (`RaizEscena`), así que los huesos acompañan a las formas.
- **Editor del animador**: sección **Rig** debajo de Proyecto. Si el proyecto no tiene huesos, aparecen **Crear corazón** y **Crear rig automático**. Después muestra el número de huesos, la lista con sangría según el padre y, para el seleccionado, nombre, pieza que mueve, posición relativa al padre, rotación en grados y largo. Abrir un proyecto con rig lo muestra directamente.
- **Persistencia**: `VERSION_PROYECTO = 9`. Un `.glb` exportado guarda los huesos y su pose de reposo dentro de `extras.rig`; el modelador los conserva al abrir y guardar porque `a_proyecto`/`aplicar_proyecto` copian el `RigData` completo. Un proyecto v7 con `rig: {}` se migra a un rig vacío y sigue siendo editable; un v8 recibe `reposo` con su pose actual.
- **Limitación conocida**: H3 no permitía añadir ni borrar huesos a mano; la interacción directa del hito 4 añade la creación y el borrado (ver su sección). Regenerar el rig sin borrarlo sigue pendiente.
- **Verificación visual**: con `anim_prueba.glb` (1 forma, 0 grupos) el botón creó 2 huesos; la raíz y la forma se vieron como líneas naranja/cian sobre el cubo y al cambiar de hueso cambió el resaltado. La rotación de cámara mantuvo el esqueleto alineado con la escena. Los proyectos reales de `simplified_proyectos/` solo se listaron.
- **Tests**: `el_rig_automatico_cuelga_un_hueso_de_cada_grupo_y_forma_suelta`, `los_nombres_de_hueso_no_se_repiten`, `normalizar_el_rig_reparte_ids_unicos` (core); `los_huesos_se_dibujan_desde_la_cabeza_hasta_la_cola` (render); `v8_completa_el_rig_vacio_de_un_proyecto_v7` y `roundtrip_conserva_el_rig` (io). Total **101 tests** (19 core + 16 geometry + 24 io + 2 materials + 28 modeler + 9 render + 3 ui), `clippy` sin avisos.

## Interacción directa con el rig (hito 4 en curso)
- **Corazón**: el hueso raíz (`padre: None`) se dibuja en el visor como un rombo naranja (cian cuando está seleccionado). Es el padre de todo el esqueleto: al moverlo se mueven los huesos hijos y los nietos, porque `segmentos_rig` compone la jerarquía. Arrastrarlo con el botón izquierdo lo desplaza sobre un plano que mira de frente a la cámara, así que sigue al ratón sin cambiar de profundidad.
- **Arrastrar cualquier hueso**: `mover_hueso` convierte el punto del ratón al espacio del padre y actualiza la `posicion` local; el hueso y sus descendientes se mueven y el padre se queda quieto. `cabeza_hueso` da el punto de partida. Si el arrastre empieza sobre un hueso, `procesar_camara` no gira la vista (también en el primer fotograma, para que no haya salto).
- **Girar y estirar por la punta**: arrastrar el punto de la cola llama a `orientar_hueso`, que mantiene la cabeza quieta y actualiza `rotacion` y `largo` respecto al padre; los hijos giran con el hueso. `cola_hueso` da el punto de partida. `rotacion_desde_y` resuelve también el caso exacto de apuntar hacia -Y, que `UnitQuaternion::rotation_between` no puede representar con un único eje.
- **Borrar hueso**: botón en el editor para el hueso seleccionado. Los hijos se reparentan al padre del borrado y la selección pasa al padre (o al primer hueso). El corazón con hijos no se puede borrar; un corazón sin hijos sí. Si el hueso movía una pieza (`elemento`), el aviso al pasar el ratón explica que esa pieza quedará sin control.
- **Crear un hueso**: clic derecho en el corazón o en la punta de un hueso existente y otro clic derecho en el destino. El primer clic elige el padre (el corazón empieza en su cabeza; una punta empieza en la cola) y el segundo fija el destino sobre el plano de cámara que pasa por el origen. `hueso_entre` convierte ambos puntos a posición/rotación relativas al padre y calcula el largo; el nombre se genera libre («Hueso N»). Los huesos nuevos son estructurales (`elemento: None`): de momento no mueven ninguna pieza.
- **Selección**: clic izquierdo sobre un hueso (a menos de 12 px del segmento) lo selecciona. La lista del editor y el resaltado del visor siguen sincronizados.
- **Rig vacío**: el primer clic derecho en el visor crea el corazón en ese punto; el editor también ofrece **Crear corazón** y **Crear rig automático**.
- **Matemática de pantalla**: `proyectar_ndc` y `punto_en_plano_camara` (en `simplified-render`) convierten puntos del mundo a la pantalla y al revés usando `proyección * vista * RaizEscena`. Se usan para dibujar el corazón y las puntas, para el arrastre y para fijar el destino de los huesos.
- **Pistas en pantalla**: encima del 3D se pintan los huesos como líneas 2D con contorno (grosor constante en cualquier tarjeta gráfica), el rombo del corazón, un punto en la punta de cada hueso (también en la raíz cuando tiene largo) y una línea cian con el destino mientras se crea un hueso. El cursor cambia a mano al pasar por un hueso y a cruz al crear.
- **Editor desplazable**: el contenido del panel flotante va dentro de un `ScrollArea` con altura máxima ligada a la pantalla, así que los campos de abajo siempre son alcanzables aunque la ventana sea pequeña.
- **Deshacer y rehacer**: `HistorialRig` guarda hasta 100 copias del `RigData` (no del proyecto entero). Se registra una copia antes de crear, borrar, arrastrar o editar un campo; los campos numéricos registran al recibir el foco y los arrastres al empezar, así un arrastre entero es un solo paso. `deshacer`/`rehacer` saltan copias idénticas al estado actual para no gastar pasos al enfocar un campo sin cambiarlo. Botones **Deshacer** y **Rehacer** en el editor y atajos `Ctrl+Z`, `Ctrl+Mayús+Z` y `Ctrl+Y` (`Cmd` en macOS); los atajos se ignoran cuando un campo de texto tiene el foco. Abrir un proyecto limpia el historial.
- **Coordenadas numéricas**: además de la posición relativa al padre, el editor muestra **Posición en el mundo** con tres `DragValue` de 3 decimales. Editarlos usa `cabeza_hueso` + `mover_hueso`, y el botón **Al origen** lleva la cabeza al origen del mundo. Debajo se lee la **punta en el mundo** (solo si el hueso tiene largo). Rotación y largo también usan 3 decimales.
- **Pendiente**: las claves de animación y la línea de tiempo; el skinning suave por vértice y el horneado de la pose al exportar a glTF.
- **Tests**: `el_hueso_creado_entre_dos_puntos_llega_al_destino`, `mover_el_corazon_mueve_hijos_y_nietos`, `mover_un_hijo_a_un_punto_del_mundo_deja_al_padre_quieto`, `orientar_el_hueso_lleva_la_cola_al_destino`, `orientar_un_hueso_hijo_respeta_la_rotacion_del_padre`, `orientar_un_hueso_hacia_abajo_tambien_funciona`, `el_centro_de_la_pantalla_es_el_objetivo_de_la_camara` y `proyectar_y_desproyectar_el_mismo_punto_da_lo_mismo` (render); `el_nombre_nuevo_no_se_repite`, `la_distancia_al_segmento_usa_el_punto_mas_cercano`, `el_historial_deshace_y_rehace_los_cambios`, `un_cambio_nuevo_borra_la_lista_de_rehacer`, `registrar_el_mismo_estado_dos_veces_no_duplica_el_paso` y `deshacer_salta_los_pasos_sin_cambios` (animador). Total **115 tests** (19 core + 16 geometry + 24 io + 2 materials + 28 modeler + 17 render + 3 ui + 6 animador), `clippy` sin avisos.

## Deformación rígida de la malla (malla controlada por huesos)
- **Pose actual y pose de reposo**: `HuesoData.posicion`/`rotacion` son la pose actual; `RigData.reposo: Vec<ReposoHueso>` guarda la pose de reposo (bind). `capturar_reposo` la fija a la pose actual, `asegurar_reposo` quita entradas huérfanas y completa las que falten, `volver_al_reposo` restaura la pose y `pose_distinta_del_reposo` dice si hay algo movido. Un hueso sin entrada usa su pose actual como reposo, así que no deforma.
- **Matriz de deformación**: `deformaciones_rigidas(rig)` calcula para cada hueso con `elemento` la matriz `M_actual · M_reposo⁻¹`. `matriz_mundo` y `matriz_mundo_reposo` comparten `matriz_mundo_con`, con cachés separadas. La deformación de un hijo incluye el movimiento del padre porque su matriz de mundo ya lo lleva.
- **Aplicación a la malla**: `Escena` gana `rig: Option<&RigData>`. `matriz_forma_poseida` aplica la deformación del hueso de la forma o, si no tiene, la del hueso de su grupo, delante de `grupo · forma`. El hueso de la forma manda y una pieza nunca se deforma dos veces. Sin hueso se queda quieta. El modelador pasa `rig: None` para enseñar y editar la pose de reposo, con los clics alineados con las formas guardadas.
- **Sincronización**: el animador llama a `sincronizar_visor` al final de `update`, después del arrastre y del editor, para que la malla no vaya un fotograma por detrás del esqueleto.
- **Reposo al crear y borrar**: crear el corazón o un hueso llama a `asegurar_reposo_nuevo`, que completa el reposo y, si el padre ya estaba posado, usa `reposo_desde_actual` para medirlo contra el reposo del padre. Así el hueso nuevo nace sin deformar y «Volver al reposo» lo deja donde se dibujó. Borrar un hueso quita su entrada de reposo. El rig automático y el humanoide de ejemplo capturan la pose al construirse.
- **Botón Volver al reposo**: devuelve todos los huesos a la pose de reposo (la malla recupera su forma original) y pasa por el historial.
- **Migración**: `VERSION_PROYECTO = 9`. Un archivo v8 no tiene `reposo`; `migrar_extras` añade `reposo: []` y `RigData::normalizar_ids()` lo completa con la pose actual, así no se deforma nada al abrir. `normalizar_ids` remapea las entradas de reposo si cambia un id y elimina las de huesos que ya no existen.
- **Exportación**: el `.glb` guarda la geometría en la pose de reposo y el rig completo en `extras.rig`. Hornear la pose y escribir `skins`/`animations` de glTF quedan para el siguiente hito.
- **Tests**: `un_hueso_quieto_no_deforma_la_pieza`, `mover_un_hueso_desplaza_su_pieza`, `la_deformacion_de_un_hijo_incluye_el_movimiento_del_padre`, `una_forma_en_un_grupo_se_mueve_con_el_hueso_del_grupo`, `el_hueso_de_la_forma_manda_sobre_el_del_grupo` y `el_reposo_de_un_hueso_creado_sobre_un_padre_posado_lo_deja_quieto` (render); `volver_al_reposo_restaura_la_pose`, `asegurar_reposo_quita_huerfanos_y_completa_los_que_faltan` y `normalizar_el_rig_remap_la_pose_de_reposo` (core); `v8_gana_la_pose_de_reposo_al_migrar` (io); el ejemplo del humanoide comprueba reposo completo, identidad sin mover y el brazo moviéndose sin la cabeza. Total **125 tests** (22 core + 16 geometry + 25 io + 2 materials + 28 modeler + 23 render + 3 ui + 6 animador), `clippy` sin avisos.

## Ideas en espera (no implementar todavía)
- **Planos 2D: billboard y animación**: las tres fases de planos con capas ya están hechas; el modo *billboard* (mirar siempre a la cámara) y el arte animado quedan para más adelante.
- **Extrusión en el suelo (plano X/Z)**: la subpestaña Extrusión ya dibuja en X/Y y extruye en Z. Falta poder elegir el plano X/Z para siluetas vistas desde arriba.
- **Polígonos libres en 3D** (mover vértices en el espacio): variante avanzada, mucho más trabajo; solo si algún día se pide.
