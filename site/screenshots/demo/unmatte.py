#!/usr/bin/env python3
"""unmatte.py BLACK WHITE OUT: the window with its transparent shadow and corners, from the same
capture over a black and over a white background."""

import sys

import numpy as np
from PIL import Image

black, white = (np.asarray(Image.open(p).convert("RGB"), dtype=float) for p in sys.argv[1:3])
alpha = np.clip(255 - (white - black).max(axis=2), 0, 255)
color = np.clip(black * 255 / np.maximum(alpha, 1)[..., None], 0, 255)
Image.fromarray(np.dstack([color, alpha]).round().astype("uint8"), "RGBA").save(sys.argv[3])
