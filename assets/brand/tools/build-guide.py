"""Rebuild the visual guide. Requires reportlab and Pillow."""
from pathlib import Path
from reportlab.pdfgen import canvas
from reportlab.lib.colors import HexColor
from reportlab.lib.utils import ImageReader
from reportlab.lib.utils import simpleSplit
from PIL import Image
import json
R=Path(__file__).resolve().parent.parent
P=json.loads((R/'source/palette.json').read_text())
W,H=1000,760
c=canvas.Canvas(str(R/'Whystack_Brand_Guide.pdf'),pagesize=(W,H),invariant=1,pageCompression=1)
c.setTitle('whystack | Sky & Mineral brand guide');c.setAuthor('whystack')
def rect(x,y,w,h,color,r=0):
 c.setFillColor(HexColor(color)); c.setStrokeColor(HexColor(color))
 if r:c.roundRect(x,H-y-h,w,h,r,fill=1,stroke=0)
 else:c.rect(x,H-y-h,w,h,fill=1,stroke=0)
def text(s,x,y,size=13,color=None,bold=False):
 c.setFillColor(HexColor(color or P['graphite'])); c.setFont('Helvetica-Bold' if bold else 'Helvetica',size);c.drawString(x,H-y-size,s)
def para(s,x,y,w,size=13,color=None):
 for i,line in enumerate(simpleSplit(s,'Helvetica',size,w)):text(line,x,y+i*size*1.5,size,color)
def img(file,x,y,w,h):
 im=Image.open(R/file); iw,ih=im.size; f=min(w/iw,h/ih)
 c.drawImage(ImageReader(im),x+(w-iw*f)/2,H-y-(h+ih*f)/2,iw*f,ih*f,mask='auto')
def base(n,title,sub):
 rect(0,0,W,H,P['paper']);text('WHYSTACK / SKY & MINERAL',48,28,10,bold=True)
 text(title,48,68,32,bold=True);text(sub,48,115,13)
 rect(48,713,904,1,'#D7DFDF');text('Connected identity / Paper cut + matte 3D',48,728,10);text(f'{n:02d} / 04',910,728,10)
def end():c.showPage()
base(1,'One connected identity.','Three coordinated modules, a shared silhouette and two complementary finishes.')
rect(48,157,440,389,'#EDF1EF',18);rect(512,157,440,389,'#EDF1EF',18)
img('logo/whystack-mark-shadow.png',85,170,366,325);img('logo/whystack-mark-flat.png',550,170,365,325)
text('Dimensional',70,509,16,bold=True);text('Paper cut',534,509,16,bold=True)
img('lockups/whystack-horizontal-dark.png',208,565,584,122)
end()
base(2,'Sky above. Mineral alongside.','Keep the color-to-module mapping consistent across flat and dimensional artwork.')
for i,(name,key,role) in enumerate([('Sky','sky','Upper cap'),('Mineral','mineral','Right module'),('Graphite','graphite','Lower-left base'),('Graphite on dark','graphiteOnDark','Flat base on dark'),('Paper','paper','Light surface'),('Dark','dark','Dark surface')]):
 x=48+i*153;col=P[key]; rect(x,165,137,148,col,12)
 if key=='paper':rect(x,165,137,2,'#D7DFDF')
 text(name,x,331,17,bold=True);text(col.upper(),x,362,13);text(role,x,388,11)
text('Use Graphite on dark only for the Graphite part of the flat mark on dark surfaces.',48,414,12)
rect(48,446,904,216,'#EDF1EF',14)
text('Typography',72,467,15,bold=True);img('wordmark/whystack-wordmark-dark.png',72,500,440,110)
text('Inter',560,472,34,bold=True);text('Regular / Medium / SemiBold',560,520,14)
para('Use the supplied outlined wordmark. Use Inter for interface text and a system monospace font for code.',560,558,350,13)
text('Pastels are identity accents. Graphite and Paper carry body text.',72,633,12)
end()
base(3,'Built for both surfaces.','Use the supplied spacing and match lettering to its background.')
rect(48,157,440,183,'#EDF1EF',15);rect(512,157,440,183,P['dark'],15)
img('lockups/whystack-horizontal-flat-dark.png',68,181,400,118);img('lockups/whystack-horizontal-flat-light.png',532,181,400,118)
text('Paper-cut / light surface',70,309,11);text('Paper-cut / dark surface',534,309,11,P['paper'])
rect(48,363,440,217,'#EDF1EF',15);rect(512,363,440,217,P['dark'],15)
img('logo/whystack-mark-mono-dark.png',66,370,190,170);img('logo/whystack-mark-mono-light.png',532,370,190,170)
para('Single-color output. Transparent seams preserve the three-module structure.',278,408,180,13)
para('Use template images for menu bars and theme-aware trays.',744,408,175,13,P['paper'])
text('Clear space',48,612,15,bold=True);para('Leave 15% of the visible mark width on every side. Preserve orientation and proportions.',48,643,425,12)
text('Minimum sizes',512,612,15,bold=True);para('Prefer a 24 px mark, 160 px horizontal lockup or 120 px stacked lockup. Dedicated 16 px assets cover tight UI.',512,643,425,12)
end()
base(4,'Ready for distribution.','Native containers, web assets, repository graphics and editable sources.')
rect(48,155,904,243,'#EDF1EF',15)
img('icons/macos/whystack-macos.png',65,170,183,183);img('icons/macos/whystack-macos-dark.png',257,170,183,183)
img('repository/github-social-light-1280x640.png',467,176,446,204)
text('macOS light + dark',97,366,11);text('Repository and social artwork',540,366,11)
rows=[('Desktop','ICNS, ICO, Xcode catalog, Linux hicolor PNG/SVG'),('Web','Favicons, touch icon, PWA icons, maskable icons, manifest'),('Product','Paper-cut and monochrome SVGs, PNG/WebP, tray templates'),('Brand','Horizontal and stacked lockups, wordmarks, share cards'),('Sources','Bezier paths, 3D raster master, palette tokens, build scripts')]
for i,(label,detail) in enumerate(rows):
 y=430+i*43;text(label,48,y,14,bold=True);text(detail,202,y,13)
para('Start with README.md; use DISTRIBUTION.md for integration. The 3D master is raster artwork. Vector companions are editable interpretations; no 3D model is included.',48,658,904,11)
end();c.save()
print('Created Whystack_Brand_Guide.pdf')
