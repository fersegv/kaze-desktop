# Iconos de línea propios de Kaze (24 unidades de rejilla, dibujados a 128 px y reducidos a 32).
# Para regenerarlos: python3 iconos.py   (necesita Pillow: pip install pillow)
from PIL import Image, ImageDraw
import math, os
S=128; U=S/24; W=int(2.0*U+0.5)  # grosor de línea: 2 unidades
C=(236,236,240,255)
def lienzo():
    im=Image.new("RGBA",(S,S),(0,0,0,0)); return im, ImageDraw.Draw(im)
def p(x,y): return (x*U,y*U)
def linea(d,pts): 
    d.line([p(*q) for q in pts],fill=C,width=W,joint="curve")
    for q in (pts[0],pts[-1]):
        x,y=p(*q); r=W/2; d.ellipse((x-r,y-r,x+r,y+r),fill=C)
def caja(d,x0,y0,x1,y1,r=2):
    d.rounded_rectangle((x0*U,y0*U,x1*U,y1*U),r*U,outline=C,width=W)
def circulo(d,cx,cy,r,relleno=False):
    b=(p(cx-r,cy-r)+p(cx+r,cy+r))
    if relleno: d.ellipse(b,fill=C)
    else: d.ellipse(b,outline=C,width=W)
def arco(d,cx,cy,r,a0,a1):
    d.arc(p(cx-r,cy-r)+p(cx+r,cy+r),a0,a1,fill=C,width=W)
iconos={}
def icono(f):
    iconos[f.__name__]=f; return f

@icono
def ver(d):
    for x,y in [(4,4),(13.5,4),(4,13.5),(13.5,13.5)]: caja(d,x,y,x+6.5,y+6.5,1.5)
@icono
def ordenar(d):
    linea(d,[(4,6),(13,6)]); linea(d,[(4,12),(10,12)]); linea(d,[(4,18),(7,18)])
    linea(d,[(17.5,5),(17.5,19)]); linea(d,[(14.5,16),(17.5,19),(20.5,16)])
@icono
def actualizar(d):
    arco(d,12,12,7.5,60,330)
    a=math.radians(330); ex,ey=12+7.5*math.cos(a),12+7.5*math.sin(a)
    tx,ty=-math.sin(a),math.cos(a); nx,ny=-ty,tx
    punta=(ex+tx*1.2+nx*0.0,ey+ty*1.2); bx,by=ex-tx*3.2,ey-ty*3.2
    d.polygon([p(*punta),p(bx+nx*3.6,by+ny*3.6),p(bx-nx*3.6,by-ny*3.6)],fill=C)
@icono
def pegar(d):
    caja(d,5,5,19,21,2); d.rounded_rectangle(p(8.5,3)+p(15.5,7),1.2*U,fill=(0,0,0,0),outline=C,width=W)
    linea(d,[(9,12),(15,12)]); linea(d,[(9,16),(13,16)])
@icono
def nuevo(d):
    linea(d,[(12,5),(12,19)]); linea(d,[(5,12),(19,12)])
@icono
def terminal(d):
    caja(d,3,4.5,21,19.5,2.5); linea(d,[(7,9.5),(10,12),(7,14.5)]); linea(d,[(12.5,15),(17,15)])
def carpeta_base(d):
    d.line([p(3,7),p(3,18)],fill=C,width=W)
    linea(d,[(3,18),(3,6.5),(4,5.5),(9,5.5),(11,7.5),(20,7.5),(21,8.5),(21,18),(20,19),(4,19),(3,18)])
@icono
def carpeta(d):
    carpeta_base(d)
@icono
def carpeta_nueva(d):
    carpeta_base(d); linea(d,[(12,10.5),(12,16.5)]); linea(d,[(9,13.5),(15,13.5)])
@icono
def documento(d):
    linea(d,[(14,3),(6,3),(5,4),(5,20),(6,21),(18,21),(19,20),(19,8),(14,3)])
    linea(d,[(14,3),(14,8),(19,8)]); linea(d,[(8.5,13),(15.5,13)]); linea(d,[(8.5,17),(13.5,17)])
@icono
def pantalla(d):
    caja(d,3,4,21,16,2); linea(d,[(12,16),(12,20)]); linea(d,[(8,20),(16,20)])
@icono
def personalizar(d):
    # Pincel: mango en diagonal y la punta
    linea(d,[(20,4),(13.5,10.5)])
    capa=Image.new("RGBA",(S,S),(0,0,0,0)); dc=ImageDraw.Draw(capa)
    dc.ellipse((S/2-3.2*U,S/2-5.6*U,S/2+3.2*U,S/2+5.6*U),fill=C)
    capa=capa.rotate(45,resample=Image.BICUBIC)
    lienzo_=d._image
    lienzo_.alpha_composite(capa,(int(-3.6*U),int(3.6*U)))
    linea(d,[(14.5,9.5),(11,13)])
@icono
def fondo(d):
    caja(d,3,4,21,20,2.5); linea(d,[(4,18),(9.5,12),(13.5,16),(16,13.5),(20.5,18)]); circulo(d,15.5,8.5,1.6,True)
@icono
def abrir(d):
    linea(d,[(10,4),(5,4),(4,5),(4,19),(5,20),(19,20),(20,19),(20,14)]); linea(d,[(13,4),(20,4),(20,11)]); linea(d,[(20,4),(11,13)])
@icono
def cortar(d):
    circulo(d,6.5,17,3); circulo(d,17.5,17,3); linea(d,[(8.7,14.8),(18,3.5)]); linea(d,[(15.3,14.8),(6,3.5)])
@icono
def copiar(d):
    caja(d,8,8,20,20,2); linea(d,[(16,5),(16,4.5),(15,4),(5,4),(4,5),(4,15),(5,16),(5.5,16)])
@icono
def renombrar(d):
    linea(d,[(4,20),(4.5,16),(15.5,5),(19,8.5),(8,19.5),(4,20)]); linea(d,[(13,7.5),(16.5,11)])
@icono
def eliminar(d):
    linea(d,[(3.5,6.5),(20.5,6.5)]); linea(d,[(9,6.5),(9,4),(15,4),(15,6.5)])
    linea(d,[(5.5,6.5),(6.5,20),(7.5,21),(16.5,21),(17.5,20),(18.5,6.5)]); linea(d,[(10,10.5),(10,17)]); linea(d,[(14,10.5),(14,17)])
@icono
def copiar_ruta(d):
    linea(d,[(10,14),(14,10)])
    linea(d,[(11,7),(13,5),(15.5,4.5),(18,5),(19.5,6.5),(19.5,9),(17,11.5)])
    linea(d,[(13,17),(11,19),(8.5,19.5),(6,19),(4.5,17.5),(4.5,15),(7,12.5)])

@icono
def atras(d):
    linea(d,[(19,12),(5,12)]); linea(d,[(11,6),(5,12),(11,18)])
@icono
def adelante(d):
    linea(d,[(5,12),(19,12)]); linea(d,[(13,6),(19,12),(13,18)])
@icono
def arriba(d):
    linea(d,[(12,19),(12,5)]); linea(d,[(6,11),(12,5),(18,11)])
@icono
def buscar(d):
    circulo(d,10.5,10.5,6.5); linea(d,[(15.3,15.3),(20,20)])
@icono
def minimizar(d):
    linea(d,[(6,12),(18,12)])
@icono
def maximizar(d):
    caja(d,6,6,18,18,1.5)
@icono
def desmaximizar(d):
    caja(d,5,8.5,15.5,19,1.5); linea(d,[(8.5,5),(18,5),(19,6),(19,15.5)])
@icono
def cerrar(d):
    linea(d,[(6.5,6.5),(17.5,17.5)]); linea(d,[(17.5,6.5),(6.5,17.5)])
@icono
def comprimir(d):
    caja(d,4,3,20,21,2); linea(d,[(12,3),(12,5)]); linea(d,[(12,7),(12,9)]); linea(d,[(12,11),(12,12)])
    caja(d,10,12.5,14,17,1)
@icono
def extraer(d):
    linea(d,[(4,14),(4,19),(5,20),(19,20),(20,19),(20,14)]); linea(d,[(12,4),(12,15)]); linea(d,[(7.5,10.5),(12,15),(16.5,10.5)])
@icono
def info(d):
    circulo(d,12,12,9); linea(d,[(12,11),(12,16.5)]); circulo(d,12,7.8,1.3,True)
@icono
def inicio(d):
    linea(d,[(3.5,11),(12,4),(20.5,11)]); linea(d,[(6,9),(6,19),(7,20),(17,20),(18,19),(18,9)])
    linea(d,[(10,20),(10,15),(14,15),(14,20)])
@icono
def descargas(d):
    linea(d,[(12,3.5),(12,14.5)]); linea(d,[(7.5,10),(12,14.5),(16.5,10)]); linea(d,[(5,19.5),(19,19.5)])
@icono
def musica(d):
    linea(d,[(9,17.5),(9,5.5),(19,3.5),(19,15.5)]); circulo(d,6.5,17.5,2.5); circulo(d,16.5,15.5,2.5)
@icono
def videos(d):
    caja(d,3,5,21,19,2.5); d.polygon([p(10,9),p(10,15),p(15,12)],fill=C)
@icono
def disco(d):
    caja(d,3,7,21,17,2.5); circulo(d,17,12,1.2,True); linea(d,[(6.5,12),(11,12)])
@icono
def lista(d):
    for y in (6,12,18):
        circulo(d,5,y,1.3,True); linea(d,[(9,y),(20,y)])
@icono
def restaurar(d):
    arco(d,12,12,7.5,210,500)
    a=math.radians(210); ex,ey=12+7.5*math.cos(a),12+7.5*math.sin(a)
    tx,ty=math.sin(a),-math.cos(a); nx,ny=-ty,tx
    punta=(ex+tx*1.2,ey+ty*1.2); bx,by=ex-tx*3.2,ey-ty*3.2
    d.polygon([p(*punta),p(bx+nx*3.6,by+ny*3.6),p(bx-nx*3.6,by-ny*3.6)],fill=C)
@icono
def ojo(d):
    arco(d,12,19,11,-145,-35); arco(d,12,5,11,35,145); circulo(d,12,12,3)
@icono
def configuracion(d):
    circulo(d,12,12,3.2)
    for k in range(8):
        a=math.radians(k*45); linea(d,[(12+6.2*math.cos(a),12+6.2*math.sin(a)),(12+8.6*math.cos(a),12+8.6*math.sin(a))])
    circulo(d,12,12,6.2)
@icono
def tema(d):
    circulo(d,12,12,8.5)
    capa=Image.new("RGBA",(S,S),(0,0,0,0)); dc=ImageDraw.Draw(capa)
    dc.pieslice(p(3.5,3.5)+p(20.5,20.5),90,270,fill=C)
    d._image.alpha_composite(capa)

# ───── Centro de control ─────
TENUE=(236,236,240,70)
def linea_c(d,pts,col):
    d.line([p(*q) for q in pts],fill=col,width=W,joint="curve")
    for q in (pts[0],pts[-1]):
        x,y=p(*q); r=W/2; d.ellipse((x-r,y-r,x+r,y+r),fill=col)
def arco_c(d,cx,cy,r,a0,a1,col):
    d.arc(p(cx-r,cy-r)+p(cx+r,cy+r),a0,a1,fill=col,width=W)
    for a in (a0,a1):
        x,y=p(cx+r*math.cos(math.radians(a)),cy+r*math.sin(math.radians(a))); rr=W/2
        d.ellipse((x-rr,y-rr,x+rr,y+rr),fill=col)
def contorno(d,dibujar):
    """Dibuja una forma rellena y deja solo su borde (del grosor de las líneas)."""
    from PIL import ImageFilter, ImageChops
    m=Image.new("L",(S,S),0); dm=ImageDraw.Draw(m); dibujar(dm,m)
    dentro=m.filter(ImageFilter.MinFilter(2*W+1 if W%2==0 else 2*W-1))
    borde=ImageChops.subtract(m,dentro)
    color=Image.new("RGBA",(S,S),C); d._image.paste(color,(0,0),borde)
def wifi_nivel(d,nivel,tachado=False):
    cols=[C if i<nivel else TENUE for i in range(4)]
    d.ellipse(p(10.6,17.6)+p(13.4,20.4),fill=cols[0])
    for i,r in enumerate((5,9.5,14)):
        arco_c(d,12,19.5,r,232,308,cols[i+1])
    if tachado: linea(d,[(4,4),(20,20)])
for n in range(5):
    def f(d,n=n): wifi_nivel(d,n)
    f.__name__=f"wifi_{n}"; icono(f)
@icono
def wifi_no(d): wifi_nivel(d,0,True)
@icono
def ethernet(d):
    caja(d,4,6,20,16.5,2); linea(d,[(8,16.5),(8,19.5),(16,19.5),(16,16.5)])
    for x in (8.5,12,15.5): linea(d,[(x,9.5),(x,11.5)])
@icono
def red_no(d):
    circulo(d,12,12,8.5); arco(d,12,12,8.5,0,0)
    d.ellipse(p(8.3,3.5)+p(15.7,20.5),outline=C,width=W); linea(d,[(3.5,12),(20.5,12)])
@icono
def bluetooth(d):
    linea(d,[(7,7.5),(17,16),(12,20.5),(12,3.5),(17,8),(7,16.5)])
@icono
def avion(d):
    linea(d,[(12,2.8),(13.4,4.5),(13.4,9.2),(21,13.6),(21,15.4),(13.4,13.2),(13.4,18),(16,19.8),(16,21.2),(12,20.2),
             (8,21.2),(8,19.8),(10.6,18),(10.6,13.2),(3,15.4),(3,13.6),(10.6,9.2),(10.6,4.5),(12,2.8)])
@icono
def luna(d):
    def forma(dm,m):
        dm.ellipse(p(3.5,3.5)+p(20.5,20.5),fill=255); dm.ellipse(p(9,0.5)+p(24.5,16),fill=0)
    contorno(d,forma)
@icono
def hoja(d):
    def forma(dm,m):
        capa=Image.new("L",(S,S),0); dc=ImageDraw.Draw(capa)
        dc.ellipse((S/2-4.6*U,S/2-9.8*U,S/2+4.6*U,S/2+9.8*U),fill=255)
        capa=capa.rotate(-45,resample=Image.BICUBIC,center=(S/2,S/2),translate=(1*U,-1*U))
        m.paste(capa,(0,0),capa)
    contorno(d,forma); linea(d,[(4,20),(15.5,8.5)])
def altavoz(d):
    linea(d,[(3,9.5),(6.8,9.5),(11.5,5),(11.5,19),(6.8,14.5),(3,14.5),(3,9.5)])
for n in range(4):
    def f(d,n=n):
        altavoz(d)
        for i,r in enumerate((3.8,7.2,10.6)):
            if i<n: arco(d,11.5,12,r,-48,48)
    f.__name__=f"volumen_{n}"; icono(f)
@icono
def volumen_mute(d):
    altavoz(d); linea(d,[(15.5,9.5),(20.5,14.5)]); linea(d,[(20.5,9.5),(15.5,14.5)])
@icono
def microfono(d):
    caja(d,9,3,15,14,3); arco(d,12,11,6.5,0,180); linea(d,[(12,17.5),(12,21)]); linea(d,[(9,21),(15,21)])
@icono
def brillo(d):
    circulo(d,12,12,4)
    for k in range(8):
        a=math.radians(k*45); linea(d,[(12+7*math.cos(a),12+7*math.sin(a)),(12+9.2*math.cos(a),12+9.2*math.sin(a))])
def bateria_base(d):
    caja(d,2.5,7,19.5,17,2.2); d.rounded_rectangle(p(20.4,10)+p(22,14),0.6*U,fill=C)
for n in range(5):
    def f(d,n=n):
        bateria_base(d)
        if n: d.rounded_rectangle(p(5,9.5)+p(5+12*n/4,14.5),0.8*U,fill=C)
    f.__name__=f"bateria_{n}"; icono(f)
@icono
def bateria_cargando(d):
    bateria_base(d); d.polygon([p(12,8.6),p(7.6,12.6),p(10.8,12.6),p(9.8,15.6),p(14.4,11.4),p(11.2,11.4)],fill=C)
@icono
def apagar(d):
    arco(d,12,13,7.5,-55,235); linea(d,[(12,3),(12,11)])
@icono
def cerrar_sesion(d):
    linea(d,[(12,4),(5.5,4),(4.5,5),(4.5,19),(5.5,20),(12,20)]); linea(d,[(10,12),(20,12)]); linea(d,[(16.5,8.5),(20,12),(16.5,15.5)])
@icono
def candado(d):
    caja(d,5,10.5,19,20.5,2); arco(d,12,9,4.2,180,360); linea(d,[(7.8,9),(7.8,10.5)]); linea(d,[(16.2,9),(16.2,10.5)])
@icono
def marca(d):
    linea(d,[(5,12.5),(10,17.5),(19,7)])
@icono
def auriculares(d):
    arco(d,12,13,8,180,360); caja(d,3.5,13,8,20.5,1.8); caja(d,16,13,20.5,20.5,1.8)
@icono
def raton(d):
    caja(d,6.5,3,17.5,21,5.5); linea(d,[(12,3.5),(12,9)])
@icono
def teclado(d):
    caja(d,2.5,6.5,21.5,17.5,2)
    for x in (6.5,10,13.5,17.5): d.ellipse(p(x-0.9,9.6)+p(x+0.9,11.4),fill=C)
    linea(d,[(8,14),(16,14)])
@icono
def movil(d):
    caja(d,6.5,2.5,17.5,21.5,2.5); linea(d,[(10.5,18.5),(13.5,18.5)])
@icono
def chevron(d):
    linea(d,[(9.5,5.5),(16,12),(9.5,18.5)])
@icono
def reiniciar(d):
    actualizar(d)
@icono
def barra_tareas(d):
    caja(d,2.5,4,21.5,20,2.5); linea(d,[(3,15.5),(21,15.5)])
    for x in (9,12,15): d.ellipse(p(x-0.9,16.9)+p(x+0.9,18.7),fill=C)
@icono
def ventana(d):
    caja(d,2.5,4,21.5,20,2.5); linea(d,[(3,8.5),(21,8.5)])
    linea(d,[(16.5,6.2),(18.5,6.2)])

@icono
def play(d):
    # Triángulo con las puntas redondeadas
    d.polygon([p(8,5),p(8,19),p(19.5,12)],fill=C)
    linea(d,[(8,5),(8,19),(19.5,12),(8,5)])
@icono
def pausa(d):
    d.rounded_rectangle(p(6.5,5)+p(10.5,19),1.2*U,fill=C)
    d.rounded_rectangle(p(13.5,5)+p(17.5,19),1.2*U,fill=C)
@icono
def siguiente(d):
    d.polygon([p(5.5,6),p(5.5,18),p(15,12)],fill=C); linea(d,[(5.5,6),(5.5,18),(15,12),(5.5,6)])
    linea(d,[(18.5,6),(18.5,18)])
@icono
def anterior(d):
    d.polygon([p(18.5,6),p(18.5,18),p(9,12)],fill=C); linea(d,[(18.5,6),(18.5,18),(9,12),(18.5,6)])
    linea(d,[(5.5,6),(5.5,18)])
@icono
def widgets(d):
    caja(d,3,3,11,13,2); caja(d,13,3,21,9,2); caja(d,13,11,21,21,2); caja(d,3,15,11,21,2)
@icono
def ubicacion(d):
    arco(d,12,9.5,6.5,150,390)
    linea(d,[(6.4,12.8),(12,20.5),(17.6,12.8)]); circulo(d,12,9.5,2.2)
@icono
def mover(d):
    linea(d,[(12,3),(12,21)]); linea(d,[(3,12),(21,12)])
    for a,b,c in [((9.5,5.5),(12,3),(14.5,5.5)),((9.5,18.5),(12,21),(14.5,18.5)),((5.5,9.5),(3,12),(5.5,14.5)),((18.5,9.5),(21,12),(18.5,14.5))]:
        linea(d,[a,b,c])

@icono
def reloj(d):
    circulo(d,12,12,8.5); linea(d,[(12,7.5),(12,12),(15.2,14)])
@icono
def calendario(d):
    caja(d,3.5,5,20.5,20.5,2.5); linea(d,[(4,10),(20,10)]); linea(d,[(8,3),(8,6.5)]); linea(d,[(16,3),(16,6.5)])
    for x,y in [(8,14),(12,14),(16,14),(8,17.2),(12,17.2)]: circulo(d,x,y,0.9,True)
@icono
def nube(d):
    arco(d,8.5,14,4.5,90,270); arco(d,12.5,10,5.5,190,340); arco(d,16.5,14.5,4,280,450)
    linea(d,[(8.5,18.5),(16.5,18.5)])
@icono
def chip(d):
    caja(d,6,6,18,18,2); caja(d,9.5,9.5,14.5,14.5,1)
    for t in (9.5,14.5):
        linea(d,[(t,3),(t,5.5)]); linea(d,[(t,18.5),(t,21)]); linea(d,[(3,t),(5.5,t)]); linea(d,[(18.5,t),(21,t)])
@icono
def nota(d):
    linea(d,[(20,14),(20,5),(19,4),(5,4),(4,5),(4,19),(5,20),(14,20),(20,14)])
    linea(d,[(14,20),(14,14),(20,14)]); linea(d,[(8,9),(16,9)]); linea(d,[(8,13),(11.5,13)])

@icono
def campana(d):
    arco(d,12,10,6,180,360)
    linea(d,[(6,10),(6,14),(4,17.5),(20,17.5),(18,14),(18,10)])
    arco(d,12,18.5,2.6,0,180)
@icono
def campana_no(d):
    campana(d)
    linea(d,[(3.5,3.5),(20.5,20.5)])
@icono
def recorte(d):
    circulo(d,6.5,17.5,3); circulo(d,17.5,17.5,3)
    linea(d,[(8.6,15.3),(17,4)]); linea(d,[(15.4,15.3),(7,4)])
@icono
def rectangulo(d):
    for (a,b) in [((4,4),(9,4)),((15,4),(20,4)),((4,20),(9,20)),((15,20),(20,20)),((4,4),(4,9)),((4,15),(4,20)),((20,4),(20,9)),((20,15),(20,20))]:
        linea(d,[a,b])

@icono
def escudo(d):
    linea(d,[(12,3),(19.5,5.8),(19.5,11),(18.3,14.8),(15.5,18.2),(12,20.8),(8.5,18.2),(5.7,14.8),(4.5,11),(4.5,5.8),(12,3)])
    linea(d,[(8.6,12),(11,14.4),(15.6,9.6)])
@icono
def usb(d):
    caja(d,6.5,9,17.5,21,2.5); caja(d,8.5,3,15.5,9,1)
    d.rectangle(p(10.2,5)+p(11.4,6.6),fill=C); d.rectangle(p(12.6,5)+p(13.8,6.6),fill=C)
@icono
def expulsar(d):
    linea(d,[(5,14),(12,6),(19,14),(5,14)]); linea(d,[(5,18.5),(19,18.5)])
@icono
def enchufe(d):
    linea(d,[(9,3),(9,7)]); linea(d,[(15,3),(15,7)])
    linea(d,[(5.5,7),(18.5,7),(18.5,10.5),(17,13.5),(14,15.5),(10,15.5),(7,13.5),(5.5,10.5),(5.5,7)])
    linea(d,[(12,15.5),(12,21)])
@icono
def cohete(d):
    linea(d,[(12,2.8),(15.4,6.5),(15.6,15.5),(8.4,15.5),(8.6,6.5),(12,2.8)]); circulo(d,12,9.5,1.6)
    linea(d,[(8.5,11.5),(5.5,15),(5.5,18.2),(8.5,16)]); linea(d,[(15.5,11.5),(18.5,15),(18.5,18.2),(15.5,16)])
    linea(d,[(12,18),(12,21)])

@icono
def globo(d):
    circulo(d,12,12,8.5)
    d.ellipse(p(8.2,3.5)+p(15.8,20.5),outline=C,width=W)
    linea(d,[(3.8,9.2),(20.2,9.2)]); linea(d,[(3.8,14.8),(20.2,14.8)])
@icono
def persona(d):
    circulo(d,12,8.2,4.2)
    arco(d,12,21,7.8,200,340)
    linea(d,[(4.7,18.4),(4.7,20.2)]); linea(d,[(19.3,18.4),(19.3,20.2)])
def chincheta(d):
    linea(d,[(8.5,4),(15.5,4)]); linea(d,[(10,4),(10,10)]); linea(d,[(14,4),(14,10)])
    linea(d,[(10,10),(6.5,14),(17.5,14),(14,10)]); linea(d,[(12,14),(12,20.5)])
@icono
def fijar(d):
    chincheta(d)
@icono
def desfijar(d):
    chincheta(d); linea(d,[(4.5,19.5),(19.5,4.5)])
@icono
def mando(d):
    linea(d,[(7.5,6.5),(16.5,6.5),(19.5,8.5),(21.3,16.2),(19.3,17.8),(15.2,14.3),(8.8,14.3),(4.7,17.8),(2.7,16.2),(4.5,8.5),(7.5,6.5)])
    linea(d,[(8,8.9),(8,11.9)]); linea(d,[(6.5,10.4),(9.5,10.4)])
    circulo(d,14.8,9.4,1.0,True); circulo(d,17,11.4,1.0,True)
@icono
def bolsa(d):
    linea(d,[(5,8),(19,8),(20,20.5),(4,20.5),(5,8)])
    arco(d,12,8,3.6,180,360)

out=os.path.join(os.path.dirname(os.path.abspath(__file__)),"iconos")
# GRANDE=carpeta: los guarda a 128 px en esa carpeta (las ilustraciones de la Bienvenida),
# por ejemplo: SOLO=globo,teclado GRANDE=../../kaze-shell/recursos/bienvenida python3 iconos.py
grande=os.environ.get('GRANDE')
solo=os.environ.get('SOLO','').split(',') if os.environ.get('SOLO') else None
for n,f in iconos.items():
    if solo and n not in solo: continue
    im,d=lienzo(); f(d)
    if grande: im.save(os.path.join(grande,f"{n}.png")); continue
    im.resize((32,32),Image.LANCZOS).save(os.path.join(out,f"{n}.png"))
print("Iconos:", ", ".join(iconos))
