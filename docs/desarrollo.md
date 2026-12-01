# Kaze Desktop 風 — guía de desarrollo

> La portada del proyecto (en inglés) es el [README](../README.md). Esta es la guía completa para compilarlo, probarlo y tocarlo.

El escritorio de **Kaze OS**: compositor, shell, apps e instalador, hechos por nosotros.

Contiene:
- **Kaze Compositor** (`kaze-compositor/`): el corazón visual. Dibuja las ventanas, recibe teclado y ratón y hace todas las animaciones. Escrito en **Rust** sobre **Smithay**, la misma base que COSMIC y niri.
- **Kaze Shell** (`kaze-shell/`): la barra de tareas, el menú inicio, el escritorio con su click derecho y la Configuración. Es un programa aparte (como explorer.exe en Windows): si falla, se reinicia y tus ventanas siguen ahí. Hecho en **Rust + GTK4** y con el **diseño en CSS**, como una web.
- **Kaze Archivos** (`kaze-archivos/`): el explorador de archivos.
- **Kaze Portal** (`kaze-portal/`): lo que Kaze ofrece a las apps de Flatpak: la ventana de elegir archivos (Abrir, Guardar como…), el modo claro/oscuro y "no apagues la pantalla".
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

**Kaze ya viene dentro de Kaze OS**: cada vez que GitHub compila Kaze OS, coge lo último de este repo, lo compila y lo mete en el sistema (`/usr/bin/kaze-*`). En un equipo recién instalado, la pantalla de inicio de sesión ya tiene elegida la sesión **Kaze**. Para tener la última versión: `sudo bootc upgrade` y reinicia (o espera a que se actualice solo).

**Modo desarrollo** (probar tus cambios sin esperar a que se compile Kaze OS):
1. Compila con `./kaze.sh --compilar` (dentro de la caja). A partir de ahí, la sesión **Kaze** usa **tu versión** en vez de la del sistema. Si tu versión se cae nada más arrancar, entra la del sistema para que no te quedes fuera.
2. Cierra sesión (Ctrl+Alt+Retroceso) y entra en **Kaze**.
3. Para volver a la versión de Kaze OS: `./kaze.sh --sistema`.

Lo que pasa se guarda en `~/.local/state/kaze/sesion.log` (y la vez anterior, en `sesion.anterior.log`). Para salir: Inicio/Apagado → Cerrar sesión, o **Ctrl+Alt+Retroceso**. **Ctrl+Alt+F1…F12** cambia a otra terminal. Las apps antiguas de X11 (Steam, juegos, Wine…) funcionan por **XWayland**, que arranca solo con Kaze.

**Cada vez que subes cambios**, GitHub comprueba que Kaze compila y pasa las pruebas (pestaña **Actions → Compilar Kaze Desktop**; si sale en rojo, algo se ha roto). Kaze OS coge lo último en su compilación diaria, o al momento si lanzas a mano **Compilar Kaze OS** en el repo `kaze-os`. Para que se lance solo al subir cambios (opcional): en GitHub → Settings → Developer settings → **Fine-grained tokens** → Generate new token, solo para el repo `kaze-os`, con permiso **Actions: Read and write**; copia el token y guárdalo en este repo (`kaze-desktop`) en Settings → Secrets and variables → Actions → New repository secret, con el nombre `KAZE_OS_TOKEN`.

Al entrar, Kaze arranca lo que necesita una sesión: el **llavero de contraseñas**, los **portales** y los servicios del usuario (`kaze-session.target`), y las **apps de inicio**.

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

### Pedir permiso de administrador

Cuando una app necesita hacer algo del sistema (instalar desde la tienda, montar un disco interno, cambiar la hora, `pkexec`…), la pantalla se oscurece y sale la ventana de **Se necesita permiso**: qué se pide, qué programa lo pide (y los detalles técnicos, desplegando), quién puede darlo (si hay varios administradores, se elige) y la contraseña. Si está mal, tiembla y se vuelve a intentar; **Esc** o **Cancelar** lo deniega. Es el "agente de polkit" de Kaze (`kaze-shell/src/permisos/`): solo polkit puede abrir esta ventana, y la contraseña la comprueba polkit, no Kaze.

### Llavero de contraseñas

Chrome, Discord, Steam, VS Code… guardan tus sesiones y contraseñas **cifradas** en el llavero (gnome-keyring). Se abre solo al iniciar sesión con tu contraseña, así que no te la pide nadie. Si no se abrió (por ejemplo, con inicio de sesión automático), se abre al desbloquear la pantalla. Para que las apps de navegador lo usen, Kaze se presenta como `Kaze:GNOME` (si no, las guardan sin cifrar).

### Elegir archivos en las apps (portales)

En las apps de Flatpak (Chrome, Discord, LibreOffice, Spotify…), **Abrir**, **Guardar como** y **Subir archivo** abren la ventana de Kaze: con nuestra barra de título y colores, el lateral con tus carpetas y discos, filtros por tipo, varios a la vez, y "¿Reemplazar?" si ya existe. La app solo puede tocar lo que elijas. Además, las apps siguen el **modo claro u oscuro** y el **color de énfasis** de Kaze, y las que ponen vídeos o llamadas pueden pedir que **no se apague la pantalla**. Lo demás (abrir con…, imprimir) lo hace el portal de GTK. Configuración: `sistema/usr/share/xdg-desktop-portal/kaze-portals.conf`.

### USB y discos externos

Al conectar un pendrive o un disco externo **se abre solo** y sale un aviso con **Abrir** (en Kaze Archivos) y **Expulsar**. Mientras esté conectado, sale su icono en la barra y aparece arriba del centro de control con su tamaño, para abrirlo o **expulsarlo** (si hay algo abierto en él, te lo dice). Al expulsar, se apaga y te avisa de que ya lo puedes quitar. Los discos de dentro del equipo no se tocan. Lo hace UDisks, como en cualquier Linux (`kaze-shell/src/unidades.rs`).

### Apps al iniciar sesión

**Configuración → Apps al iniciar sesión**: las que se abren solas al entrar, con un interruptor para cada una, **Añadir app** (buscador entre las instaladas) y quitar. Discord, Steam o Spotify se añaden aquí solas cuando marcas "abrir al iniciar". Usa las carpetas de siempre (`~/.config/autostart` y `/etc/xdg/autostart`); las que son solo para otro escritorio (KDE, GNOME) no se abren en Kaze. Se abren una vez por sesión, aunque la barra se reinicie.

### Energía

**Configuración → Energía** (como en Windows, distinto con batería y enchufado):
- **Apagar la pantalla** tras 1, 2, 5, 10, 15 o 30 minutos sin usar el equipo (o nunca). Una tecla o mover el ratón la enciende. Con la pantalla bloqueada, se apaga al minuto.
- **Suspender** tras 5 minutos… 2 horas (o nunca). Por defecto: enchufado no se suspende solo; con batería, a los 15 minutos.
- **Modo de energía**: Ahorro, Equilibrado o Rendimiento.
- **Batería**: aviso al 20 % (y se pone el **ahorro de batería**, que se quita al enchufar) y aviso urgente al 10 %.
- **Ahora mismo**: qué app impide apagar la pantalla (un vídeo en Chrome, una llamada…). Mientras una app lo pida, haya algo a pantalla completa o un programa lo pida a logind, no se apaga ni se suspende.

Quien apaga la pantalla y suspende es el compositor (`energia.rs`); la shell decide los minutos según la batería (UPower) y lleva la cuenta de las apps que piden que no (`org.freedesktop.ScreenSaver`, `kaze-shell/src/energia/`). Se guarda en `~/.config/kaze/energia.json`.

---

## Tu primera modificación

Abre `kaze-compositor/src/winit.rs` y busca esto:
```rust
const KAZE_FONDO: [f32; 4] = [0.055, 0.055, 0.063, 1.0];
```
Es el color de fondo: `[rojo, verde, azul, opacidad]`, de 0.0 a 1.0. Cámbialo, por ejemplo a `[0.2, 0.0, 0.3, 1.0]`, guarda y vuelve a hacer `./kaze.sh`. Acabas de cambiar tu sistema operativo.

Para editar código dentro de la VM: `kate archivo.rs` (el editor de KDE) o instala VS Code desde Discover.

### Bienvenida de Kaze (primer arranque)

Lo primero que ves al encender un Kaze OS recién instalado, como en Windows: a pantalla completa sobre tu fondo difuminado, un "Hola" en muchos idiomas y luego, paso a paso:

1. **Idioma**: al pulsar Siguiente, la Bienvenida sigue en ese idioma (español, català, euskara, galego, English, français, Deutsch, italiano, português); el resto de Kaze, de momento, en español
2. **Región y hora**: país, zona horaria (con su hora de allí) y hora automática
3. **Teclado**: cambia al momento y lo pruebas escribiendo
4. **Red**: cable o wifi (con contraseña)
5. **Tu cuenta**: nombre, usuario, contraseña (te dice si es floja) y nombre del equipo
6. **Privacidad**: ubicación, avisos en la pantalla de bloqueo, bloquear al no usar el equipo
7. **Personaliza**: claro u oscuro, color de énfasis, fondo y barra centrada o a la izquierda (todo cambia al momento)
8. **Escritorio**: qué widgets quieres (reloj, tiempo, música, sistema, calendario, notas)
9. **Apps**: elige de Flathub (Firefox, Telegram, OBS, GIMP, Godot, VS Code…)
10. **Resumen** con "Cambiar" en cada cosa, y **Terminar**

Cómo funciona: si al arrancar no hay ninguna cuenta de persona, `kaze-bienvenida-preparar.service` hace que entre sola una cuenta temporal (`kaze-bienvenida`), y Kaze solo enseña la Bienvenida (`KAZE_BIENVENIDA=1`: sin barra y sin bloqueo). Al terminar crea tu cuenta (AccountsService) y pone idioma, teclado, hora y nombre del equipo (localed, timedated, hostnamed); una regla de polkit le deja hacerlo sin contraseña, y solo hasta que termina. Luego `kaze-bienvenida-fin.service` pasa tus ajustes a tu cuenta, deja las apps instalándose (`kaze-bienvenida-apps.service`, reintenta si no hay Internet) y vuelve a la pantalla de inicio de sesión con tu cuenta elegida (`kaze-shell/src/bienvenida/`, `sistema/usr/libexec/kaze-bienvenida-*`).

**Probarla en tu sesión** (modo prueba, no toca tu cuenta ni el sistema; cambia tu apariencia y las apps se instalan solo para ti): **Configuración → Bienvenida de Kaze** (abajo del todo) o `kaze-shell --bienvenida`. Esc o la X para salir.

**Probarla de verdad** (crea una cuenta nueva): `sudo /usr/libexec/kaze-bienvenida-preparar --forzar && sudo systemctl restart display-manager`.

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
├── atajos.rs      → atajos de teclado y colocar ventanas (maximizar, media pantalla, mostrar escritorio)
├── selector.rs    → el selector de Alt+Tab: icono, título y miniatura de cada ventana (también las minimizadas)
├── memoria.rs     → cada app se abre donde la dejaste, y ninguna ventana se queda fuera de la pantalla
├── disposicion.rs → varias pantallas: cuáles se usan (ampliar, duplicar, solo una), dónde va cada una y cuál es la principal
├── fondo.rs       → el fondo de pantalla: imagen o color, fundido al cambiar y se guarda en ~/.config/kaze/fondo.json
├── pantalla.rs    → resoluciones, escala (100 %, 125 %…) y pantalla completa
├── render.rs      → qué se pinta en cada pantalla y cuándo (solo cuando algo cambia)
├── sesion.rs      → la sesión real: tarjeta gráfica, monitores, vblank, teclado, ratón y touchpad
├── cursor.rs      → el puntero del ratón: los punteros de Kaze, los mismos y al mismo tamaño en todas las apps
├── gpu.rs         → las apps comparten su imagen en la GPU (dmabuf) y escalado fraccionado
├── ipc.rs         → el canal con la shell (ventanas, pantalla, fondo)
├── bloqueo.rs     → la pantalla de bloqueo: qué se ve y quién recibe el teclado y el ratón
├── energia.rs     → bloquear, apagar la pantalla y suspender tras un rato sin usar el equipo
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
├── tareas.rs          → las apps de la barra de tareas: fijadas y abiertas, clic derecho
├── ventanas.rs        → qué ventana es de qué app (iconos, y traer al frente la que ya está abierta)
├── iconos_apps.rs     → el icono de cada app, esté en el tema que esté
├── cuenta.rs          → Configuración → Tu cuenta: nombre, foto y contraseña o PIN (la cambia `sistema/usr/libexec/kaze-clave`)
├── monitores.rs       → Configuración → Pantalla con varias pantallas: el dibujo donde se colocan arrastrándolas
├── actualizaciones.rs → Configuración → Actualizaciones: versión, buscar y descargar, novedades y volver a la anterior (`sistema/usr/libexec/kaze-actualizar`)
├── grafica.rs         → Configuración → Gráfica: qué tarjeta hay, con qué driver va, cómo rinde, y los drivers de NVIDIA (los instala `sistema/usr/libexec/kaze-grafica`)
├── escritorio.rs      → el escritorio: iconos, selección, arrastrar, teclado
├── personalizar.rs    → Configuración: fondo, colores (claro/oscuro y énfasis), pantalla (escala y resolución), ratón y touchpad, barra de tareas, ventanas, widgets, notificaciones y bloqueo
├── avisos/            → notificaciones: el servicio de D-Bus (servidor.rs), los avisos, el centro y sus ajustes
├── bloqueo/           → pantalla de bloqueo: lo que se ve, la contraseña (pam.rs), suspender (logind.rs), abrir el llavero (llavero.rs) y sus ajustes
├── permisos/          → la ventana de "Se necesita permiso" (agente de polkit) y cómo se habla con polkit (polkit.rs)
├── unidades.rs        → USB y discos externos: montar al conectar, avisar y expulsar (UDisks)
├── autoarranque/      → apps al iniciar sesión y su página de Configuración
├── energia/           → minutos de pantalla y suspender, batería baja, apps que piden no apagar (salvapantallas.rs) y la página de Energía
├── vivo.rs            → ¿estamos en la ISO de Kaze OS? (entonces solo sale el instalador)
├── apps_pendientes.rs → avisa cuando se instalan (en segundo plano) las apps elegidas en la Bienvenida
├── apps_qt.rs         → las apps de Qt/KDE (Dolphin, Okular…) siguen el tema de Kaze: escribe kdeglobals y los esquemas KazeClaro/KazeOscuro y avisa a las abiertas
├── instalador/        → el instalador de Kaze OS (lo único que se ve al arrancar la ISO): comprobar el equipo, wifi (red.rs), elegir disco, confirmar, instalar y reiniciar
│                        (discos.rs: los discos según lsblk; progreso.rs: entender la salida de bootc; el trabajo lo hace sistema/usr/libexec/kaze-instalar)
├── bienvenida/        → la Bienvenida del primer arranque: los pasos (mod.rs), idiomas, países, teclados y apps (datos.rs), sus textos en 9 idiomas (textos.rs) y lo que cambia en el sistema por D-Bus (sistema.rs)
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

kaze-portal/src/
├── main.rs            → arranca cuando una app lo necesita (D-Bus) y se queda el nombre del portal de Kaze
├── selector.rs        → la ventana de elegir archivos (Abrir, Guardar como, elegir carpeta)
├── ajustes.rs         → modo claro/oscuro y color de énfasis para las apps
├── inhibir.rs         → "no apagues la pantalla" para las apps de Flatpak
└── estilo.css         → el aspecto de la ventana de elegir archivos

sistema/               → lo que se instala en el sistema junto a los programas (instalar.sh):
                         portales, servicio de D-Bus, kaze-session.target, Archivos para abrir carpetas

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
└── recursos/          → iconos.py y apps.py dibujan nuestros iconos; cursores.py, los punteros (sistema/usr/share/icons/Kaze)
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
- [x] **4b. Apps abiertas en la barra** con su icono: clic para traer al frente, clic en la activa para minimizar, Mayús+clic o rueda del ratón para otra ventana, botón derecho para cerrar o fijar (`kaze-compositor/src/ipc.rs`, `kaze-shell/src/ipc.rs`)
- [x] **4c. Menú inicio con buscador**: tecla Windows sola (Ctrl+Alt+Espacio en desarrollo) o botón K; lector de apps `.desktop` y buscador propios (sin tildes ni mayúsculas, "chr" encuentra Chrome); Intro abre, Esc o clic fuera cierra (`kaze-shell/src/menu.rs`, `apps.rs`)
- [x] **4d. Escritorio y clic derecho**: iconos de tu carpeta Escritorio (con miniaturas de fotos y accesos directos `.desktop`), selección con rectángulo, arrastrar iconos, renombrar, copiar/cortar/pegar, papelera; menú de click derecho propio con submenús e iconos propios; ventana **Personalizar** con fondos (los de Kaze, del sistema, tus imágenes y colores, con fundido) y **resolución** con confirmación de 15 s (`escritorio.rs`, `menu_contextual.rs`, `personalizar.rs`)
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
- [x] **7g. Sistema base**: Kaze dentro de Kaze OS (sesión por defecto), permisos de administrador (polkit), llavero de contraseñas, portales (elegir archivos, tema, no apagar), USB, apps al iniciar sesión y energía (apagar pantalla, suspender, batería)
- [ ] **7c. Más apps Kaze**: centro de ajustes completo, visor de fotos, editor de texto
- [x] **8a. Bienvenida (primer arranque)**: idioma, región y hora, teclado, red, tu cuenta, privacidad, tema, color, fondo y apps (`kaze-shell/src/bienvenida/`)
- [x] **8b. ISO de Kaze OS**: arranca desde un USB sin tocar el disco y abre el instalador (la ISO se hace en `fersegv/kaze-os`, carpeta `vivo/`)
- [x] **8d. Como en Windows**: Alt+Tab con icono, título y las minimizadas; abrir una app ya abierta trae su ventana; cada app recuerda dónde la dejaste; maximizar llega hasta la barra de tareas; las esquinas y los bordes de la pantalla se pueden pulsar sin apuntar; apps fijadas y clic derecho en la barra; punteros propios (`selector.rs`, `memoria.rs`, `tareas.rs`, `ventanas.rs`, `cursor.rs`)
- [x] **8c. Instalador propio**: la ISO arranca directamente en el instalador (sin escritorio) y lleva Kaze OS dentro: instala sin Internet (`bootc install to-disk` desde `/usr/share/kaze/imagen`), ya comprimido, y deja puesto el menú de arranque "Kaze OS / Windows" (`sistema/usr/libexec/kaze-menu-arranque`). Código: `kaze-shell/src/instalador/`, `sistema/usr/libexec/kaze-instalar`. Al terminar la Bienvenida se entra directamente en Kaze; las apps que elijas en ella se instalan en segundo plano (no hay apps obligatorias). Fuera de la ISO, `kaze-shell --instalar` es una demostración que no toca nada

---

## Créditos

Kaze Compositor parte del ejemplo mínimo *smallvil* de [Smithay](https://github.com/Smithay/smithay) (licencia MIT, ver `LICENSE-smithay.txt`).
