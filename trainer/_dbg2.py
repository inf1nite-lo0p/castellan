import cv2
from shcbot.labels import LabelReader
i = cv2.imread("atlas/raw/g2_rdebug.png"); r = LabelReader()
print(r.title(i), r.ration_level(i))
