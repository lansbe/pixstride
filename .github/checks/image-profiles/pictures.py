from pathlib import Path as P
import sys
from PIL import Image,ImageDraw
import random
d=P(sys.argv[2]);r=random.Random(192)
for k in range(4):
 im=Image.new('L',(720,510))
 if k==0:im.putdata([r.randrange(256) for _ in range(im.width*im.height)])
 if k==1:im.putdata([int(255*((x+2*y)%520)/519) for y in range(im.height) for x in range(im.width)])
 if k==2:
  dr=ImageDraw.Draw(im)
  for _ in range(400):x=r.randrange(700);y=r.randrange(480);dr.rectangle((x,y,x+r.randrange(1,45),y+r.randrange(1,21)),fill=r.randrange(256))
 if k==3:
  pic=next(P(sys.argv[1]).glob('v3-photo-jpeg-*.jpg')); im=Image.open(pic).convert('L')
 im.save(d/f'input{k}.pgm')
