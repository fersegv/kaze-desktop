# Kaze Desktop 風

El escritorio de **Kaze OS**: compositor, shell, apps e instalador, hechos por nosotros.

Contiene dos programas:
- **Kaze Compositor** (`kaze-compositor/`): el corazón visual. Dibuja las ventanas, recibe teclado y ratón y hace todas las animaciones. Escrito en **Rust** sobre **Smithay**, la misma base que COSMIC y niri.
- **Kaze IPC** (`kaze-ipc/`): el "idioma" en que se hablan el compositor y la shell (mensajes JSON por un socket).
- **Kaze Shell** (`kaze-shell/`): la barra de tareas y, pronto, el menú inicio, el buscador y el clic derecho. Es un programa aparte (como explorer.exe en Windows): si falla, se reinicia y tus ventanas siguen ahí. Hecho en **Rust + GTK4** y con el **diseño en CSS** (`kaze-shell/src/estilo.css`), como una web.

---

## Paso a paso: hacerlo funcionar

### En Windows: subir el proyecto a GitHub
1. Crea en GitHub un repo **público** llamado `kaze-desktop`, vacío.
2. Abre PowerShell dentro de esta carpeta (la que contiene este `README.md`) y ejecuta:
   ```powershell
   git init -b main
   git add .
   git commit -m "Kaze Desktop: primer compositor"
   git remote add origin https://github.com/fersegv/kaze-desktop.git
   git push -u origin main
   ```

### En la máquina virtual con Kaze OS: compilar y ejecutar
Abre la **Konsole** (la terminal) y ejecuta los comandos de uno en uno.

**1. Crea tu "caja de desarrollo"** (solo la primera vez).
Kaze OS no deja ensuciar el sistema, así que programamos dentro de un contenedor:
```bash
toolbox create kaze-dev
```
Si pregunta si descargar la imagen, responde `y`.

**2. Entra en la caja**
```bash
toolbox enter kaze-dev
```
El prompt cambiará: eso significa que estás dentro.

**3. Instala las herramientas** (solo la primera vez)
```bash
sudo dnf install -y rust cargo gcc git foot libxkbcommon-devel wayland-devel mesa-libEGL-devel gtk4-devel gtk4-layer-shell-devel
```

**4. Descarga el proyecto**
```bash
git clone https://github.com/fersegv/kaze-desktop.git
cd kaze-desktop
```

**5. ¡Ejecuta Kaze!**
```bash
./kaze.sh
```
(Compila el compositor y la barra, y arranca Kaze. La barra se abre sola.)
La primera vez tarda unos minutos porque descarga y compila todo. Las siguientes, segundos.

Se abrirá **una ventana con fondo casi negro y una terminal dentro**. Ese es tu compositor funcionando. La terminal no la dibuja KDE: la dibuja Kaze.

**6. Abre más apps dentro de Kaze**
- Desde la terminal que hay **dentro** de Kaze, escribe `foot` y se abrirá otra.
- Desde una Konsole **fuera** de Kaze, también puedes enviarle apps de tu sistema:
  ```bash
  WAYLAND_DISPLAY=wayland-1 dolphin
  ```
  El nombre exacto (`wayland-1`) sale en la terminal al arrancar Kaze: `🌬 Kaze está en marcha en "wayland-1"`.

**Para cerrar Kaze**, cierra su ventana.

**Para volver otro día**, solo necesitas:
```bash
toolbox enter kaze-dev
cd kaze-desktop
git pull
./kaze.sh
```

---

## Atajos de teclado

Mientras Kaze corre **dentro de una ventana**, KDE se queda con Alt+Tab, Alt+F4 y la tecla Windows, así que en ese modo **Ctrl+Alt hace de tecla Windows**. Cuando Kaze sea la sesión real, funcionarán los de la primera columna.

| Acción | Sesión real | En ventana (desarrollo) |
|---|---|---|
| Menú inicio | Windows (sola) | Ctrl+Alt+Espacio |
| Cambiar de ventana (con miniaturas) | Alt+Tab · Alt+Mayús+Tab | Ctrl+Alt+Tab (suelta Alt para elegir) |
| Cancelar el selector | Esc | Esc |
| Cerrar ventana | Alt+F4 · Win+Q | Ctrl+Alt+Q |
| Abrir terminal | Win+Intro | Ctrl+Alt+Intro |
| Explorador de archivos | Win+E | Ctrl+Alt+E |
| Mostrar escritorio (y volver) | Win+D | Ctrl+Alt+D |
| Maximizar / restaurar | Win+↑ / Win+↓ | Ctrl+Alt+↑ / Ctrl+Alt+↓ |
| Minimizar (ventana normal) | Win+↓ | Ctrl+Alt+↓ |
| Media pantalla izquierda / derecha | Win+← / Win+→ | Ctrl+Alt+← / Ctrl+Alt+→ |

Ctrl+C, Ctrl+V, Ctrl+Tab, Ctrl+Z… no son del sistema: los gestiona cada app, y Kaze se los pasa tal cual.

---

## Tu primera modificación

Abre `kaze-compositor/src/winit.rs` y busca esto:
```rust
const KAZE_FONDO: [f32; 4] = [0.055, 0.055, 0.063, 1.0];
```
Es el color de fondo: `[rojo, verde, azul, opacidad]`, de 0.0 a 1.0. Cámbialo, por ejemplo a `[0.2, 0.0, 0.3, 1.0]`, guarda y vuelve a hacer `./kaze.sh`. Acabas de cambiar tu sistema operativo.

Para editar código dentro de la VM: `kate archivo.rs` (el editor de KDE) o instala VS Code desde Discover.

---

## Qué hay en cada archivo

```
kaze-compositor/src/
├── main.rs        → arranque: crea Kaze, abre la ventana y lanza la primera app
├── state.rs       → el "estado" de Kaze: ventanas abiertas, teclado, ratón…
├── winit.rs       → modo desarrollo: Kaze dentro de una ventana, y aquí se dibuja cada fotograma
├── input.rs       → qué pasa al pulsar teclas, mover el ratón o hacer clic
├── animacion.rs   → física de muelle y animación de apertura de ventanas
├── cierre.rs      → animación de cierre (la "foto de despedida")
├── atajos.rs      → atajos de teclado, Alt+Tab y colocar ventanas
├── fondo.rs       → el fondo de pantalla (la imagen está en recursos/fondo.png)
├── arrastre.rs    → arrastrar ventanas: levantar, encajar al borde y aterrizar
├── handlers/      → cómo hablamos con las apps (protocolo Wayland)
│   ├── compositor.rs → recibir lo que pintan las apps
│   └── xdg_shell.rs  → ventanas: abrir, cerrar, maximizar, menús emergentes
└── grabs/         → arrastrar y redimensionar ventanas con el ratón
```

---

## Hoja de ruta

- [x] **0. Compositor base**: abre ventanas y apps dentro de Kaze
- [x] **1a. Animación de apertura**: las ventanas aparecen con fundido y crecen con física de muelle (`animacion.rs`)
- [x] **1b. Teclado en español** (cámbialo con `KAZE_TECLADO=us cargo run`)
- [x] **1c. Ventanas centradas** al abrirse
- [x] **1d. Animación de cierre**: foto de la ventana con la GPU justo antes de que desaparezca, que se encoge y se desvanece (`cierre.rs`)
- [x] **1e. Minimizar** (desde la barra o con Win+↓)
- [x] **Fondo de pantalla de Kaze** dentro del compositor (`fondo.rs`); otro con `KAZE_FONDO_IMAGEN=/ruta/imagen.png cargo run`
- [x] **Arrastrar ventanas**: efecto "levantar", encajar al borde con vista previa (izquierda, derecha y arriba para maximizar), desencajar al volver a arrastrar y "aterrizaje" suave (`arrastre.rs`)
- [x] **2. Atajos de Windows** y selector Alt+Tab con miniaturas reales (`atajos.rs`)
- [ ] **3. XWayland**: apps antiguas, Steam y juegos
- [x] **4a. Barra de tareas** con botón de inicio y reloj (`kaze-shell`), y el compositor ya reserva su sitio (protocolo layer-shell, `handlers/capas.rs`)
- [x] **4b. Apps abiertas en la barra** con su icono: clic para traer al frente, clic en la activa para minimizar, rueda del ratón para cerrar (`kaze-compositor/src/ipc.rs`, `kaze-shell/src/ipc.rs`)
- [x] **4c. Menú inicio con buscador**: tecla Windows sola (Ctrl+Alt+Espacio en desarrollo) o botón K; lector de apps `.desktop` y buscador propios (sin tildes ni mayúsculas, "chr" encuentra Chrome); Intro abre, Esc o clic fuera cierra (`kaze-shell/src/menu.rs`, `apps.rs`)
- [ ] **4d. Clic derecho** en el escritorio
- [ ] **4e. Notificaciones, pantalla de bloqueo**
- [ ] **5. Centro de control**: wifi, Bluetooth, sonido, brillo
- [ ] **6. Modo sesión real**: Kaze como escritorio de verdad, no en una ventana
- [ ] **7. Apps Kaze**: ajustes, archivos (con comprimir/descomprimir), bienvenida
- [ ] **8. Instalador Kaze y primer arranque**

---

## Créditos

Kaze Compositor parte del ejemplo mínimo *smallvil* de [Smithay](https://github.com/Smithay/smithay) (licencia MIT, ver `LICENSE-smithay.txt`).
