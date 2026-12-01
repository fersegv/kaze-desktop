# Iconos a color de las apps de Kaze (256 px). Para regenerarlos: python3 apps.py
from PIL import Image, ImageDraw, ImageFilter
import math, os
S=1024; OUT=os.path.join(os.path.dirname(os.path.abspath(__file__)),"apps")

def degradado(w,h,arriba,abajo):
    g=Image.new("RGBA",(w,h))
    d=ImageDraw.Draw(g)
    for y in range(h):
        t=y/(h-1); d.line([(0,y),(w,y)],fill=tuple(int(arriba[i]*(1-t)+abajo[i]*t) for i in range(3))+(255,))
    return g

def con_mascara(relleno,mascara):
    capa=Image.new("RGBA",relleno.size,(0,0,0,0)); capa.paste(relleno,(0,0),mascara); return capa

def sombra(mascara,desplaza=24,blur=36,alfa=90):
    s=Image.new("RGBA",mascara.size,(0,0,0,0)); m=mascara.point(lambda v:v*alfa//255)
    s.paste((0,0,0,255),(0,desplaza),m); return s.filter(ImageFilter.GaussianBlur(blur))

def archivos():
    im=Image.new("RGBA",(S,S),(0,0,0,0))
    # Parte de atrás con la pestaña
    atras=Image.new("L",(S,S),0); d=ImageDraw.Draw(atras)
    d.rounded_rectangle((110,210,914,820),70,fill=255)
    d.rounded_rectangle((110,170,470,330),60,fill=255)
    d.polygon([(400,170),(520,290),(400,330)],fill=255)
    # Parte de delante
    delante=Image.new("L",(S,S),0); d=ImageDraw.Draw(delante)
    d.rounded_rectangle((110,330,914,850),70,fill=255)
    im.alpha_composite(sombra(delante))
    im.alpha_composite(con_mascara(degradado(S,S,(84,116,196),(64,94,170)),atras))
    im.alpha_composite(con_mascara(degradado(S,S,(160,193,248),(104,142,226)),delante))
    # Brillo arriba y una línea de viento (como el logo)
    brillo=Image.new("RGBA",(S,S),(0,0,0,0)); d=ImageDraw.Draw(brillo)
    d.rounded_rectangle((110,330,914,348),9,fill=(255,255,255,90))
    viento=Image.new("RGBA",(S,S),(0,0,0,0)); dv=ImageDraw.Draw(viento)
    dv.arc((210,470,1010,1170),200,252,fill=(255,255,255,150),width=26)
    dv.arc((300,560,1000,1160),205,245,fill=(255,255,255,90),width=18)
    viento=con_mascara(viento,delante)
    im.alpha_composite(brillo); im.alpha_composite(viento)
    return im

def configuracion():
    im=Image.new("RGBA",(S,S),(0,0,0,0)); c=S/2
    mascara=Image.new("L",(S,S),0); d=ImageDraw.Draw(mascara)
    dientes=8; r_ext=420; r_int=330
    puntos=[]
    for k in range(dientes*4):
        a=2*math.pi*k/(dientes*4)
        r=r_ext if (k%4) in (1,2) else r_int
        puntos.append((c+r*math.cos(a-math.pi/dientes/2),c+r*math.sin(a-math.pi/dientes/2)))
    d.polygon(puntos,fill=255)
    d.ellipse((c-345,c-345,c+345,c+345),fill=255)
    d.ellipse((c-150,c-150,c+150,c+150),fill=0)
    im.alpha_composite(sombra(mascara,20,30,80))
    im.alpha_composite(con_mascara(degradado(S,S,(236,237,242),(150,155,168)),mascara))
    # Aro interior oscuro con brillo
    aro=Image.new("L",(S,S),0); d=ImageDraw.Draw(aro)
    d.ellipse((c-230,c-230,c+230,c+230),fill=255); d.ellipse((c-150,c-150,c+150,c+150),fill=0)
    im.alpha_composite(con_mascara(degradado(S,S,(92,96,110),(58,61,72)),aro))
    return im

def app():
    # El icono de las apps que no traen el suyo: una ventana con una línea de viento
    im=Image.new("RGBA",(S,S),(0,0,0,0))
    cuerpo=Image.new("L",(S,S),0); d=ImageDraw.Draw(cuerpo)
    d.rounded_rectangle((130,170,894,854),96,fill=255)
    im.alpha_composite(sombra(cuerpo))
    im.alpha_composite(con_mascara(degradado(S,S,(118,132,160),(74,84,108)),cuerpo))
    franja=Image.new("L",(S,S),0); d=ImageDraw.Draw(franja)
    d.rounded_rectangle((130,170,894,854),96,fill=255); d.rectangle((0,330,S,S),fill=0)
    im.alpha_composite(con_mascara(degradado(S,S,(150,165,196),(128,143,174)),franja))
    detalle=Image.new("RGBA",(S,S),(0,0,0,0)); d=ImageDraw.Draw(detalle)
    for x in (214,286,358): d.ellipse((x-22,250-22,x+22,250+22),fill=(255,255,255,170))
    d.arc((150,480,1050,1380),205,262,fill=(255,255,255,150),width=30)
    d.arc((260,600,1040,1380),210,255,fill=(255,255,255,90),width=22)
    im.alpha_composite(con_mascara(detalle,cuerpo))
    return im

os.makedirs(OUT,exist_ok=True)
for nombre,f in [("archivos",archivos),("configuracion",configuracion),("app",app)]:
    f().resize((256,256),Image.LANCZOS).save(os.path.join(OUT,f"{nombre}.png"))
print("Hecho")
