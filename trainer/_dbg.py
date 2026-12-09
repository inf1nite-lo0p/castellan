import cv2, sys
from shcbot.terrain import classify, farm_spots, PATCH
for name in sys.argv[1:]:
    img = cv2.imread(f"atlas/raw/{name}.png")
    oasis, blocked = classify(img)
    vis = img.copy()
    for y in range(oasis.shape[0]):
        for x in range(oasis.shape[1]):
            c = (0, 0, 255) if blocked[y, x] else ((0, 255, 0) if oasis[y, x] else None)
            if c: cv2.rectangle(vis, (x*PATCH+5, y*PATCH+5), (x*PATCH+10, y*PATCH+10), c, -1)
    spots = farm_spots(img)
    for s, x, y in spots[:8]:
        cv2.circle(vis, (x, y), 8, (255, 0, 255), -1)
    cv2.circle(vis, (432, 120), 10, (255, 255, 255), -1)
    print(name, spots[:8])
    cv2.imwrite(f"atlas/raw/_terrain_{name}.png", vis)
