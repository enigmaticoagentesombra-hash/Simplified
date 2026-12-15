# Ejemplos

## Humanoide de prueba

Un muñeco lowpoly pensado para probar el rig del animador con una figura
reconocible: cabeza, tronco, brazos, manos, piernas y pies.

| Archivo | Qué contiene |
| --- | --- |
| `humanoide.glb` | El modelo con un esqueleto jerárquico de **16 huesos** ya montado (corazón en la cadera). |
| `humanoide_sin_rig.glb` | El mismo modelo, sin esqueleto, para crear los huesos a mano o con **Crear rig automático**. |
| `humanoide.png` | Vista previa del modelo con el rig superpuesto. |

Cada parte del cuerpo es un **grupo**, así que el modelador las trata como
unidades y el animador puede apuntar a ellas con el campo `elemento` de cada
hueso. El esqueleto guarda además su **pose de reposo** (bind): al abrirlo se
ve tal cual y, en cuanto arrastras un hueso en el animador, su parte del
cuerpo se mueve entera con él. **Volver al reposo** recupera la forma original.

### Abrirlo

En cualquiera de las dos apps, pulsa **Abrir…** y navega hasta esta carpeta
(`ejemplos/`). También puedes copiar el `.glb` a `simplified_proyectos/` si
quieres verlo en la lista de proyectos.

### Regenerarlo

Si cambias las medidas o quieres volver a crear los archivos:

```bash
cargo run --offline --example humanoide -p simplified-animator
```

El ejemplo escribe los dos `.glb` en esta carpeta, los reabre y comprueba que
las formas, los grupos, la jerarquía de huesos, las articulaciones y la pose de
reposo están completas. Además mueve un brazo en memoria para verificar que su
parte se desplaza y la cabeza no. Acepta otra carpeta como primer argumento:

```bash
cargo run --offline --example humanoide -p simplified-animator /tmp/pruebas
```
