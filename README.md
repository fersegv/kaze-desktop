# Kaze Desktop 風

El escritorio de **Kaze OS**: compositor, shell, apps e instalador, hechos por nosotros.

Contiene:
- **Kaze Compositor** (`kaze-compositor/`): el corazón visual. Dibuja las ventanas, recibe teclado y ratón y hace todas las animaciones. Escrito en **Rust** sobre **Smithay**, la misma base que COSMIC y niri.
- **Kaze Shell** (`kaze-shell/`): la barra de tareas, el menú inicio, el escritorio con su click derecho y la Configuración. Es un programa aparte (como explorer.exe en Windows): si falla, se reinicia y tus ventanas siguen ahí. Hecho en **Rust + GTK4** y con el **diseño en CSS**, como una web.
- **Kaze Archivos** (`kaze-archivos/`): el explorador de archivos.
- **Kaze UI** (`kaze-ui/`): las piezas que comparten todas: modo claro/oscuro, nuestros iconos, el menú de click derecho, diálogos, portapapeles y operaciones con archivos.
- **Kaze IPC** (`kaze-ipc/`): el "idioma" en que se hablan el compositor y la shell (mensajes JSON por un socket).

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
sudo dnf install -y rust cargo gcc git foot libxkbcommon-devel wayland-devel mesa-libEGL-devel gtk4-devel gtk4-layer-shell-devel systemd-devel libinput-devel libseat-devel mesa-libgbm-devel libdrm-devel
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
(Compila el compositor y la barra en versión optimizada y arranca Kaze. La barra se abre sola.)
La primera vez tarda unos minutos porque descarga y compila todo. Las siguientes, bastante menos.
Con `./kaze.sh --debug` compila más rápido (pero Kaze va más lento); con `./kaze.sh --compilar` solo compila.

Se abrirá **una ventana con fondo casi negro y una terminal dentro**. Ese es tu compositor funcionando. La terminal no la dibuja KDE: la dibuja Kaze.

**6. Abre más apps dentro de Kaze**
- Desde la terminal que hay **dentro** de Kaze, escribe `foot` y se abrirá otra.
- Desde una Konsole **fuera** de Kaze, también puedes enviarle apps de tu sistema:
  ```bash
  WAYLAND_DISPLAY=wayland-1 dolphin
  ```
  El nombre exacto (`wayland-1`) sale en la terminal al arrancar Kaze: `🌬 Kaze está en marcha en "wayland-1"`.

**Para cerrar Kaze**, cierra su ventana (o Ctrl+Alt+Retroceso).

### Kaze como escritorio de verdad (sesión real)

Kaze también puede arrancar directamente sobre la tarjeta gráfica, sin KDE debajo:

1. Kaze OS tiene que estar al día (trae la sesión "Kaze" en la pantalla de inicio): `sudo bootc upgrade` y reinicia.
2. Compila con `./kaze.sh --compilar` (dentro de la caja).
3. Cierra sesión y, en la pantalla de inicio de sesión, elige **Kaze** (abajo a la izquierda, donde pone "Plasma") y entra.

Usa lo último que hayas compilado en `~/kaze-desktop`. Si algo va mal, vuelves al inicio de sesión: lo que pasó queda en `~/.local/state/kaze/sesion.log`. Para salir: Inicio/Apagado → Cerrar sesión, o **Ctrl+Alt+Retroceso**. **Ctrl+Alt+F1…F12** cambia a otra terminal. Las apps antiguas de X11 (Steam, juegos, Wine…) funcionan por **XWayland**, que arranca solo con Kaze.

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
| Salir de Kaze | Ctrl+Alt+Retroceso | Ctrl+Alt+Retroceso |
| Cambiar de terminal | Ctrl+Alt+F1…F12 | — |
| Centro de control (wifi, sonido…) | Win+A | Ctrl+Alt+A |
| Cambiar de ventana (con miniaturas) | Alt+Tab · Alt+Mayús+Tab | Ctrl+Alt+Tab (suelta Alt para elegir) |
| Cancelar el selector | Esc | Esc |
| Cerrar ventana | Alt+F4 · Win+Q | Ctrl+Alt+Q |
| Abrir terminal | Win+Intro | Ctrl+Alt+Intro |
| Explorador de archivos | Win+E | Ctrl+Alt+E |
| Mostrar escritorio (y volver) | Win+D | Ctrl+Alt+D |
| Maximizar / restaurar | Win+↑ / Win+↓ | Ctrl+Alt+↑ / Ctrl+Alt+↓ |
| Minimizar (ventana normal) | Win+↓ | Ctrl+Alt+↓ |
| Media pantalla izquierda / derecha | Win+← / Win+→ | Ctrl+Alt+← / Ctrl+Alt+→ |
| Mover una ventana cogiéndola por donde sea | Win + arrastrar | Ctrl+Alt + arrastrar |
| Bloquear la pantalla | Win+L | Ctrl+Alt+L |
| Centro de notificaciones | Win+N | Ctrl+Alt+N |
| Captura de la pantalla entera | Impr Pant | Impr Pant |
| Captura de la ventana activa | Alt+Impr Pant | Alt+Impr Pant |
| Recortar (zona, ventana o pantalla) | Win+Mayús+S | Ctrl+Alt+Mayús+S |

Ctrl+C, Ctrl+V, Ctrl+Tab, Ctrl+Z… no son del sistema: los gestiona cada app, y Kaze se los pasa tal cual.

### En el escritorio
Haz clic en el escritorio (en un hueco o en un icono) y estos atajos funcionan como en Windows:

| Acción | Atajo |
|---|---|
| Abrir lo seleccionado | Doble clic · Intro |
| Seleccionar varios | Ctrl+clic · Mayús+clic · arrastrar en un hueco (rectángulo) |
| Seleccionar todo | Ctrl+A |
| Copiar / Cortar / Pegar | Ctrl+C / Ctrl+X / Ctrl+V |
| Cambiar nombre | F2 |
| Enviar a la papelera | Supr |
| Nueva carpeta | Ctrl+Mayús+N |
| Actualizar | F5 |
| Quitar la selección | Esc |

Los iconos se mueven arrastrándolos y se quedan donde los sueltes. También puedes soltar en el escritorio archivos arrastrados desde Kaze Archivos (se mueven; con Ctrl, se copian). El click derecho abre el menú del escritorio (Ver, Ordenar por, Actualizar, Pegar, Nuevo, Abrir terminal aquí, Configuración de pantalla, Personalizar) o el de los iconos (Abrir, Cortar, Copiar, Copiar ruta, Cambiar nombre, Eliminar).

### En Kaze Archivos

Se abre con **Win+E** (Ctrl+Alt+E en desarrollo), desde el menú inicio ("Archivos") o al abrir una carpeta del escritorio.

| Acción | Atajo |
|---|---|
| Atrás / Adelante / Subir | Alt+← / Alt+→ / Alt+↑ (Retroceso = atrás) |
| Escribir una ruta | Ctrl+L o clic en un hueco de la ruta (acepta `~/algo`) |
| Buscar en la carpeta | Ctrl+F (sin distinguir tildes ni mayúsculas) |
| Abrir / Propiedades | Intro / Alt+Intro |
| Cambiar nombre | F2 |
| Papelera / Eliminar para siempre | Supr / Mayús+Supr |
| Copiar / Cortar / Pegar / Seleccionar todo | Ctrl+C / Ctrl+X / Ctrl+V / Ctrl+A |
| Nueva carpeta / Nueva ventana / Cerrar | Ctrl+Mayús+N / Ctrl+N / Ctrl+W |
| Iconos / Lista con detalles | Ctrl+1 / Ctrl+2 |
| Mostrar archivos ocultos | Ctrl+H |
| Saltar a un archivo | Escribe su primera letra |

Arrastra archivos sobre una carpeta, un sitio del lateral o un trozo de la ruta para moverlos (con Ctrl, se copian). Lo copiado se puede pegar en el escritorio y al revés. Comprime en ZIP y extrae ZIP, TAR y TAR.GZ. La papelera es la misma que la de KDE: lo borrado se puede restaurar a su sitio.

### Centro de control

Pulsa los iconos de red y sonido de la derecha de la barra (o **Win+A**, Ctrl+Alt+A en desarrollo). La rueda del ratón sobre esos iconos sube y baja el volumen.

- **Wi-Fi**: encender y apagar; la flecha abre la lista de redes para conectarte (pide la contraseña si hace falta), desconectarte u olvidar una red
- **Bluetooth**: encender y apagar; la flecha busca dispositivos para emparejar, conectar, desconectar u olvidar (con la batería de los cascos si la dicen)
- **Modo avión**, **modo oscuro** y **ahorro de energía** (este último, si el equipo lo permite)
- **Volumen** (la flecha elige por dónde suena y el micrófono) y **brillo** en portátiles
- Abajo: la batería, Configuración y **apagar, reiniciar, suspender o cerrar sesión**

Por dentro usa las herramientas de siempre de Linux: `nmcli` (red), `bluetoothctl`, `wpctl` (sonido), `rfkill` (modo avión) y `busctl`. Si Kaze corre en la caja de desarrollo, se ejecutan fuera, en Kaze OS, que es quien tiene el wifi y el sonido de verdad. En la máquina virtual normalmente verás "Ethernet" en vez de Wi-Fi y el Bluetooth como no disponible: es normal, la VM no tiene esas tarjetas.

### Modo claro y oscuro

En **Configuración → Colores** (menú inicio → "Configuración", o click derecho en el escritorio → Personalizar). Cambia todo Kaze a la vez y al momento: barra, menús, escritorio, Archivos, el fondo de Kaze y el selector de Alt+Tab. Ahí mismo eliges el **color de énfasis** (azul, morado, rosa, rojo, naranja, verde, turquesa o grafito): botones activos, selecciones, interruptores y la rayita de la ventana activa.

### Personalizar la barra y las ventanas

- **Configuración → Barra de tareas**: iconos centrados (como Windows 11) o a la izquierda (como Windows 10), tamaño pequeña/normal/grande y segundos en el reloj.
- **Configuración → Ventanas**: botones a la derecha (Windows) o círculos de colores a la izquierda (Mac), alto de la barra de título, título centrado y sombras.

Kaze pone **su propia barra de título** a las apps que no traen una bonita (Spotify, Discord, Steam, las de KDE, las antiguas de X11…): con el color del tema, los botones que elijas, doble clic para maximizar, clic con la rueda para cerrar y arrastrar para mover (y encajar en los bordes). Las que dibujan la suya con pestañas (Chrome, Firefox, VS Code) se quedan con la suya. Todo se guarda en `~/.config/kaze/apariencia.json` y se aplica al momento, sin reiniciar nada.

### Widgets del escritorio

Tarjetas encima del fondo y debajo de las ventanas, que se pueden usar:

- **Reloj**: la hora en grande, la fecha y "Buenas noches, …" con tu nombre.
- **Tiempo**: dónde estás (por tu conexión, o la ciudad que elijas), el tiempo de ahora y los próximos 5 días, con iconos dibujados por Kaze. La tarjeta se tiñe del color del cielo. Usa Open-Meteo (gratis, sin cuenta); lo último se guarda en `~/.cache/kaze/tiempo.json` y se ve aunque no haya internet.
- **Música**: lo que suena en Spotify (o en Firefox, Chrome, VLC… cualquier reproductor MPRIS), con carátula, progreso (clic para saltar) y botones. La tarjeta se tiñe del color de la carátula; clic en la carátula abre el reproductor.
- **Sistema**: procesador, memoria y disco en anillos (naranja si pasan del 85 %) y cuánto lleva encendido.
- **Calendario**: el mes, empezando en lunes, con hoy marcado. Clic en el mes vuelve a hoy.
- **Notas**: escribes y se guarda solo en `~/.config/kaze/notas.txt`.

Para **colocarlos**: click derecho en el escritorio (o en un widget) → **Editar widgets**, o Configuración → Widgets → Colocar. Arrástralos: se pegan como imanes a los bordes, al centro y a los otros widgets (salen guías). Abajo hay una barra para añadir o quitar widgets y para volver a la colocación inicial. **Esc** o **Listo** para terminar. Los iconos del escritorio se apartan solos de donde estén los widgets.

En **Configuración → Widgets** se activan y desactivan, se elige la ubicación del tiempo (automática o una ciudad), °C o °F, y el saludo y los segundos del reloj. Se guarda en `~/.config/kaze/widgets.json`.

### Notificaciones

Kaze es el servicio de notificaciones del escritorio (`org.freedesktop.Notifications`), así que Discord, Steam, Chrome, Firefox, Thunderbird o `notify-send` avisan solos:
- **Avisos** abajo a la derecha, encima de la barra: icono y nombre de la app, título, texto (con negrita, cursiva y enlaces), imagen y botones. Se van solos a los 6 segundos (con el ratón encima se quedan); los urgentes se quedan hasta que los quites. Pulsarlos abre lo que diga la app.
- **Centro de notificaciones**: clic en el reloj o **Win+N**. Agrupadas por app, se borran una a una, por app o todas; botón de **No molestar**; y debajo, la fecha y el calendario del mes.
- Al lado del reloj, cuántas hay (o una campana tachada con No molestar).
- **Configuración → Notificaciones**: No molestar, decirlo en la pantalla de bloqueo, silenciar apps concretas y mandar una de prueba. Se guarda en `~/.config/kaze/avisos.json`.

### Pantalla de bloqueo

**Win+L**, el candado del menú inicio, "Bloquear" en Inicio/Apagado del centro de control, antes de suspender (siempre), con `loginctl lock-session` o tras un rato sin usar el equipo (**Configuración → Pantalla de bloqueo**: nunca, 1, 5, 10, 15 o 30 minutos; no salta con un vídeo o un juego a pantalla completa).
- Primero la hora y la fecha en grande sobre tu fondo; pulsa una tecla (si es una letra, ya cuenta para la contraseña) o haz clic: tu foto (`~/.face`) o tu inicial, tu nombre y la contraseña. Avisa si está **Bloq Mayús**, la caja tiembla si la contraseña está mal y Esc vuelve a la hora.
- Abajo: cuántas notificaciones tienes y los botones de suspender, reiniciar y apagar.
- Quien bloquea es el compositor: mientras tanto no se ve ni se puede tocar nada más, ni funcionan los atajos (salvo Ctrl+Alt+Retroceso, que cierra la sesión). Si la shell se cayera, se vuelve a arrancar sola y la pantalla sigue bloqueada.
- La contraseña se comprueba con PAM, como en el inicio de sesión (servicio `kaze`, que trae Kaze OS; si no está, `login`).

### Capturas de pantalla

- **Impr Pant**: la pantalla entera · **Alt+Impr Pant**: la ventana activa · **Win+Mayús+S**: la pantalla se congela y eliges **rectángulo** (arrastras), **ventana** (clic en una) o **pantalla completa**; Esc cancela.
- Se guardan en **Imágenes › Capturas de pantalla**, se **copian al portapapeles** (pégalas en Discord, WhatsApp, un documento…) y sale una notificación con la imagen: clic para abrirla, o **Abrir carpeta**.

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
├── winit.rs       → modo desarrollo: Kaze dentro de una ventana
├── input.rs       → qué pasa al pulsar teclas, mover el ratón o hacer clic
├── animacion.rs   → física de muelle y animación de apertura de ventanas
├── cierre.rs      → animación de cierre (la "foto de despedida")
├── atajos.rs      → atajos de teclado, Alt+Tab y colocar ventanas
├── fondo.rs       → el fondo de pantalla: imagen o color, fundido al cambiar y se guarda en ~/.config/kaze/fondo.json
├── pantalla.rs    → resoluciones, escala (100 %, 125 %…) y pantalla completa
├── render.rs      → qué se pinta en cada pantalla y cuándo (solo cuando algo cambia)
├── sesion.rs      → la sesión real: tarjeta gráfica, monitores, vblank, teclado, ratón y touchpad
├── cursor.rs      → el puntero del ratón (tema del sistema o nuestra flecha)
├── gpu.rs         → las apps comparten su imagen en la GPU (dmabuf) y escalado fraccionado
├── ipc.rs         → el canal con la shell (ventanas, pantalla, fondo)
├── bloqueo.rs     → la pantalla de bloqueo: qué se ve y quién recibe el teclado y el ratón; bloquear tras un rato
├── captura.rs     → la foto de la pantalla (capturas) y copiar imágenes al portapapeles
├── arrastre.rs    → arrastrar ventanas: levantar, encajar al borde y aterrizar
├── decoracion.rs  → la barra de título que Kaze pone a las apps (botones Windows o Mac, sombra) y sus clics
├── xwayland.rs    → apps antiguas de X11 (Steam, juegos, Wine): ventanas, pantalla completa y portapapeles
├── ventana.rs     → lo que Kaze sabe hacer con cualquier ventana, sea Wayland o X11
├── foco.rs        → quién tiene el teclado (una superficie Wayland o una ventana X11)
├── handlers/      → cómo hablamos con las apps (protocolo Wayland)
│   ├── compositor.rs → recibir lo que pintan las apps
│   ├── capas.rs      → barras, menús y escritorio (layer-shell) y a quién va el teclado
│   └── xdg_shell.rs  → ventanas: abrir, cerrar, maximizar, menús emergentes, y quién dibuja la barra de título
└── grabs/         → arrastrar y redimensionar ventanas con el ratón

kaze-shell/src/
├── main.rs            → arranque: barra de tareas y lo que cuenta el compositor
├── menu.rs            → menú inicio con buscador
├── apps.rs            → lector de apps instaladas (.desktop), apps de Kaze y buscador
├── escritorio.rs      → el escritorio: iconos, selección, arrastrar, teclado
├── personalizar.rs    → Configuración: fondo, colores (claro/oscuro y énfasis), pantalla (escala y resolución), ratón y touchpad, barra de tareas, ventanas, widgets, notificaciones y bloqueo
├── avisos/            → notificaciones: el servicio de D-Bus (servidor.rs), los avisos, el centro y sus ajustes
├── bloqueo/           → pantalla de bloqueo: lo que se ve, la contraseña (pam.rs), suspender (logind.rs) y sus ajustes
├── captura.rs         → capturas: recortar (rectángulo, ventana, pantalla), guardar y avisar
├── widgets/mod.rs     → los widgets del escritorio: dónde va cada uno, modo colocar (arrastrar con imán y guías) y la galería
├── widgets/ajustes.rs → qué widgets hay, dónde y sus opciones (~/.config/kaze/widgets.json)
├── widgets/pagina.rs  → Configuración → Widgets
├── widgets/reloj.rs, calendario.rs, tiempo.rs, musica.rs, sistema.rs, notas.rs → cada widget
├── widgets/comun.rs   → la tarjeta, colores para dibujar y fechas en español
├── centro/mod.rs      → el centro de control: mosaicos, volumen, brillo, listas de wifi/bluetooth/sonido, apagar
├── centro/servicios.rs → cómo se habla con el wifi, bluetooth, sonido, brillo, batería…
├── ipc.rs             → conexión con el compositor
└── estilo.css         → el diseño de la shell (como una web)

kaze-archivos/src/
├── main.rs            → arranque (y abrir carpetas o archivos que le pasen)
├── ventana.rs         → la ventana: ruta, buscador, comandos, iconos/lista, menús, teclado, arrastrar
├── lugares.rs         → los sitios del lateral (tus carpetas, papelera, discos)
├── papelera.rs        → restaurar, eliminar para siempre y vaciar
├── comprimir.rs       → ZIP, TAR y TAR.GZ
├── propiedades.rs     → la ficha de Propiedades
└── estilo.css         → el diseño de Archivos

kaze-ui/
├── src/tema.rs        → la apariencia (claro/oscuro, énfasis, barra, ventanas): la vigila y la aplica al momento
├── src/oscuro.css     → los colores del modo oscuro (claro.css: los del claro)
├── src/base.css       → estilos comunes: botones, diálogos, menú de click derecho…
├── src/menu_contextual.rs → el menú de click derecho (en la shell o dentro de una ventana)
├── src/dialogo.rs     → "Cambiar nombre", "¿Eliminar para siempre?", "Propiedades"…
├── src/ventana.rs     → nuestra barra de título con minimizar, maximizar y cerrar (estilo Windows o Mac)
├── src/archivos.rs    → crear, renombrar, copiar, mover y papelera
├── src/portapapeles.rs → copiar/cortar/pegar archivos entre todas las partes de Kaze
├── src/miniaturas.rs  → miniaturas de fotos en otro hilo
├── src/formato.rs     → tamaños, fechas y orden de nombres a la española
├── src/iconos.rs      → nuestros iconos
├── src/sistema.rs     → carpetas del usuario y abrir cosas con su app
└── recursos/          → iconos.py y apps.py dibujan nuestros iconos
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
- [x] **3. XWayland**: apps antiguas, Steam y juegos; pantalla completa por encima de la barra; portapapeles entre X11 y Wayland (`xwayland.rs`)
- [x] **4a. Barra de tareas** con botón de inicio y reloj (`kaze-shell`), y el compositor ya reserva su sitio (protocolo layer-shell, `handlers/capas.rs`)
- [x] **4b. Apps abiertas en la barra** con su icono: clic para traer al frente, clic en la activa para minimizar, rueda del ratón para cerrar (`kaze-compositor/src/ipc.rs`, `kaze-shell/src/ipc.rs`)
- [x] **4c. Menú inicio con buscador**: tecla Windows sola (Ctrl+Alt+Espacio en desarrollo) o botón K; lector de apps `.desktop` y buscador propios (sin tildes ni mayúsculas, "chr" encuentra Chrome); Intro abre, Esc o clic fuera cierra (`kaze-shell/src/menu.rs`, `apps.rs`)
- [x] **4d. Escritorio y clic derecho**: iconos de tu carpeta Escritorio (con miniaturas de fotos y accesos directos `.desktop`), selección con rectángulo, arrastrar iconos, renombrar, copiar/cortar/pegar, papelera; menú de click derecho propio con submenús e iconos propios; ventana **Personalizar** con fondos (los de Kaze, del sistema, tus imágenes y colores, con fundido) y **resolución** con confirmación de 15 s (`escritorio.rs`, `menu_contextual.rs`, `personalizar.rs`)
- [ ] **4e. Notificaciones, pantalla de bloqueo**
- [x] **5. Centro de control**: wifi, Bluetooth, modo avión, modo oscuro, ahorro de energía, sonido (salida y micrófono), brillo, batería y apagar (`kaze-shell/src/centro/`)
- [x] **6a. Rendimiento**: se pinta solo cuando algo cambia (en reposo, la CPU no hace nada), versión optimizada por defecto, imágenes de las apps directamente en la GPU (dmabuf) (`render.rs`, `gpu.rs`)
- [x] **6b. Sesión real** (primera versión): Kaze sobre la tarjeta gráfica, al ritmo del monitor, varios monitores lado a lado con conexión en caliente, puntero propio, cambio de terminal, por software si no hay aceleración; sesión "Kaze" en el inicio de sesión (`sesion.rs`)
- [x] **6c. Escala** 100–250 % con escalado fraccionado, y **ratón y touchpad** (velocidad, tocar para clic, desplazamiento natural, zurdos…) en Configuración
- [ ] **6d. Juegos y apps X11**: ~~XWayland~~ (hecho), bloquear el ratón en juegos, compartir pantalla (portal)
- [x] **7a. Kaze Archivos**: explorador propio con lateral, ruta con migas, buscador, vistas de iconos y lista (ordenable por columnas), miniaturas, copiar/cortar/pegar, arrastrar y soltar, renombrar, papelera con restaurar, comprimir y extraer, propiedades (`kaze-archivos`)
- [x] **7b. Configuración**: fondo de pantalla, **modo claro y oscuro** para todo Kaze, y pantalla (`personalizar.rs`, `kaze-ui/src/tema.rs`)
- [x] **7d. Personalización**: color de énfasis, barra de tareas (alineación, tamaño, segundos) y **barras de título propias de Kaze** para las apps que no traen una bonita, con botones estilo Windows o Mac (`decoracion.rs`)
- [x] **7e. Widgets del escritorio**: reloj, tiempo, música (MPRIS), sistema, calendario y notas; se colocan arrastrando, con imán y guías (`kaze-shell/src/widgets/`)
- [x] **7f. Notificaciones, pantalla de bloqueo y capturas** (`avisos/`, `bloqueo/`, `captura.rs`)
- [ ] **7c. Más apps Kaze**: centro de ajustes completo, bienvenida, visor de fotos, editor de texto
- [ ] **8. Instalador Kaze y primer arranque**

---

## Créditos

Kaze Compositor parte del ejemplo mínimo *smallvil* de [Smithay](https://github.com/Smithay/smithay) (licencia MIT, ver `LICENSE-smithay.txt`).
