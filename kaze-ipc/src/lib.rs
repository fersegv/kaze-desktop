//! El idioma en que se hablan Kaze Compositor y Kaze Shell.
//!
//! Van por un socket de Unix, un mensaje JSON por línea. El compositor le cuenta
//! cosas a la shell (`Evento`) y la shell le pide cosas al compositor (`Orden`).
//! La ruta del socket está en la variable de entorno `KAZE_IPC`.

use serde::{Deserialize, Serialize};

/// Variable de entorno con la ruta del socket.
pub const VARIABLE_SOCKET: &str = "KAZE_IPC";

/// Una ventana abierta, tal como la ve la barra de tareas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InfoVentana {
    /// Número único de la ventana mientras esté abierta
    pub id: u64,
    /// Título (lo que sale en la barra de título de la app)
    pub titulo: String,
    /// Identificador de la app (ej. "org.kde.dolphin", "foot"); sirve para buscar su icono
    pub app_id: String,
    /// ¿Tiene el teclado ahora mismo?
    pub activa: bool,
    /// ¿Está minimizada?
    pub minimizada: bool,
    /// Si es un juego de Steam, su número (con él se encuentra su icono)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam: Option<u32>,
}

/// Qué hay de fondo de pantalla.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Fondo {
    /// El fondo de Kaze que viene de serie
    #[default]
    Kaze,
    /// Una imagen (PNG, JPG o WebP)
    Imagen { ruta: String },
    /// Un color liso
    Color { rojo: u8, verde: u8, azul: u8 },
}

/// Modo de color del sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tema {
    #[default]
    Oscuro,
    Claro,
}

/// Color de énfasis: botones activos, selecciones, interruptores, la ventana activa…
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Acento {
    #[default]
    Azul,
    Morado,
    Rosa,
    Rojo,
    Naranja,
    Verde,
    Turquesa,
    Grafito,
}

impl Acento {
    pub const TODOS: [Acento; 8] = [
        Acento::Azul,
        Acento::Morado,
        Acento::Rosa,
        Acento::Rojo,
        Acento::Naranja,
        Acento::Verde,
        Acento::Turquesa,
        Acento::Grafito,
    ];

    pub fn nombre(self) -> &'static str {
        match self {
            Acento::Azul => "Azul",
            Acento::Morado => "Morado",
            Acento::Rosa => "Rosa",
            Acento::Rojo => "Rojo",
            Acento::Naranja => "Naranja",
            Acento::Verde => "Verde",
            Acento::Turquesa => "Turquesa",
            Acento::Grafito => "Grafito",
        }
    }

    /// El color (rojo, verde, azul) para cada modo: más intenso en claro, más suave
    /// en oscuro, para que se lea bien sobre el fondo.
    pub fn rgb(self, tema: Tema) -> (u8, u8, u8) {
        let (claro, oscuro) = match self {
            Acento::Azul => ((0x2f, 0x64, 0xd6), (0x8f, 0xb0, 0xf0)),
            Acento::Morado => ((0x74, 0x4c, 0xd4), (0xb9, 0x9e, 0xf5)),
            Acento::Rosa => ((0xc2, 0x3f, 0x7e), (0xf2, 0x9b, 0xc4)),
            Acento::Rojo => ((0xc7, 0x3a, 0x3a), (0xf2, 0x9c, 0x9c)),
            Acento::Naranja => ((0xc8, 0x62, 0x14), (0xf5, 0xb0, 0x78)),
            Acento::Verde => ((0x2b, 0x86, 0x52), (0x8f, 0xd6, 0xa8)),
            Acento::Turquesa => ((0x0e, 0x85, 0x8e), (0x80, 0xd3, 0xd8)),
            Acento::Grafito => ((0x55, 0x5b, 0x66), (0xb8, 0xbe, 0xc8)),
        };
        match tema {
            Tema::Claro => claro,
            Tema::Oscuro => oscuro,
        }
    }

    /// El texto que va encima del color de énfasis.
    pub fn rgb_texto(tema: Tema) -> (u8, u8, u8) {
        match tema {
            Tema::Claro => (0xff, 0xff, 0xff),
            Tema::Oscuro => (0x10, 0x10, 0x14),
        }
    }
}

/// Dónde van el botón de inicio y las apps en la barra de tareas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AlineacionBarra {
    /// En el centro, como en Windows 11
    #[default]
    Centro,
    /// A la izquierda, como en Windows 10
    Izquierda,
}

/// Tamaño de la barra de tareas y de sus iconos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TamanoBarra {
    Pequena,
    #[default]
    Normal,
    Grande,
}

impl TamanoBarra {
    /// Alto de la barra en píxeles
    pub fn alto(self) -> i32 {
        match self {
            TamanoBarra::Pequena => 40,
            TamanoBarra::Normal => 48,
            TamanoBarra::Grande => 56,
        }
    }

    /// Tamaño de los iconos
    pub fn icono(self) -> i32 {
        match self {
            TamanoBarra::Pequena => 20,
            TamanoBarra::Normal => 24,
            TamanoBarra::Grande => 28,
        }
    }
}

/// La barra de tareas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Barra {
    pub alineacion: AlineacionBarra,
    pub tamano: TamanoBarra,
    /// Mostrar también los segundos en el reloj
    pub segundos: bool,
}

/// Cómo son los botones de las barras de título que dibuja Kaze.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BotonesVentana {
    /// Minimizar, maximizar y cerrar a la derecha, cuadrados
    #[default]
    Windows,
    /// Tres círculos de colores a la izquierda
    Mac,
}

/// Alto de las barras de título que dibuja Kaze.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AltoTitulo {
    Compacta,
    #[default]
    Normal,
    Grande,
}

impl AltoTitulo {
    pub fn pixeles(self) -> i32 {
        match self {
            AltoTitulo::Compacta => 32,
            AltoTitulo::Normal => 40,
            AltoTitulo::Grande => 46,
        }
    }
}

/// Las ventanas: barras de título (las de las apps que no traen la suya) y sombras.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ventanas {
    pub botones: BotonesVentana,
    pub alto: AltoTitulo,
    /// Título centrado (si no, a la izquierda junto al borde)
    pub titulo_centrado: bool,
    /// Sombra suave alrededor de las ventanas
    pub sombras: bool,
    /// Una raya del color de énfasis encima de la ventana activa
    #[serde(default)]
    pub raya_activa: bool,
}

impl Default for Ventanas {
    fn default() -> Self {
        Ventanas {
            botones: BotonesVentana::default(),
            alto: AltoTitulo::default(),
            titulo_centrado: false,
            sombras: true,
            raya_activa: false,
        }
    }
}

/// Lo que se guarda en `~/.config/kaze/apariencia.json` (lo leen todas las partes de Kaze).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Apariencia {
    pub tema: Tema,
    pub acento: Acento,
    pub barra: Barra,
    pub ventanas: Ventanas,
}

/// Una resolución de pantalla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modo {
    pub ancho: i32,
    pub alto: i32,
}

/// Qué se hace con varias pantallas conectadas (como Windows+P en Windows).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum ModoPantallas {
    /// Cada pantalla enseña una parte del escritorio
    #[default]
    Ampliar,
    /// Todas enseñan lo mismo
    Duplicar,
    /// Solo se usa una; las demás se apagan
    Solo { pantalla: String },
}

/// Si una pantalla puede ir al ritmo del juego (frecuencia variable: FreeSync,
/// G-Sync, VRR).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Variable {
    /// No sabe, o no por este cable
    #[default]
    No,
    Si,
    /// Sabe, pero la tarjeta gráfica no ha dejado encenderla
    Rechazada,
}

/// Una pantalla conectada al equipo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InfoMonitor {
    /// El nombre de su conexión ("eDP-1", "HDMI-A-1"…): con él se le dan órdenes
    pub nombre: String,
    /// La del propio portátil
    pub interna: bool,
    /// Se está usando (apagada: por el modo elegido o por tener la tapa cerrada)
    pub encendida: bool,
    /// La principal: donde están la barra de tareas y el menú
    pub principal: bool,
    /// Dónde está en el escritorio y lo que ocupa, en píxeles lógicos
    pub x: i32,
    pub y: i32,
    pub ancho: i32,
    pub alto: i32,
    /// Su resolución y las que admite
    pub actual: Modo,
    pub modos: Vec<Modo>,
    /// Su frecuencia (Hz) y las que admite con esa resolución, de mayor a menor
    pub frecuencia: i32,
    pub frecuencias: Vec<i32>,
    /// Si puede ir al ritmo del juego
    #[serde(default)]
    pub variable: Variable,
}

/// Cómo está la pantalla ahora mismo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InfoPantalla {
    /// Resolución actual
    pub actual: Modo,
    /// Resoluciones que se pueden elegir
    pub modos: Vec<Modo>,
    /// El fondo de pantalla puesto
    pub fondo: Fondo,
    /// Kaze corre dentro de una ventana (modo desarrollo)
    pub en_ventana: bool,
    /// La ventana de desarrollo ocupa toda la pantalla
    pub pantalla_completa: bool,
    /// Escala de la pantalla: 1.0 = 100 %, 1.25 = 125 %…
    #[serde(default = "escala_normal")]
    pub escala: f64,
    /// Frecuencia actual, en Hz (0 si no se sabe)
    #[serde(default)]
    pub frecuencia: i32,
    /// Frecuencias que admite el monitor con esta resolución, de mayor a menor
    #[serde(default)]
    pub frecuencias: Vec<i32>,
    /// Todas las pantallas conectadas (vacío en modo desarrollo)
    #[serde(default)]
    pub monitores: Vec<InfoMonitor>,
    /// Qué se hace cuando hay varias
    #[serde(default)]
    pub modo_pantallas: ModoPantallas,
    /// El juego a pantalla completa va directo al monitor, sin pasar por Kaze
    #[serde(default = "encendido")]
    pub directo: bool,
    /// Con un juego a pantalla completa, el monitor va a su ritmo
    #[serde(default = "encendido")]
    pub variable: bool,
    /// Cuánto se mueve Kaze: el estilo elegido y lo que está encendido
    #[serde(default)]
    pub efectos: InfoEfectos,
    /// Con qué se pinta la pantalla: con la gráfica o con el procesador
    #[serde(default)]
    pub grafica: InfoGrafica,
}

/// Con qué pinta Kaze (y las apps) la pantalla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Pintado {
    /// Con la gráfica, salvo que no rinda: entonces, con el procesador
    #[default]
    Auto,
    /// Siempre con el procesador
    Procesador,
    /// Siempre con la gráfica
    Grafica,
}

/// Por qué se está pintando con el procesador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotivoProcesador {
    /// Se ha elegido en Configuración
    Elegido,
    /// La gráfica va con un driver con el que no rinde
    DriverFlojo,
    /// No hay aceleración (una máquina virtual, por ejemplo)
    SinAceleracion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct InfoGrafica {
    /// Lo elegido (se aplica al volver a iniciar sesión)
    pub pintado: Pintado,
    /// Si ahora se pinta con el procesador, por qué
    pub con_procesador: Option<MotivoProcesador>,
    /// El driver que lleva la pantalla ("nvidia", "nouveau", "amdgpu", "i915"…)
    pub driver: String,
}

/// Cuánto se mueve Kaze.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Estilo {
    /// Todo lo que hace a Kaze suyo
    #[default]
    Tinta,
    /// El mismo aspecto, con movimientos cortos
    Sencillo,
    /// Todo al instante
    SinEfectos,
}

/// Cuándo se usa el modo ligero (los efectos, en su versión barata).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Ligero {
    /// Lo decide Kaze según la gráfica del equipo
    #[default]
    Auto,
    Siempre,
    Nunca,
}

/// Cada cosa que se puede encender o apagar por separado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Efecto {
    /// Las ventanas se animan al abrirse y al cerrarse
    Ventanas,
    /// La ventana se levanta un poco mientras se arrastra
    Arrastre,
    /// Los efectos siguen igual con el equipo desenchufado
    ConBateria,
}

/// Por qué están los efectos a medio gas ahora mismo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pausa {
    /// Hay un juego a pantalla completa
    Juego,
    /// El equipo va con batería
    Bateria,
}

/// El estilo elegido, lo que está encendido y cómo está la cosa ahora.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InfoEfectos {
    pub estilo: Estilo,
    pub ventanas: bool,
    pub arrastre: bool,
    pub con_bateria: bool,
    pub ligero: Ligero,
    /// Si el modo ligero está puesto ahora (lo haya elegido alguien o Kaze)
    pub ligero_ahora: bool,
    /// Si el equipo tiene batería (un portátil)
    pub hay_bateria: bool,
    pub pausa: Option<Pausa>,
}

impl Default for InfoEfectos {
    fn default() -> Self {
        InfoEfectos {
            estilo: Estilo::Tinta,
            ventanas: true,
            arrastre: true,
            con_bateria: false,
            ligero: Ligero::Auto,
            ligero_ahora: false,
            hay_bateria: false,
            pausa: None,
        }
    }
}

fn escala_normal() -> f64 {
    1.0
}

fn encendido() -> bool {
    true
}

/// Escalas que se pueden elegir (como en Windows).
pub const ESCALAS: [f64; 7] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5];

/// Ajustes del ratón y el touchpad (se guardan en ~/.config/kaze/entrada.json).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entrada {
    /// Velocidad del puntero con ratón: de -1.0 (lento) a 1.0 (rápido)
    pub velocidad_raton: f64,
    /// Aceleración del ratón ("mejorar precisión del puntero" en Windows)
    pub aceleracion_raton: bool,
    /// La rueda del ratón al revés (como en un móvil)
    pub natural_raton: bool,
    /// Velocidad del puntero con touchpad: de -1.0 a 1.0
    pub velocidad_touchpad: f64,
    /// Tocar el touchpad para hacer clic
    pub toque_para_clic: bool,
    /// Desplazamiento natural en el touchpad (como en un móvil)
    pub natural_touchpad: bool,
    /// Desactivar el touchpad mientras escribes
    pub ignorar_al_escribir: bool,
    /// Botones del ratón intercambiados (para zurdos)
    pub zurdo: bool,
}

impl Default for Entrada {
    fn default() -> Self {
        Entrada {
            velocidad_raton: 0.0,
            aceleracion_raton: true,
            natural_raton: false,
            velocidad_touchpad: 0.0,
            toque_para_clic: true,
            natural_touchpad: true,
            ignorar_al_escribir: true,
            zurdo: false,
        }
    }
}

/// Un rectángulo en el escritorio (en píxeles lógicos, desde la esquina de arriba a
/// la izquierda de la pantalla principal).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Zona {
    pub x: i32,
    pub y: i32,
    pub ancho: i32,
    pub alto: i32,
}

/// Qué captura de pantalla se ha pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoCaptura {
    /// Impr Pant: la pantalla entera
    Pantalla,
    /// Alt+Impr Pant: la ventana activa
    Ventana,
    /// Windows+Mayús+S: elegir una zona, una ventana o la pantalla
    Recorte,
}

/// Lo que el compositor le cuenta a la shell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "evento", rename_all = "snake_case")]
pub enum Evento {
    /// La lista completa de ventanas abiertas (se manda cada vez que algo cambia)
    Ventanas { lista: Vec<InfoVentana> },
    /// Se ha pulsado la tecla Windows: abrir o cerrar el menú inicio
    AlternarMenu,
    /// Se ha hecho clic fuera del menú: cerrarlo
    CerrarMenu,
    /// Windows+A: abrir o cerrar el centro de control
    AlternarCentro,
    /// La pantalla o el fondo han cambiado (se manda al conectar y con cada cambio)
    Pantalla { info: InfoPantalla },
    /// La pantalla se ha bloqueado (Windows+L, sin usar un rato…): enseñar la pantalla
    /// de bloqueo. Se repite al conectar si sigue bloqueada.
    Bloquear,
    /// Windows+N: abrir o cerrar el centro de notificaciones
    AlternarAvisos,
    /// Windows+P: elegir qué hacer con varias pantallas
    ElegirPantallas,
    /// Windows+Alt+R: empezar a grabar la pantalla donde está el ratón (se dice
    /// su nombre), o parar si ya se estaba grabando
    Grabar { pantalla: String },
    /// Hay (o ya no hay) un juego delante: mientras tanto la shell no gasta en
    /// lo que no se ve. Se repite al conectar.
    Juego { activo: bool },
    /// A la gráfica le cuesta pintar el escritorio: Kaze ha pasado al modo ligero
    GraficaJusta,
    /// Cuántas imágenes ha pintado Kaze en el último segundo, entre todas las
    /// pantallas (solo mientras se pide con `MedirRitmo`)
    Ritmo { imagenes: u32 },
    /// Se ha hecho una captura de pantalla. `ruta` es la imagen de la pantalla entera
    /// (PNG, en píxeles de verdad); `escala` pasa de píxeles lógicos a reales.
    /// `ventanas`: las ventanas visibles, de la de arriba a la de abajo (para elegir
    /// una al recortar); `activa`: la ventana activa (para Alt+Impr Pant).
    Captura {
        ruta: String,
        modo: ModoCaptura,
        escala: f64,
        ventanas: Vec<Zona>,
        activa: Option<Zona>,
    },
}

/// Lo que la shell le pide al compositor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "orden", rename_all = "snake_case")]
pub enum Orden {
    /// Clic en una app de la barra: si no está activa, traerla al frente;
    /// si ya lo está, minimizarla (como en Windows)
    PulsarVentana { id: u64 },
    /// Cerrar una ventana
    CerrarVentana { id: u64 },
    /// Traer una ventana al frente (si estaba minimizada o fuera de la pantalla,
    /// vuelve). A diferencia de `PulsarVentana`, nunca la minimiza
    ActivarVentana { id: u64 },
    /// El icono de una ventana (un PNG), para el selector de Alt+Tab
    IconoVentana { id: u64, ruta: String },
    /// Apartar todas las ventanas para ver el escritorio (`ver`), o devolverlas
    /// a donde estaban
    VerEscritorio { ver: bool },
    /// Como Windows+D: aparta todas las ventanas, o las devuelve si ya lo estaban
    AlternarEscritorio,
    /// Empezar o parar de grabar la pantalla (lo mismo que Windows+Alt+R)
    Grabar,
    /// Cerrar la sesión de Kaze (botón de apagar del menú inicio)
    CerrarSesion,
    /// Poner otro fondo de pantalla (se guarda para la próxima vez)
    CambiarFondo { fondo: Fondo },
    /// Cambiar la resolución de la pantalla
    CambiarResolucion {
        modo: Modo,
        /// La pantalla (su nombre de conexión); sin decirla, la principal
        #[serde(default)]
        pantalla: Option<String>,
    },
    /// Modo desarrollo: que la ventana de Kaze ocupe (o no) toda la pantalla
    PantallaCompleta { activar: bool },
    /// Se ha cambiado entre modo claro y oscuro
    CambiarTema { tema: Tema },
    /// Ha cambiado algo de la apariencia (color de énfasis, ventanas…); va entera
    CambiarApariencia { apariencia: Apariencia },
    /// Cambiar la escala de la pantalla (1.0, 1.25, 1.5…)
    CambiarEscala { escala: f64 },
    /// Cambiar la frecuencia de la pantalla (60, 144, 240… Hz)
    CambiarFrecuencia {
        hz: i32,
        #[serde(default)]
        pantalla: Option<String>,
    },
    /// Elegir cuánto se mueve Kaze
    Estilo { estilo: Estilo },
    /// Encender o apagar una cosa concreta
    Efecto { efecto: Efecto, activar: bool },
    /// Cuándo usar el modo ligero
    Ligero { modo: Ligero },
    /// Con qué pintar la pantalla (vale desde el siguiente inicio de sesión)
    Pintado { modo: Pintado },
    /// Empezar a contar (o dejar de contar) las imágenes que pinta Kaze por segundo
    MedirRitmo { activar: bool },
    /// Que el juego a pantalla completa vaya (o no) directo al monitor
    PintadoDirecto { activar: bool },
    /// Que el monitor vaya (o no) al ritmo del juego a pantalla completa
    FrecuenciaVariable { activar: bool },
    /// Qué hacer con varias pantallas: ampliar, duplicar o usar solo una
    ModoPantallas { modo: ModoPantallas },
    /// Colocar las pantallas en el escritorio (nombre, x, y en píxeles lógicos) y
    /// decir cuál es la principal
    ColocarPantallas {
        posiciones: Vec<(String, i32, i32)>,
        principal: Option<String>,
    },
    /// Se han cambiado los ajustes del ratón y el touchpad (están en entrada.json)
    CambiarEntrada { entrada: Entrada },
    /// Bloquear la pantalla ahora (desde el menú inicio, antes de suspender…)
    Bloquear,
    /// La contraseña es correcta: quitar el bloqueo
    Desbloquear,
    /// Bloquear solo tras estos minutos sin tocar nada (`None`: nunca)
    AjustesBloqueo { minutos: Option<u32> },
    /// Copiar una imagen (PNG) al portapapeles
    CopiarImagen { ruta: String },
    /// Hacer una captura de pantalla (como si se pulsara su atajo)
    Capturar { modo: ModoCaptura },
    /// Apagar la pantalla y suspender tras estos minutos sin tocar nada (`None`: nunca).
    /// La shell manda los de batería o los de enchufado, según cómo esté el equipo.
    AjustesEnergia { pantalla: Option<u32>, suspender: Option<u32> },
    /// Hay apps que piden que no se apague la pantalla ni se suspenda (un vídeo en el
    /// navegador, una llamada…), además de las que lo piden por Wayland
    InhibirInactividad { activo: bool },
    /// El equipo vuelve de suspender: encender la pantalla (aunque aún no se haya
    /// tocado nada) y contarlo como actividad
    Despertar,
    /// Cambiar la distribución del teclado al momento (ej: "es", "latam", "us" con
    /// variante "intl"). No se guarda: la del sistema la guarda localed.
    CambiarTeclado { distribucion: String, variante: String },
}

/// Convierte un mensaje en una línea de texto lista para enviar.
pub fn a_linea<T: Serialize>(mensaje: &T) -> String {
    let mut linea = serde_json::to_string(mensaje).unwrap_or_default();
    linea.push('\n');
    linea
}

/// Lee un mensaje de una línea de texto.
pub fn de_linea<'a, T: Deserialize<'a>>(linea: &'a str) -> Option<T> {
    serde_json::from_str(linea.trim()).ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn como_se_pinta_y_cuanto_se_mueve() {
        let orden = Orden::Pintado { modo: Pintado::Procesador };
        assert_eq!(a_linea(&orden), "{\"orden\":\"pintado\",\"modo\":\"procesador\"}\n");
        assert_eq!(de_linea::<Orden>("{\"orden\":\"ligero\",\"modo\":\"nunca\"}\n"), Some(Orden::Ligero { modo: Ligero::Nunca }));
        assert_eq!(a_linea(&Evento::GraficaJusta), "{\"evento\":\"grafica_justa\"}\n");
        // Lo que no cuenta un Kaze anterior se da por lo de siempre
        let grafica = InfoGrafica::default();
        assert_eq!((grafica.pintado, grafica.con_procesador), (Pintado::Auto, None));
        let efectos = InfoEfectos::default();
        assert_eq!((efectos.estilo, efectos.ligero, efectos.ligero_ahora), (Estilo::Tinta, Ligero::Auto, false));
    }

    #[test]
    fn ida_y_vuelta() {
        let orden = Orden::PulsarVentana { id: 7 };
        let linea = a_linea(&orden);
        assert_eq!(linea, "{\"orden\":\"pulsar_ventana\",\"id\":7}\n");
        assert_eq!(de_linea::<Orden>(&linea), Some(orden));
    }

    #[test]
    fn ordenes_de_ventana() {
        assert_eq!(
            de_linea::<Orden>("{\"orden\":\"activar_ventana\",\"id\":3}"),
            Some(Orden::ActivarVentana { id: 3 })
        );
        let orden = Orden::IconoVentana { id: 4, ruta: "/run/user/1000/kaze-iconos/4.png".into() };
        assert_eq!(de_linea::<Orden>(&a_linea(&orden)), Some(orden));
    }

    #[test]
    fn apariencia_antigua_se_lee() {
        // Un apariencia.json de antes (solo con el tema) sigue valiendo
        let vieja: Apariencia = serde_json::from_str("{\"tema\":\"claro\"}").unwrap();
        assert_eq!(vieja.tema, Tema::Claro);
        assert_eq!(vieja.acento, Acento::Azul);
        assert!(vieja.ventanas.sombras);
        assert_eq!(vieja.barra.tamano.alto(), 48);
    }

    #[test]
    fn juegos() {
        // Una lista de antes (sin juegos) se sigue leyendo, y lo normal no engorda el mensaje
        let vieja = "{\"id\":1,\"titulo\":\"a\",\"app_id\":\"b\",\"activa\":true,\"minimizada\":false}";
        let ventana: InfoVentana = serde_json::from_str(vieja).unwrap();
        assert_eq!(ventana.steam, None);
        assert_eq!(serde_json::to_string(&ventana).unwrap(), vieja);
        let juego = InfoVentana { steam: Some(1030300), ..ventana };
        assert!(a_linea(&juego).contains("\"steam\":1030300"));
        assert_eq!(de_linea::<Evento>("{\"evento\":\"juego\",\"activo\":true}"), Some(Evento::Juego { activo: true }));
    }

    #[test]
    fn grabar_y_escritorio() {
        let evento = Evento::Grabar { pantalla: "HDMI-A-1".into() };
        assert_eq!(a_linea(&evento), "{\"evento\":\"grabar\",\"pantalla\":\"HDMI-A-1\"}\n");
        assert_eq!(de_linea::<Orden>("{\"orden\":\"alternar_escritorio\"}"), Some(Orden::AlternarEscritorio));
        assert_eq!(de_linea::<Orden>("{\"orden\":\"grabar\"}"), Some(Orden::Grabar));
    }

    #[test]
    fn cambiar_teclado() {
        let orden = Orden::CambiarTeclado { distribucion: "es".into(), variante: "cat".into() };
        let linea = a_linea(&orden);
        assert_eq!(linea, "{\"orden\":\"cambiar_teclado\",\"distribucion\":\"es\",\"variante\":\"cat\"}\n");
        assert_eq!(de_linea::<Orden>(&linea), Some(orden));
    }

    #[test]
    fn capturas() {
        let evento = Evento::Captura {
            ruta: "/run/user/1000/kaze-captura.png".into(),
            modo: ModoCaptura::Recorte,
            escala: 1.25,
            ventanas: vec![Zona { x: 10, y: 20, ancho: 300, alto: 200 }],
            activa: None,
        };
        let linea = a_linea(&evento);
        assert!(linea.contains("\"modo\":\"recorte\""));
        assert_eq!(de_linea::<Evento>(&linea), Some(evento));
        assert_eq!(de_linea::<Orden>("{\"orden\":\"desbloquear\"}"), Some(Orden::Desbloquear));
        assert_eq!(
            de_linea::<Orden>("{\"orden\":\"ajustes_energia\",\"pantalla\":5,\"suspender\":null}"),
            Some(Orden::AjustesEnergia { pantalla: Some(5), suspender: None })
        );
    }

    #[test]
    fn fondos() {
        let orden = Orden::CambiarFondo { fondo: Fondo::Color { rojo: 1, verde: 2, azul: 3 } };
        let linea = a_linea(&orden);
        assert_eq!(
            linea,
            "{\"orden\":\"cambiar_fondo\",\"fondo\":{\"tipo\":\"color\",\"rojo\":1,\"verde\":2,\"azul\":3}}\n"
        );
        assert_eq!(de_linea::<Orden>(&linea), Some(orden));
        assert_eq!(de_linea::<Fondo>("{\"tipo\":\"kaze\"}"), Some(Fondo::Kaze));
    }
}
