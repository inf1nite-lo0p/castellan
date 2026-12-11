from PIL import Image, ImageDraw, ImageFont
F=lambda n: ImageFont.truetype('/mnt/c/Windows/Fonts/seguisb.ttf', n)
R=lambda n: ImageFont.truetype('/mnt/c/Windows/Fonts/segoeui.ttf', n)
src=Image.open('/tmp/claude-1000/s/882669978045/scratchpad/shots/score-full.png').convert('RGB')
bg=src.getpixel((5,500))
chart=src.crop((0,170,1920,1000))          # the chart itself: legend row, plot, axis
d=ImageDraw.Draw(chart,'RGBA')
def tag(x,y,head,sub,col):
    w=max(d.textlength(head,font=F(21)),d.textlength(sub,font=R(16)))+30
    d.rounded_rectangle([x,y,x+w,y+56],9,fill=(16,18,24,235),outline=col+(255,),width=2)
    d.rectangle([x,y+9,x+5,y+47],fill=col+(255,))
    d.text((x+16,y+7),head,font=F(21),fill=(255,255,255,255)); d.text((x+16,y+32),sub,font=R(16),fill=(200,206,216,255))
TEAL,YEL,PINK,GOLD=(62,196,160),(232,236,96),(255,110,170),(232,190,110)
tag(1500,10,'econ8: the current run','a network, fresh start, wealth × people',TEAL)
tag(1420,300,'econ5: the first network','PPO, gold × people',YEL)
tag(1420,462,'econ2: plan search','no network: evolving fixed plans',PINK)
tag(190,60,'The human game','dashed: on econ8’s score · solid: on the older score',GOLD)
P=44; TOP=118; W=chart.width+2*P; H=chart.height+TOP+P
out=Image.new('RGB',(W,H),(13,15,20)); o=ImageDraw.Draw(out)
o.rounded_rectangle([P-1,TOP-1,W-P,H-P],10,fill=bg,outline=(52,58,70),width=1)
out.paste(chart,(P,TOP))
o.text((P,18),'Three attempts at the same game',font=F(38),fill=(255,255,255))
o.text((P,74),'Every dot is one ten-minute game. Stepped lines: the best game so far. Thin lines: the running average. Straight from the console.',font=R(21),fill=(170,178,192))
out=out.resize((1600,int(H*1600/W)),Image.LANCZOS)
out.save(__import__('os').path.join(__import__('os').path.dirname(__import__('os').path.abspath(__file__)), 'score.png'), optimize=True); print(out.size)
