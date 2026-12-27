"""Score Cotton's preview PNGs against the two unmodified sRGB JPEGs.

Usage: python tools/compare_art.py PREVIEW_DIR BANDS_JPEG CONTOURS_JPEG
Requires numpy and opencv-python. No reference data is read by the renderer.
"""
from pathlib import Path
import sys

import cv2
import numpy as np


def score(directory, name, jpeg, dpi):
    proof = cv2.imread(str(directory / (name + "-preview.png")))
    # A reduced JPEG decode keeps the large scan out of full-size RGB memory.
    decode = cv2.IMREAD_REDUCED_COLOR_4 if dpi == 2400 else cv2.IMREAD_REDUCED_COLOR_2
    scan = cv2.imread(jpeg, decode)
    if proof is None or scan is None:
        raise FileNotFoundError(f"Missing {name} preview or JPEG")
    h, w = proof.shape[:2]
    if abs(scan.shape[0] * w / scan.shape[1] - h) > 2:
        raise ValueError(f"Unexpected {name} aspect ratio")
    ref = cv2.resize(scan, (w, h), interpolation=cv2.INTER_AREA)
    print(name)
    for width in (128, 512, w):
        size = (width, round(h * width / w))
        a, b = (cv2.resize(x, size, interpolation=cv2.INTER_AREA) for x in (ref, proof))
        mae = cv2.absdiff(a, b).mean()
        print(f"  {width:4} px wide   mean absolute channel error {mae:.2f} / 255")
    # Symmetric tolerance check of strong strokes and wash boundaries.
    # Flat white margins never count as matched edges.
    def edges(bgr):
        gray = cv2.cvtColor(bgr, cv2.COLOR_BGR2GRAY)
        return cv2.Canny(cv2.GaussianBlur(gray, (7, 7), 1.5), 45, 95) != 0

    a, b = edges(ref), edges(proof)
    mm = scan.shape[1] * (4 if dpi == 2400 else 2) * 25.4 / dpi / w
    for tolerance in (0.15, 0.50):
        def hits(source, target):
            dist = cv2.distanceTransform((~target).astype(np.uint8), cv2.DIST_L2, 5)
            return np.mean(dist[source] * mm <= tolerance)

        precision, recall = hits(b, a), hits(a, b)
        print(f"  {tolerance:.2f} mm   edge precision {precision:.1%}   recall {recall:.1%}")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    score(Path(sys.argv[1]), "bands", sys.argv[2], 2400)
    score(Path(sys.argv[1]), "contours", sys.argv[3], 1200)
