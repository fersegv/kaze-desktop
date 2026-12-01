#!/usr/bin/env python3
"""Dibuja los punteros de Kaze (el tema de cursores "Kaze").

Uso:  python3 cursores.py [carpeta de salida]
      (por defecto: sistema/usr/share/icons/Kaze, en la raíz del repositorio)

Cada puntero se define con formas simples sobre una rejilla de 32 x 32 (blanco con
borde oscuro y una sombra suave) y se guarda en formato Xcursor a varios tamaños.
Los nombres antiguos de X11 (left_ptr, hand2, xterm...) van en `alias.txt`: los
enlaces se crean al instalar (instalar.sh), porque un zip no los conserva.

Necesita Pillow y numpy. Los archivos generados van en el repositorio: esto solo
hace falta para cambiar un puntero o añadir otro.
"""

import math
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

REJILLA = 32          # unidades del dibujo
MUESTRAS = 8          # píxeles de trabajo por unidad
BORDE = 1.15          # grosor del borde oscuro, en unidades
TAMANOS = [24, 36, 48, 72]   # tamaño nominal; la imagen mide 4/3 de eso

BLANCO = (255, 255, 255)
OSCURO = (16, 18, 22)
AZUL = (47, 100, 214)


class Dibujo:
    """Un puntero: formas blancas, detalles oscuros y (a veces) algo de color."""

    def __init__(self, punta=(16, 16)):
        lado = REJILLA * MUESTRAS
        self.punta = punta
        self.forma = Image.new("L", (lado, lado), 0)
        self.detalle = Image.new("L", (lado, lado), 0)
        self.color = Image.new("L", (lado, lado), 0)
        self._capa = self.forma

    def en(self, capa):
        self._capa = {"forma": self.forma, "detalle": self.detalle, "color": self.color}[capa]
        return self

    def _px(self, puntos):
        return [(x * MUESTRAS, y * MUESTRAS) for x, y in puntos]

    def poligono(self, puntos):
        ImageDraw.Draw(self._capa).polygon(self._px(puntos), fill=255)
        return self

    def circulo(self, cx, cy, radio):
        caja = self._px([(cx - radio, cy - radio), (cx + radio, cy + radio)])
        ImageDraw.Draw(self._capa).ellipse(caja, fill=255)
        return self

    def linea(self, a, b, grosor):
        """Un trazo con las puntas redondeadas."""
        dibujo = ImageDraw.Draw(self._capa)
        dibujo.line(self._px([a, b]), fill=255, width=round(grosor * MUESTRAS))
        self.circulo(*a, grosor / 2)
        self.circulo(*b, grosor / 2)
        return self

    def trazo(self, puntos, grosor):
        for a, b in zip(puntos, puntos[1:]):
            self.linea(a, b, grosor)
        return self

    def caja(self, x0, y0, x1, y1, radio):
        ImageDraw.Draw(self._capa).rounded_rectangle(
            self._px([(x0, y0), (x1, y1)]), radius=radio * MUESTRAS, fill=255
        )
        return self

    def arco(self, cx, cy, radio, desde, hasta, grosor):
        """Un arco (grados, 0 = derecha, en el sentido del reloj)."""
        pasos = max(8, int(abs(hasta - desde) / 4))
        puntos = [
            (cx + radio * math.cos(math.radians(desde + (hasta - desde) * i / pasos)),
             cy + radio * math.sin(math.radians(desde + (hasta - desde) * i / pasos)))
            for i in range(pasos + 1)
        ]
        return self.trazo(puntos, grosor)

    def anillo(self, cx, cy, radio, grosor):
        return self.arco(cx, cy, radio, 0, 360, grosor)


def girar(puntos, grados, centro=(16, 16)):
    a = math.radians(grados)
    cx, cy = centro
    return [
        (cx + (x - cx) * math.cos(a) - (y - cy) * math.sin(a), cy + (x - cx) * math.sin(a) + (y - cy) * math.cos(a))
        for x, y in puntos
    ]


def escalar(puntos, factor, centro=(16, 16)):
    cx, cy = centro
    return [(cx + (x - cx) * factor, cy + (y - cy) * factor) for x, y in puntos]


# ───────────── Las formas ─────────────

FLECHA = [(4, 3), (4, 22.4), (8.85, 18), (12.35, 25.5), (15.45, 24.15), (12.1, 16.75), (18.55, 16.75)]
PUNTA_FLECHA = (3, 2)

DOBLE = [(4.5, 16), (10.2, 10.3), (10.2, 14.5), (21.8, 14.5), (21.8, 10.3), (27.5, 16), (21.8, 21.7), (21.8, 17.5), (10.2, 17.5), (10.2, 21.7)]


def flecha(d=None):
    d = d or Dibujo(PUNTA_FLECHA)
    return d.poligono(FLECHA)


def con_insignia(pintar):
    """La flecha con un dibujito abajo a la derecha."""
    d = flecha()
    pintar(d, 23.2, 22.6)
    return d


def mano():
    d = Dibujo((12.6, 3.2))
    d.linea((12.6, 5.4), (12.6, 15), 4.2)
    d.linea((16.9, 11.6), (16.9, 16), 4.0)
    d.linea((20.9, 12.5), (20.9, 16.5), 3.8)
    d.linea((24.5, 14), (24.5, 18), 3.4)
    d.caja(10.5, 13.6, 26.2, 26, 4.6)
    d.linea((7.6, 16.6), (12, 21.6), 4.2)
    d.en("detalle")
    for x in (14.75, 18.9, 22.8):
        d.linea((x, 14.4), (x, 18.2), 0.9)
    return d


def mano_abierta():
    d = Dibujo((16, 16))
    d.linea((10.8, 9.2), (10.8, 17), 3.6)
    d.linea((14.7, 7), (14.7, 17), 3.8)
    d.linea((18.7, 7.4), (18.7, 17), 3.8)
    d.linea((22.5, 9.6), (22.5, 17), 3.5)
    d.caja(9, 14.5, 24.3, 26.5, 5)
    d.linea((6.6, 17.2), (10, 21.4), 3.8)
    d.en("detalle")
    for x in (12.75, 16.7, 20.6):
        d.linea((x, 12.5), (x, 17.5), 0.9)
    return d


def mano_cerrada():
    d = Dibujo((16, 16))
    for x, y in ((10.9, 13.2), (14.7, 12.4), (18.7, 12.5), (22.4, 13.4)):
        d.circulo(x, y, 2.15)
    d.caja(9, 12.8, 24.3, 24.6, 5)
    d.linea((7.4, 16.6), (9.6, 19.6), 3.6)
    d.en("detalle")
    for x in (12.8, 16.7, 20.55):
        d.linea((x, 12.6), (x, 15.6), 0.9)
    return d


def texto():
    d = Dibujo((16, 16))
    d.linea((16, 6.4), (16, 25.6), 1.5)
    for y, signo in ((5.6, 1), (26.4, -1)):
        d.trazo([(12.6, y), (14.6, y), (16, y + 0.9 * signo), (17.4, y), (19.4, y)], 1.5)
    return d


def cruz():
    d = Dibujo((16, 16))
    d.linea((5.5, 16), (13, 16), 1.3).linea((19, 16), (26.5, 16), 1.3)
    d.linea((16, 5.5), (16, 13), 1.3).linea((16, 19), (16, 26.5), 1.3)
    d.circulo(16, 16, 0.75)
    return d


def celda():
    d = Dibujo((16, 16))
    d.linea((8.5, 16), (23.5, 16), 3.2)
    d.linea((16, 8.5), (16, 23.5), 3.2)
    return d


def doble(grados, factor=1.0):
    d = Dibujo((16, 16))
    return d.poligono(girar(escalar(DOBLE, factor), grados))


def cuatro_flechas():
    d = Dibujo((16, 16))
    fina = [(4.2, 16), (8.6, 11.6), (8.6, 14.9), (23.4, 14.9), (23.4, 11.6), (27.8, 16), (23.4, 20.4), (23.4, 17.1), (8.6, 17.1), (8.6, 20.4)]
    d.poligono(fina)
    d.poligono(girar(fina, 90))
    return d


def separador(grados):
    d = Dibujo((16, 16))
    barra = [(14.9, 6.5), (17.1, 6.5), (17.1, 25.5), (14.9, 25.5)]
    izquierda = [(3.8, 16), (9.2, 10.8), (9.2, 14.6), (13, 14.6), (13, 17.4), (9.2, 17.4), (9.2, 21.2)]
    derecha = [(32 - x, y) for x, y in izquierda]
    for forma in (barra, izquierda, derecha):
        d.poligono(girar(forma, grados))
    return d


def prohibido(d=None, cx=16, cy=16, radio=8.8, grosor=2.5):
    d = d or Dibujo((16, 16))
    d.anillo(cx, cy, radio, grosor)
    k = radio * 0.68
    d.linea((cx - k, cy - k), (cx + k, cy + k), grosor)
    return d


def espera(d=None, cx=16, cy=16, radio=8.6, grosor=3.0):
    d = d or Dibujo((16, 16))
    d.anillo(cx, cy, radio, grosor)
    d.en("color").arco(cx, cy, radio, -100, -5, grosor * 0.62)
    return d.en("forma")


def lupa(signo):
    d = Dibujo((13.5, 13.5))
    d.anillo(13.5, 13.5, 7.2, 2.4)
    d.linea((19.4, 19.4), (25.6, 25.6), 3.2)
    d.linea((10.4, 13.5), (16.6, 13.5), 1.9)
    if signo == "+":
        d.linea((13.5, 10.4), (13.5, 16.6), 1.9)
    return d


def insignia_mas(d, x, y):
    d.linea((x - 3.4, y), (x + 3.4, y), 2.3).linea((x, y - 3.4), (x, y + 3.4), 2.3)


def insignia_enlace(d, x, y):
    d.trazo([(x - 3, y + 3), (x + 2.8, y - 2.8)], 2.0)
    d.trazo([(x - 1.6, y - 3.1), (x + 3.1, y - 3.1), (x + 3.1, y + 1.6)], 2.0)


def insignia_menu(d, x, y):
    d.caja(x - 4.4, y - 4.6, x + 4.6, y + 4.8, 1.4)
    d.en("detalle")
    for dy in (-2.2, 0.1, 2.4):
        d.linea((x - 2.4, y + dy), (x + 2.6, y + dy), 0.95)
    d.en("forma")


def insignia_ayuda(d, x, y):
    d.arco(x, y - 2.2, 2.7, 185, 420, 1.9)
    d.linea((x + 1.2, y + 0.2), (x, y + 1.6), 1.9)
    d.circulo(x, y + 4.6, 1.25)


PUNTEROS = {
    "default": flecha,
    "pointer": mano,
    "text": texto,
    "vertical-text": lambda: girado(texto(), 90),
    "crosshair": cruz,
    "cell": celda,
    "move": cuatro_flechas,
    "all-scroll": cuatro_flechas,
    "grab": mano_abierta,
    "grabbing": mano_cerrada,
    "ew-resize": lambda: doble(0),
    "ns-resize": lambda: doble(90),
    "nwse-resize": lambda: doble(45, 0.92),
    "nesw-resize": lambda: doble(-45, 0.92),
    "col-resize": lambda: separador(0),
    "row-resize": lambda: separador(90),
    "not-allowed": prohibido,
    "no-drop": lambda: con_insignia(lambda d, x, y: prohibido(d, x, y, 4.3, 1.7)),
    "copy": lambda: con_insignia(insignia_mas),
    "alias": lambda: con_insignia(insignia_enlace),
    "context-menu": lambda: con_insignia(insignia_menu),
    "help": lambda: con_insignia(lambda d, x, y: insignia_ayuda(d, x + 0.2, y - 1.2)),
    "wait": espera,
    "progress": lambda: con_insignia(lambda d, x, y: espera(d, x, y, 4.4, 2.1)),
    "zoom-in": lambda: lupa("+"),
    "zoom-out": lambda: lupa("-"),
}

# Los nombres de antes de que hubiera nombres comunes (X11, Qt y GTK antiguos)
ALIAS = {
    "default": ["left_ptr", "arrow", "top_left_arrow", "X_cursor"],
    "pointer": ["hand2", "hand1", "hand", "pointing_hand", "e29285e634086352946a0e7090d73106", "9d800788f1b08800ae810202380a0822"],
    "text": ["xterm", "ibeam"],
    "wait": ["watch"],
    "progress": ["left_ptr_watch", "half-busy", "00000000000000020006000e7e9ffc3f", "08e8e1c95fe2fc01f976f1e063a24ccd", "3ecb610c1bf2410f44200f48c40d3599"],
    "crosshair": ["cross", "tcross", "cross_reverse"],
    "cell": ["plus"],
    "move": ["fleur", "size_all", "4498f0e0c1937ffe01fd06f973665830", "9081237383d90e509aa00f00170e968f"],
    "grab": ["openhand"],
    "grabbing": ["closedhand", "dnd-move", "dnd-none", "fcf21c00b30f7e3f83fe0dfd12e71cff"],
    "not-allowed": ["crossed_circle", "forbidden", "circle", "03b6e0fcb3499374a867c041f52298f0"],
    "no-drop": ["dnd-no-drop", "03b6e0fcb3499374a867d041f52298f0"],
    "copy": ["dnd-copy", "1081e37283d90000800003c07f3ef6bf", "6407b0e94181790501fd1e167b474872"],
    "alias": ["link", "dnd-link", "3085a0e285430894940527032f8b26df", "640fb0e74195791501fd1ed57b41487f"],
    "help": ["question_arrow", "whats_this", "left_ptr_help", "d9ce0ab605698f320427677b458ad60b", "5c6cd98b3f3ebcb1f9c7f1c204630408"],
    "ew-resize": ["sb_h_double_arrow", "h_double_arrow", "size_hor", "e-resize", "w-resize", "left_side", "right_side", "028006030e0e7ebffc7f7070c0600140"],
    "ns-resize": ["sb_v_double_arrow", "v_double_arrow", "size_ver", "n-resize", "s-resize", "top_side", "bottom_side", "00008160000006810000408080010102"],
    "nwse-resize": ["size_fdiag", "nw-resize", "se-resize", "top_left_corner", "bottom_right_corner", "bd_double_arrow", "c7088f0f3e6c8088236ef8e1e3e70000"],
    "nesw-resize": ["size_bdiag", "ne-resize", "sw-resize", "top_right_corner", "bottom_left_corner", "fd_double_arrow", "fcf1c3c7cd4491d801f1e1c78f100000"],
    "col-resize": ["split_h", "043a9f68147c53184671403ffa811cc5", "14fef782d02440884392942c11205230"],
    "row-resize": ["split_v", "c07385c7190e701020ff7ffffd08103c", "2870a09082c103050810ffdffffe0204"],
    "zoom-in": ["zoom_in"],
    "zoom-out": ["zoom_out"],
}


def girado(dibujo, grados):
    for nombre in ("forma", "detalle", "color"):
        setattr(dibujo, nombre, getattr(dibujo, nombre).rotate(-grados, resample=Image.BICUBIC))
    dibujo._capa = dibujo.forma
    return dibujo


# ───────────── De las formas a la imagen ─────────────

def engordar(mascara, radio):
    """Hace crecer una forma `radio` píxeles en todas direcciones (borde redondo)."""
    forma = np.asarray(mascara) > 127
    salida = forma.copy()
    r = int(math.ceil(radio))
    for dy in range(-r, r + 1):
        for dx in range(-r, r + 1):
            if dx * dx + dy * dy > radio * radio or (dx == 0 and dy == 0):
                continue
            desplazada = np.zeros_like(forma)
            origen_y = slice(max(0, -dy), forma.shape[0] - max(0, dy))
            destino_y = slice(max(0, dy), forma.shape[0] - max(0, -dy))
            origen_x = slice(max(0, -dx), forma.shape[1] - max(0, dx))
            destino_x = slice(max(0, dx), forma.shape[1] - max(0, -dx))
            desplazada[destino_y, destino_x] = forma[origen_y, origen_x]
            salida |= desplazada
    return Image.fromarray((salida * 255).astype(np.uint8), "L")


def componer(dibujo):
    """La imagen grande (a MUESTRAS píxeles por unidad), con transparencia premultiplicada."""
    lado = REJILLA * MUESTRAS
    silueta = engordar(dibujo.forma, BORDE * MUESTRAS)

    sombra = Image.new("L", (lado, lado), 0)
    sombra.paste(silueta, (0, round(0.9 * MUESTRAS)))
    sombra = sombra.filter(ImageFilter.GaussianBlur(1.1 * MUESTRAS)).point(lambda v: int(v * 0.30))

    imagen = Image.new("RGBA", (lado, lado), (0, 0, 0, 0))
    imagen = Image.composite(Image.new("RGBA", (lado, lado), (0, 0, 0, 255)), imagen, sombra)
    imagen.putalpha(sombra)
    capa = lambda color, mascara: (Image.new("RGBA", (lado, lado), color + (255,)), mascara)
    for color, mascara in (capa(OSCURO, silueta), capa(BLANCO, dibujo.forma), capa(AZUL, dibujo.color), capa(OSCURO, dibujo.detalle)):
        imagen.paste(color, (0, 0), mascara)
    return imagen.convert("RGBa")


def xcursor(imagenes):
    """Empaqueta [(nominal, imagen RGBa, punta_x, punta_y)] en un archivo Xcursor."""
    cabecera = 16 + 12 * len(imagenes)
    indice, trozos, posicion = b"", b"", cabecera
    for nominal, imagen, px, py in imagenes:
        ancho, alto = imagen.size
        r, g, b, a = imagen.split()
        pixeles = Image.merge("RGBA", (b, g, r, a)).tobytes()
        trozo = struct.pack("<9I", 36, 0xFFFD0002, nominal, 1, ancho, alto, px, py, 0) + pixeles
        indice += struct.pack("<3I", 0xFFFD0002, nominal, posicion)
        trozos += trozo
        posicion += len(trozo)
    return b"Xcur" + struct.pack("<3I", 16, 0x10000, len(imagenes)) + indice + trozos


def generar(salida):
    cursores = salida / "cursors"
    cursores.mkdir(parents=True, exist_ok=True)
    for viejo in cursores.iterdir():
        viejo.unlink()
    for nombre, crear in PUNTEROS.items():
        dibujo = crear()
        grande = componer(dibujo)
        imagenes = []
        for nominal in TAMANOS:
            lado = nominal * 4 // 3
            pequena = grande.resize((lado, lado), Image.LANCZOS)
            factor = lado / REJILLA
            imagenes.append((nominal, pequena, round(dibujo.punta[0] * factor), round(dibujo.punta[1] * factor)))
        (cursores / nombre).write_bytes(xcursor(imagenes))
    lineas = [f"{alias} {nombre}" for nombre, lista in ALIAS.items() for alias in lista]
    (salida / "alias.txt").write_text("\n".join(lineas) + "\n")
    (salida / "index.theme").write_text(
        "[Icon Theme]\nName=Kaze\nComment=Los punteros de Kaze OS\nInherits=breeze_cursors,Adwaita\n"
    )
    print(f"{len(PUNTEROS)} punteros y {len(lineas)} alias en {salida}")


if __name__ == "__main__":
    raiz = Path(__file__).resolve().parent.parent.parent
    generar(Path(sys.argv[1]) if len(sys.argv) > 1 else raiz / "sistema/usr/share/icons/Kaze")
