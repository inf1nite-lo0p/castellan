"""What the ground on screen is: oasis grass (farms allowed), other ground, or blocked by plants.

Measured on 'A Mighty Oasis': lush oasis grass has a mean hue of 24-32 (OpenCV 0-180 scale),
sand and scrub ~18. Palms, ferns and shrubs block buildings: their shadows are very dark and
shrubs are bright yellow-green. The screen is split into PATCH x PATCH squares.
"""
import cv2
import numpy as np

PATCH = 16
MAP_H = 620                   # map area height (panel below)
OASIS_HUE = 23
MAX_V = 160


def classify(img):
    """(oasis, blocked) boolean grids of shape (rows, cols), one cell per PATCH square."""
    hsv = cv2.cvtColor(img[:MAP_H], cv2.COLOR_BGR2HSV).astype(np.float32)
    H, W = MAP_H // PATCH, img.shape[1] // PATCH
    hsv = hsv[:H * PATCH, :W * PATCH]
    h, s, v = hsv[:, :, 0], hsv[:, :, 1], hsv[:, :, 2]

    def cells(a):
        return a.reshape(H, PATCH, W, PATCH).mean(axis=(1, 3))

    hue, val = cells(h), cells(v)
    dark = cells((v < 50).astype(np.float32))
    shrub = cells(((s > 150) & (v > 150) & (h >= 28) & (h <= 45)).astype(np.float32))
    # buildings: pale stone and plaster (bright, low saturation); sand is more saturated
    pale = cells(((s < 70) & (v > 140)).astype(np.float32))
    building = cv2.dilate((pale > 0.15).astype(np.uint8), np.ones((5, 5), np.uint8)) > 0
    blocked = (dark > 0.12) | (shrub > 0.12) | building
    oasis = (hue >= OASIS_HUE) & (val < MAX_V) & ~blocked
    return oasis, blocked


def trees(img):
    """Cells with trees/palms/ferns/shrubs (dark shadows or bright shrub leaves) - not buildings."""
    hsv = cv2.cvtColor(img[:MAP_H], cv2.COLOR_BGR2HSV).astype(np.float32)
    H, W = MAP_H // PATCH, img.shape[1] // PATCH
    hsv = hsv[:H * PATCH, :W * PATCH]
    h, s, v = hsv[:, :, 0], hsv[:, :, 1], hsv[:, :, 2]

    def cells(a):
        return a.reshape(H, PATCH, W, PATCH).mean(axis=(1, 3))

    dark = cells((v < 50).astype(np.float32))
    shrub = cells(((s > 150) & (v > 150) & (h >= 28) & (h <= 45)).astype(np.float32))
    return (dark > 0.12) | (shrub > 0.12)


def sandy(img):
    """Cells that are mostly bare sand. Scrub (sprouts on sand, NOT oasis) has clumps of these:
    measured, farm footprints that worked had 1-4 such cells, ones refused as 'not oasis' 8-9."""
    hsv = cv2.cvtColor(img[:MAP_H], cv2.COLOR_BGR2HSV).astype(np.float32)
    H, W = MAP_H // PATCH, img.shape[1] // PATCH
    hsv = hsv[:H * PATCH, :W * PATCH]
    sand = ((hsv[:, :, 0] < 21) & (hsv[:, :, 2] > 130)).astype(np.float32)
    return sand.reshape(H, PATCH, W, PATCH).mean(axis=(1, 3)) > 0.4


def diamond_mask(rows, cols, cx, cy, half_w, half_h):
    """Cells whose centre lies inside the isometric diamond centred on (cx, cy) in screen px."""
    ys = (np.arange(rows) + 0.5) * PATCH
    xs = (np.arange(cols) + 0.5) * PATCH
    X, Y = np.meshgrid(xs, ys)
    return (np.abs(X - cx) / half_w + np.abs(Y - cy) / half_h) <= 1


def farm_spots(img, half_w=150, half_h=75, step=32, min_oasis=0.9, max_blocked=0.01, max_sandy=5):
    """Candidate farm centres, best first: (score, x, y). The footprint must be almost all oasis
    and free of plants. half_w/half_h are a little smaller than the ~340x170 px ghost."""
    oasis, blocked = classify(img)
    sand = sandy(img)
    rows, cols = oasis.shape
    out = []
    for cy in range(half_h, MAP_H - half_h, step):
        for cx in range(half_w, img.shape[1] - half_w, step):
            if cx > 790 and cy > 520:      # the advisor covers the bottom-right corner
                continue
            m = diamond_mask(rows, cols, cx, cy, half_w, half_h)
            if blocked[m].mean() > max_blocked or int(sand[m].sum()) > max_sandy:
                continue
            score = float(oasis[m].mean())
            if score >= min_oasis:
                out.append((score, cx, cy))
    out.sort(reverse=True)
    return out
