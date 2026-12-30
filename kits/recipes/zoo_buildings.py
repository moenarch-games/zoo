"""Zoo's buildings, stalls and small props in the toy style of ``zoo_scenery.py`` (kits/zoo-buildings.md).

One run builds one piece. The recipe declares ``zoo_scenery.py`` as its Python input ``zoo`` and lays everything with
that file's ``Builder``, so the shapes, the ``zoo-*`` materials and the palette are one family with the scenery.

Frame: metres (one Zoo tile is 1 m), glTF right-handed +Y up, front +Z, origin at the centre of the footprint on the
ground (y = 0). Each piece is one mesh node ``zoo.<kind>.<variant>.mesh`` with plain opaque colours, no textures and no
vertex colours. There is no randomness.

People in Zoo are about 0.51 m tall (asset-tooling's ``toy-people`` at 0.32), so a door is 0.56 m, a counter 0.36 m and
a seat 0.13 m high. In the code below the front is -y (Blender axes).
"""
import math

from types import SimpleNamespace

import bmesh
import bpy
from mathutils import Matrix, Vector

# name: (sRGB base colour, roughness); merged into the scenery's palette.
MATERIALS = {
    "stall-orange": ((0.91, 0.53, 0.2), 0.6),
    "stall-blue": ((0.27, 0.62, 0.8), 0.6),
    "stall-white": ((0.98, 0.95, 0.88), 0.7),
    "stall-dark": ((0.3, 0.22, 0.17), 0.85),
    "bun": ((0.87, 0.62, 0.3), 0.6),
    "patty": ((0.4, 0.25, 0.17), 0.8),
    "lettuce": ((0.47, 0.72, 0.28), 0.65),
    "cheese": ((0.97, 0.76, 0.24), 0.55),
    "red": ((0.84, 0.28, 0.23), 0.5),
    "bath-wall": ((0.85, 0.91, 0.93), 0.8),
    "bath-roof": ((0.33, 0.53, 0.68), 0.7),
    "bath-door": ((0.29, 0.47, 0.64), 0.6),
    "tank": ((0.32, 0.57, 0.78), 0.5),
    "water": ((0.45, 0.76, 0.87), 0.35),
    "murky": ((0.55, 0.52, 0.4), 0.6),
    "metal-light": ((0.78, 0.82, 0.84), 0.45),
    "caution": ((0.98, 0.78, 0.2), 0.55),
    "caution-dark": ((0.17, 0.16, 0.16), 0.7),
    "thatch": ((0.82, 0.67, 0.36), 0.9),
    "thatch-dark": ((0.68, 0.53, 0.27), 0.9),
    "cut-wood": ((0.85, 0.68, 0.45), 0.8),
    "purple": ((0.55, 0.42, 0.7), 0.55),
}

zoo = None


# ------------------------------------------------------------------------------------------------------- shapes

def add(b, mat, piece, smooth=True):
    index = b.slot(mat)
    for face in piece.faces:
        face.material_index = index
        face.smooth = smooth
    mesh = bpy.data.meshes.new("zoo-piece")
    piece.to_mesh(mesh)
    piece.free()
    b.bm.from_mesh(mesh)
    bpy.data.meshes.remove(mesh)


def outline(x, y, radius, steps=3):
    """A rectangle over the ranges ``x`` and ``y`` with round corners, counter-clockwise from above."""
    points = []
    for cx, cy, start in ((x[1] - radius, y[1] - radius, 0), (x[0] + radius, y[1] - radius, 90), (x[0] + radius, y[0] + radius, 180), (x[1] - radius, y[0] + radius, 270)):
        points += [(cx + radius * math.cos(math.radians(start + 90 * k / steps)), cy + radius * math.sin(math.radians(start + 90 * k / steps))) for k in range(steps + 1)]
    return points


def rounded(b, mat, x, y, z, radius=0.05, soft=0.0, steps=3):
    """A box with round upright corners and, by ``soft``, a chamfered upper edge."""
    rows = [(z[0], 0), (z[1] - soft, 0)] + ([(z[1], soft)] if soft else [])
    piece = bmesh.new()
    rings = [[piece.verts.new((px, py, height)) for px, py in outline((x[0] + inset, x[1] - inset), (y[0] + inset, y[1] - inset), max(0.004, radius - inset), steps)] for height, inset in rows]
    piece.faces.new(list(reversed(rings[0])))
    for low, high in zip(rings, rings[1:]):
        for i in range(len(low)):
            j = (i + 1) % len(low)
            piece.faces.new((low[i], low[j], high[j], high[i]))
    piece.faces.new(rings[-1])
    add(b, mat, piece)


def hip_roof(b, mat, x, y, z, ridge, lip=0.035):
    """A roof over a rectangle: a low edge, then four slopes up to a ridge along x."""
    piece = bmesh.new()
    corners = ((x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1]))
    low, eave = [[piece.verts.new((px, py, height)) for px, py in corners] for height in (z[0], z[0] + lip)]
    middle = (y[0] + y[1]) / 2
    left, right = piece.verts.new((-ridge, middle, z[1])), piece.verts.new((ridge, middle, z[1]))
    piece.faces.new(list(reversed(low)))
    for i in range(4):
        j = (i + 1) % 4
        piece.faces.new((low[i], low[j], eave[j], eave[i]))
    if ridge > 0:
        for face in ((eave[0], eave[1], right, left), (eave[1], eave[2], right), (eave[2], eave[3], left, right), (eave[3], eave[0], left)):
            piece.faces.new(face)
    else:
        piece.verts.remove(right)
        for i in range(4):
            piece.faces.new((eave[i], eave[(i + 1) % 4], left))
    add(b, mat, piece, smooth=False)


def flat(b, mat, points, y, thick):
    """A thin plate standing upright: ``points`` in (x, z), its face at ``y`` towards the front."""
    b.prism(mat, points, (y, y + thick), "y")


def disc(cx, cz, radius, steps=12):
    return [(cx + radius * math.cos(2 * math.pi * k / steps), cz + radius * math.sin(2 * math.pi * k / steps)) for k in range(steps)]


def turned(points, degrees, cx=0.0, cz=0.0):
    c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    return [(cx + (x - cx) * c - (z - cz) * s, cz + (x - cx) * s + (z - cz) * c) for x, z in points]


def rect(x0, x1, z0, z1):
    return [(x0, z0), (x1, z0), (x1, z1), (x0, z1)]


def awning(b, colours, half, front, reach, top, stripes, drop=0.13, hem=0.06):
    """A striped cloth out from the wall at ``front``, with a scalloped hem."""
    wide = 2 * half / stripes
    for i in range(stripes):
        x0, mat = -half + wide * i, colours[i % 2]
        b.prism(mat, [(front, top), (front - reach, top - drop), (front - reach, top - drop - 0.012), (front, top - 0.02)], (x0, x0 + wide))
        flat(b, mat, [(x0, top - drop), (x0 + wide, top - drop), (x0 + wide, top - drop - hem * 0.55), (x0 + wide / 2, top - drop - hem), (x0, top - drop - hem * 0.55)], front - reach - 0.008, 0.012)


def paw(b, mat, cx, cz, size, y, thick=0.012):
    flat(b, mat, [(cx + (x - cx) * 1.25, z) for x, z in disc(cx, cz - 0.16 * size, 0.30 * size, 10)], y, thick)
    for x, z, r in ((-0.40, 0.10, 0.13), (-0.15, 0.32, 0.15), (0.15, 0.32, 0.15), (0.40, 0.10, 0.13)):
        flat(b, mat, disc(cx + x * size, cz + z * size, r * size, 8), y, thick)


def spanner(cx, cz, size):
    """The outlines of a spanner lying at 45 degrees: a handle and two open jaws."""
    parts = [rect(cx - 0.10 * size, cx + 0.10 * size, cz - 0.42 * size, cz + 0.42 * size)]
    for sign in (1, -1):
        at = cz + sign * 0.52 * size
        jaw = [(0.24, 0.02), (0.30, 0.16), (0.26, 0.34), (0.10, 0.34), (0.10, 0.14), (-0.10, 0.14), (-0.10, 0.34), (-0.26, 0.34), (-0.30, 0.16), (-0.24, 0.02), (-0.12, -0.12), (0.12, -0.12)]
        parts.append([(cx + x * size, at + sign * z * size) for x, z in jaw][:: sign])
    return [turned(points, -45, cx, cz) for points in parts]


# --------------------------------------------------------------------------------------------- the park's entrance

def letter_o(b, mat, cx, cz, half, y, thick):
    for start in (0, 180):
        outer = [(cx + half * 0.9 * math.cos(math.radians(start + 180 * k / 6)), cz + half * math.sin(math.radians(start + 180 * k / 6))) for k in range(7)]
        inner = [(cx + half * 0.42 * math.cos(math.radians(start + 180 * k / 6)), cz + half * 0.50 * math.sin(math.radians(start + 180 * k / 6))) for k in range(7)]
        flat(b, mat, outer + inner[::-1], y, thick)


def build_gate_entrance(b):
    # Two round towers with pointed roofs and pennants, and between them the board with ZOO on both sides.
    for side, pennant in ((-1, "plaza-gold"), (1, "stall-blue")):
        x = side * 0.74
        b.lathe("rock-light", [(0, 0), (0.25, 0), (0.25, 0.1), (0.22, 0.13)], (x, 0, 0), segments=14)
        b.lathe("plaza-wall", [(0.21, 0.12), (0.195, 1.24)], (x, 0, 0), segments=14)
        b.lathe("plaza-trim", [(0.2, 1.2), (0.235, 1.24), (0.235, 1.3), (0.19, 1.3)], (x, 0, 0), segments=14)
        b.lathe("plaza-roof", [(0, 1.29), (0.27, 1.29), (0.28, 1.32), (0.13, 1.56), (0.03, 1.8), (0, 1.8)], (x, 0, 0), segments=14)
        b.lathe("plaza-gold", zoo.ball(0.035, 4), (x, 0, 1.81), segments=8)
        b.lathe("iron", [(0.01, 1.82), (0.01, 2.1)], (x, 0, 0), segments=5)
        flat(b, pennant, [(x + 0.01 * side, 2.1), (x + 0.24 * side, 2.03), (x + 0.01 * side, 1.95)], -0.006, 0.012)
        # A window and a lantern on both faces.
        for face in (-1, 1):
            b.box("plaza-trim", (x - 0.065, x + 0.065), tuple(sorted((face * 0.19, face * 0.215))), (0.72, 0.98))
            b.box("glass", (x - 0.045, x + 0.045), tuple(sorted((face * 0.2, face * 0.225))), (0.745, 0.955))
    spring, inner, outer = 1.08, 0.52, 0.56
    band = [(x, spring + (z - spring) * 0.42) for x, z in zoo.arc(0, spring, outer, 0, 180, 12) + zoo.arc(0, spring, inner, 180, 0, 12)]
    b.prism("plaza-green", band, (-0.08, 0.08), "y")
    # The board stands on the arch: a gold frame, a green field and cream letters, readable from both sides.
    rows = outline((-0.53, 0.53), (1.33, 1.76), 0.1)
    b.prism("plaza-gold", rows, (-0.05, 0.05), "y")
    b.prism("plaza-green", outline((-0.49, 0.49), (1.37, 1.72), 0.07), (-0.062, 0.062), "y")
    for y, turn in ((-0.082, 1), (0.062, -1)):
        x = lambda v: v * turn
        flat(b, "stall-white", rect(*sorted((x(-0.42), x(-0.18))), 1.625, 1.68), y, 0.02)
        flat(b, "stall-white", rect(*sorted((x(-0.42), x(-0.18))), 1.41, 1.465), y, 0.02)
        flat(b, "stall-white", [(x(-0.42), 1.465), (x(-0.345), 1.465), (x(-0.18), 1.625), (x(-0.255), 1.625)][:: turn], y, 0.02)
        letter_o(b, "stall-white", x(0.0), 1.545, 0.135, y, 0.02)
        letter_o(b, "stall-white", x(0.3), 1.545, 0.135, y, 0.02)
    # Two ears and a pair of horns look over the board: somebody lives here.
    for side in (-1, 1):
        b.lathe("bun", [(0.02, 0), (0.016, 0.1), (0.03, 0.115), (0.03, 0.145), (0, 0.16)], (side * 0.045, 0, 1.94), segments=6)
        b.lathe("bun", [(0, -0.09), (0.035, -0.04), (0.035, 0.03), (0, 0.09)], (side * 0.15, 0, 1.95), segments=6, scale=(1, 0.5, 1), tilt=(68, 0 if side > 0 else 180))
        b.lathe("caution-dark", zoo.ball(0.018, 3), (side * 0.07, -0.088, 1.9), segments=6)
    b.lathe("bun", [(0, 0), (0.115, 0), (0.12, 0.12), (0.075, 0.2), (0, 0.215)], (0, 0, 1.75), segments=10)
    b.lathe("stall-white", zoo.ball(0.07, 5), (0, -0.085, 1.81), segments=8, scale=(1.1, 0.7, 0.75))
    for side in (-1, 1):
        b.lathe("patty", zoo.ball(0.01, 3), (side * 0.025, -0.135, 1.825), segments=5)
    return {"opening": {"width": 0.98, "height": spring}, "passage": "z", "words": "ZOO"}


def build_booth_ticket(b):
    # A small round-cornered booth under a pointed roof, with a big golden ticket on it.
    rounded(b, "rock-light", (-0.33, 0.33), (-0.31, 0.31), (0, 0.08), 0.09)
    rounded(b, "plaza-wall", (-0.3, 0.3), (-0.28, 0.28), (0.08, 0.76), 0.08)
    rounded(b, "plaza-trim", (-0.33, 0.33), (-0.31, 0.31), (0.76, 0.82), 0.09)
    hip_roof(b, "plaza-roof", (-0.38, 0.38), (-0.36, 0.36), (0.82, 1.12), 0)
    for y0, y1 in ((-0.295, -0.27),):
        b.box("plaza-trim", (-0.2, 0.2), (y0, y1), (0.37, 0.7))
        b.box("stall-dark", (-0.17, 0.17), (y0 - 0.006, y1), (0.4, 0.67))
    b.box("plaza-green", (-0.24, 0.24), (-0.37, -0.27), (0.34, 0.375))
    b.box("plaza-green", (-0.3 - 0.012, -0.28), (-0.11, 0.11), (0.08, 0.62))  # the seller's door
    b.lathe("plaza-gold", zoo.ball(0.016, 3), (-0.32, 0.075, 0.34), segments=5)
    # The ticket: notched at both ends, with a star of two squares.
    ticket = [(-0.21, 0.0), (0.21, 0.0), (0.21, 0.06), (0.175, 0.095), (0.21, 0.13), (0.21, 0.19), (-0.21, 0.19), (-0.21, 0.13), (-0.175, 0.095), (-0.21, 0.06)]
    place = lambda points: turned([(x, z + 0.88) for x, z in points], 9, 0, 0.98)
    flat(b, "plaza-gold", place(ticket), -0.335, 0.035)
    for face in (-0.342, -0.292):
        flat(b, "red", place(turned(rect(-0.045, 0.045, 0.05, 0.14), 0, 0, 0.095)), face, 0.007)
        flat(b, "red", place(turned(rect(-0.045, 0.045, 0.05, 0.14), 45, 0, 0.095)), face, 0.007)
    return {"front": "tickets"}


# ------------------------------------------------------------------------------------------------ staff buildings

def build_depot_care(b):
    # The animal-care barn: a gambrel roof with a cupola, a big plank door and a paw over it.
    rounded(b, "rock-light", (-0.47, 0.47), (-0.44, 0.44), (0, 0.08), 0.04)
    front, back = -0.38, 0.4
    gable = [(-0.42, 0.08), (0.42, 0.08), (0.42, 0.62), (0.29, 0.86), (0, 1.0), (-0.29, 0.86), (-0.42, 0.62)]
    b.prism("plaza-wall", gable, (front, back), "y")
    for side in (-1, 1):
        for a, c in (((0.47, 0.585), (0.315, 0.88)), ((0.315, 0.88), (0, 1.03))):
            slab = [(side * a[0], a[1]), (side * c[0], c[1]), (side * c[0], c[1] + 0.05), (side * (a[0] + 0.02), a[1] + 0.035)]
            b.prism("plaza-green", slab if side > 0 else slab[::-1], (front - 0.05, back + 0.05), "y")
    for side in (-1, 1):  # corner boards
        b.box("plaza-trim", tuple(sorted((side * 0.43, side * 0.37))), (front - 0.012, front + 0.02), (0.08, 0.62))
    # The door: two leaves with braces.
    b.box("plaza-trim", (-0.27, 0.27), (front - 0.02, front), (0.08, 0.63))
    for side in (-1, 1):
        x0, x1 = sorted((side * 0.01, side * 0.24))
        b.box("wood", (x0, x1), (front - 0.032, front), (0.08, 0.6))
        middle = side * 0.125
        for z0, z1 in ((0.1, 0.135), (0.32, 0.355), (0.545, 0.58)):
            b.box("cut-wood", (x0 + 0.01, x1 - 0.01), (front - 0.044, front - 0.03), (z0, z1))
        for z in (0.225, 0.45):
            b.box("cut-wood", (middle - 0.135, middle + 0.135), (front - 0.042, front - 0.03), (z - 0.016, z + 0.016), roll=(side * 42, (middle, z)))
    # The paw on a golden shield, and the hay loft's round window behind it on the other gable.
    flat(b, "plaza-gold", disc(0, 0.77, 0.115, 14), front - 0.03, 0.03)
    paw(b, "patty", 0, 0.775, 0.15, front - 0.042)
    flat(b, "plaza-trim", disc(0, 0.72, 0.1, 12), back, 0.015)
    flat(b, "glass", disc(0, 0.72, 0.075, 12), back, 0.022)
    # A cupola on the ridge.
    b.box("plaza-trim", (-0.09, 0.09), (-0.05, 0.13), (0.98, 1.14))
    for x in (-0.045, 0.0, 0.045):
        b.box("stall-dark", (x - 0.014, x + 0.014), (-0.056, 0.136), (1.055, 1.12))
    piece = bmesh.new()
    low = [piece.verts.new(p) for p in ((-0.125, -0.085, 1.14), (0.125, -0.085, 1.14), (0.125, 0.165, 1.14), (-0.125, 0.165, 1.14))]
    top = piece.verts.new((0, 0.04, 1.27))
    piece.faces.new(low[::-1])
    for i in range(4):
        piece.faces.new((low[i], low[(i + 1) % 4], top))
    add(b, "plaza-roof", piece, smooth=False)
    b.lathe("plaza-gold", zoo.ball(0.025, 3), (0, 0.04, 1.28), segments=6)
    return {"front": "door", "door": [0.48, 0.52]}


def build_crate_feed(b):
    # An open crate of carrots and greens, one unit of the depot's stock.
    b.box("cut-wood", (-0.07, 0.07), (-0.055, 0.055), (0, 0.075))
    for x0, x1, y0, y1 in ((-0.078, 0.078, -0.062, -0.05), (-0.078, 0.078, 0.05, 0.062), (-0.078, -0.066, -0.05, 0.05), (0.066, 0.078, -0.05, 0.05)):
        b.box("wood", (x0, x1), (y0, y1), (0.045, 0.085))
        b.box("wood", (x0, x1), (y0, y1), (0.0, 0.03))
    for x, y, mat in ((-0.035, -0.015, "stall-orange"), (0.0, 0.02, "lettuce"), (0.035, -0.012, "stall-orange")):
        b.lathe(mat, zoo.ball(0.03, 3), (x, y, 0.085), segments=6)
    return {"goods": "carrots"}


# -------------------------------------------------------------------------------------------------------- stalls

def jars(b, places, z):
    for x, y, mat in places:
        b.lathe(mat, [(0, 0), (0.032, 0), (0.032, 0.07), (0.022, 0.085), (0, 0.085)], (x, y, z), segments=8)


def build_stall_food(b):
    # The snack stall: an open hatch under a striped awning, and a burger on the roof to be seen from afar.
    front, back = -0.22, 0.33
    rounded(b, "rock-light", (-0.43, 0.43), (front - 0.03, back + 0.03), (0, 0.07), 0.05)
    b.box("stall-dark", (-0.36, 0.36), (front + 0.03, back - 0.03), (0.07, 0.09))
    b.box("stall-white", (-0.4, 0.4), (back - 0.05, back), (0.07, 0.84))
    for side in (-1, 1):
        b.box("stall-white", tuple(sorted((side * 0.35, side * 0.4))), (front, back - 0.05), (0.07, 0.84))
        b.box("stall-orange", tuple(sorted((side * 0.348, side * 0.408))), (front - 0.008, front + 0.05), (0.07, 0.84))
    b.box("stall-white", (-0.35, 0.35), (front, front + 0.04), (0.07, 0.35))
    for x in (-0.22, 0, 0.22):  # panels under the counter
        b.box("stall-orange", (x - 0.085, x + 0.085), (front - 0.01, front), (0.12, 0.3))
    rounded(b, "cut-wood", (-0.42, 0.42), (front - 0.11, front + 0.07), (0.35, 0.385), 0.03)
    # Behind the seller a shelf with jars; a griddle and sauce on the counter.
    b.box("wood", (-0.32, 0.32), (back - 0.12, back - 0.05), (0.52, 0.54))
    jars(b, ((-0.24, back - 0.085, "red"), (-0.13, back - 0.085, "caution"), (0.02, back - 0.085, "lettuce"), (0.22, back - 0.085, "bun")), 0.54)
    b.box("iron", (0.13, 0.32), (front - 0.055, front + 0.05), (0.385, 0.42))
    for x in (0.18, 0.27):
        b.lathe("patty", [(0, 0), (0.035, 0), (0.035, 0.015), (0, 0.015)], (x, front, 0.42), segments=8)
    for x, mat in ((-0.33, "red"), (-0.27, "caution")):
        b.lathe(mat, [(0, 0), (0.02, 0), (0.02, 0.05), (0.006, 0.08), (0, 0.08)], (x, front - 0.04, 0.385), segments=6)
    awning(b, ("stall-orange", "stall-white"), 0.43, front + 0.02, 0.24, 0.86, 7)
    rounded(b, "stall-white", (-0.43, 0.43), (front - 0.02, back + 0.03), (0.84, 0.9), 0.05, 0.015)
    # The burger.
    y = 0.05
    b.lathe("bun", [(0, 0), (0.2, 0), (0.235, 0.03), (0.235, 0.06), (0.2, 0.075), (0, 0.075)], (0, y, 0.9), segments=16)
    b.lathe("lettuce", [(0, 0), (0.255, 0), (0.262, 0.015), (0.24, 0.03), (0, 0.03)], (0, y, 0.972), segments=16, lump=lambda a, h: 1 + 0.05 * math.sin(8 * a))
    b.lathe("patty", [(0, 0), (0.23, 0), (0.245, 0.03), (0.23, 0.06), (0, 0.06)], (0, y, 1.0), segments=16)
    b.block("cheese", [(1.058, -0.2, 0.2, y - 0.2, y + 0.2), (1.072, -0.2, 0.2, y - 0.2, y + 0.2)])
    b.lathe("bun", [(0, 0), (0.225, 0), (0.24, 0.03), (0.215, 0.1), (0.14, 0.155), (0, 0.175)], (0, y, 1.072), segments=16)
    for a, r, z in ((20, 0.1, 0.163), (95, 0.13, 0.152), (170, 0.1, 0.163), (245, 0.13, 0.152), (315, 0.12, 0.156), (0, 0.0, 0.172)):
        b.lathe("stall-white", zoo.ball(0.014, 3), (r * math.cos(math.radians(a)), y + r * math.sin(math.radians(a)), 1.072 + z), segments=5, scale=(1, 0.6, 0.5))
    return {"front": "counter", "counterHeight": 0.385, "seller": [0, 0, -0.06]}


def build_stall_drink(b):
    # The lemonade stand: a round counter under a striped parasol with a big cup on top.
    b.lathe("rock-light", [(0, 0), (0.42, 0), (0.42, 0.06), (0, 0.06)], segments=20)
    b.lathe("stall-dark", [(0.33, 0.062), (0, 0.062)], segments=20)
    b.lathe("stall-white", [(0.385, 0.06), (0.385, 0.33)], segments=20)
    b.lathe("stall-blue", [(0.386, 0.12), (0.396, 0.13), (0.396, 0.25), (0.386, 0.26)], segments=20)
    b.lathe("stall-white", [(0.31, 0.33), (0.31, 0.06)], segments=20)
    b.lathe("cut-wood", [(0.29, 0.33), (0.43, 0.33), (0.435, 0.345), (0.43, 0.365), (0.29, 0.365), (0.29, 0.33)], segments=20)
    for i in range(4):
        a = math.radians(45 + 90 * i)
        b.lathe("stall-white", [(0.016, 0.36), (0.016, 0.86)], (0.36 * math.cos(a), 0.36 * math.sin(a), 0), segments=6)
    # The parasol: twelve gores in two colours, a scalloped edge.
    n, rim, top, edge = 12, 0.49, 1.06, 0.82
    for i in range(n):
        a0, a1 = 2 * math.pi * i / n, 2 * math.pi * (i + 1) / n
        mid = (a0 + a1) / 2
        at = lambda a, r, z: (r * math.cos(a), r * math.sin(a), z)
        piece = bmesh.new()
        t0, t1 = piece.verts.new(at(a0, 0.05, top)), piece.verts.new(at(a1, 0.05, top))
        p, q = piece.verts.new(at(a0, rim, edge)), piece.verts.new(at(a1, rim, edge))
        h0, h1, hm = piece.verts.new(at(a0, rim, edge - 0.03)), piece.verts.new(at(a1, rim, edge - 0.03)), piece.verts.new(at(mid, rim * 1.0, edge - 0.065))
        under = piece.verts.new(at(mid, 0.05, top - 0.03))
        piece.faces.new((p, q, t1, t0))
        piece.faces.new((p, h0, hm, h1, q))
        piece.faces.new((h0, under, h1, hm))
        add(b, "stall-blue" if i % 2 == 0 else "stall-white", piece, smooth=False)
    b.lathe("stall-blue", [(0.07, 1.02), (0.07, 1.07), (0, 1.07)], segments=10)
    # The cup, with a lid, a lemon on the rim and a straw.
    b.lathe("stall-white", [(0, 1.06), (0.095, 1.06), (0.135, 1.33), (0.0, 1.33)], segments=14)
    b.lathe("caution", [(0.106, 1.12), (0.112, 1.12), (0.133, 1.25), (0.128, 1.25)], segments=14)
    b.lathe("stall-blue", [(0.0, 1.32), (0.145, 1.32), (0.145, 1.35), (0.11, 1.365), (0, 1.37)], segments=14)
    b.lathe("red", [(0.016, 0), (0.016, 0.2), (0, 0.2)], (0.03, 0.0, 1.36), segments=6, tilt=(12, 0))
    # On the counter: two dispensers and cups.
    for a, mat in ((-110, "caution"), (-70, "red")):
        x, y = 0.36 * math.cos(math.radians(a)), 0.36 * math.sin(math.radians(a))
        b.lathe("glass", [(0, 0), (0.05, 0), (0.05, 0.03)], (x, y, 0.365), segments=10)
        b.lathe(mat, [(0.05, 0.03), (0.055, 0.12), (0, 0.12)], (x, y, 0.365), segments=10)
        b.lathe("stall-white", [(0.058, 0.115), (0.058, 0.135), (0.015, 0.15), (0, 0.17)], (x, y, 0.365), segments=10)
    for a in (150, 165, 30):
        b.lathe("stall-white", [(0, 0), (0.018, 0), (0.025, 0.05), (0, 0.05)], (0.36 * math.cos(math.radians(a)), 0.36 * math.sin(math.radians(a)), 0.365), segments=7)
    return {"front": "counter", "counterHeight": 0.365, "seller": [0, 0, 0]}


def build_toilets_park(b):
    # A small bath house: two doors with a figure over each, a hipped roof and round windows.
    front, back = -0.3, 0.3
    rounded(b, "rock-light", (-0.43, 0.43), (front - 0.05, back + 0.03), (0, 0.06), 0.04)
    rounded(b, "bath-wall", (-0.4, 0.4), (front, back), (0.06, 0.82), 0.035)
    b.box("stall-white", (-0.405, 0.405), (front - 0.006, back + 0.006), (0.06, 0.13))
    rounded(b, "stall-white", (-0.43, 0.43), (front - 0.03, back + 0.03), (0.82, 0.86), 0.04)
    hip_roof(b, "bath-roof", (-0.47, 0.47), (front - 0.08, back + 0.08), (0.86, 1.1), 0.2)
    for side in (-1, 1):
        x = side * 0.19
        b.box("stall-white", (x - 0.125, x + 0.125), (front - 0.015, front), (0.06, 0.6))
        b.box("bath-door", (x - 0.1, x + 0.1), (front - 0.028, front), (0.06, 0.57))
        b.box("stall-white", (x - 0.07, x + 0.07), (front - 0.034, front), (0.36, 0.52))
        b.lathe("plaza-gold", zoo.ball(0.014, 3), (x - 0.072 * side, front - 0.036, 0.3), segments=5)
        # The figures: a head and a body, one with a dress.
        colour = "red" if side < 0 else "bath-door"
        flat(b, "stall-white", disc(x, 0.71, 0.085, 14), front - 0.02, 0.02)
        flat(b, colour, disc(x, 0.758, 0.02, 8), front - 0.03, 0.012)
        body = [(x - 0.018, 0.735), (x - 0.045, 0.655), (x + 0.045, 0.655), (x + 0.018, 0.735)] if side < 0 else [(x - 0.028, 0.735), (x - 0.028, 0.655), (x + 0.028, 0.655), (x + 0.028, 0.735)]
        flat(b, colour, body, front - 0.03, 0.012)
        b.box("glass", tuple(sorted((side * 0.4, side * 0.412))), (-0.09, 0.09), (0.56, 0.7))
        b.box("stall-white", tuple(sorted((side * 0.4, side * 0.408))), (-0.11, 0.11), (0.54, 0.72))
    # A lamp between the doors and a small fan on the roof.
    b.lathe("caution", zoo.ball(0.026, 4), (0, front - 0.03, 0.62), segments=8)
    b.lathe("metal-light", [(0.05, 1.0), (0.05, 1.11), (0.075, 1.12), (0.02, 1.16), (0, 1.16)], (0.12, 0.05, 0), segments=8)
    return {"front": "doors", "doors": 2, "doorHeight": 0.51}


def build_board_closed(b):
    # Hangs over a counter or a door that is closed: a plank with a no-entry sign.
    b.box("wood", (-0.2, 0.2), (-0.02, 0.0), (-0.065, 0.065))
    b.box("cut-wood", (-0.185, 0.185), (-0.026, -0.018), (-0.05, 0.05))
    flat(b, "red", disc(0, 0, 0.085, 14), -0.04, 0.02)
    flat(b, "stall-white", rect(-0.055, 0.055, -0.017, 0.017), -0.047, 0.01)
    return {"hangs": "about its middle"}


# -------------------------------------------------------------------------------------------------------- plants

def build_plant_water(b):
    # The water works: a tank with a wave round it and a drop on top, and a pump with a red wheel.
    rounded(b, "rock-light", (-0.42, 0.42), (-0.36, 0.36), (0, 0.08), 0.06)
    at = (-0.12, 0.04, 0)
    for i in range(6):
        a = math.radians(60 * i + 30)
        x, y = at[0] + 0.22 * math.cos(a), at[1] + 0.22 * math.sin(a)
        b.box("steel", (x - 0.018, x + 0.018), (y - 0.018, y + 0.018), (0.08, 0.2))
    b.lathe("tank", [(0, 0.16), (0.2, 0.16), (0.25, 0.2), (0.25, 0.68), (0.2, 0.76), (0.06, 0.8), (0, 0.8)], at, segments=18)
    b.lathe("stall-white", [(0.25, 0.4), (0.258, 0.405), (0.258, 0.475), (0.25, 0.48)], at, segments=18)
    b.lathe("metal-light", [(0.25, 0.655), (0.262, 0.66), (0.262, 0.685), (0.25, 0.69)], at, segments=18)
    b.lathe("metal-light", [(0.25, 0.205), (0.262, 0.21), (0.262, 0.235), (0.25, 0.24)], at, segments=18)
    b.lathe("water", [(0, 0), (0.05, 0.015), (0.075, 0.06), (0.06, 0.11), (0.025, 0.17), (0, 0.21)], (at[0], at[1], 0.79), segments=12)
    for i in range(6):  # a ladder at the side
        b.box("metal-light", (at[0] - 0.05, at[0] + 0.05), (at[1] - 0.275, at[1] - 0.265), (0.24 + 0.075 * i, 0.25 + 0.075 * i))
    for x in (-0.055, 0.045):
        b.box("metal-light", (at[0] + x, at[0] + x + 0.01), (at[1] - 0.28, at[1] - 0.262), (0.1, 0.7))
    # The pump and its pipes.
    rounded(b, "steel", (0.2, 0.38), (-0.12, 0.16), (0.08, 0.3), 0.03, 0.02)
    b.lathe("tank", [(0.035, 0), (0.035, 0.2)], (0.29, 0.02, 0.28), segments=8)
    b.lathe("tank", zoo.ball(0.05, 4), (0.29, 0.02, 0.48), segments=8)
    b.lathe("tank", [(0.033, 0), (0.033, 0.2)], (0.29, 0.02, 0.48), segments=8, tilt=(90, 180))
    b.lathe("metal-light", [(0.05, 0), (0.05, 0.03), (0, 0.03)], (0.12, 0.02, 0.48), segments=8, tilt=(90, 0))
    for points in ([(0.29 + (x - 0.29), z) for x, z in disc(0.29, 0.21, 0.062, 10)],):
        flat(b, "red", points, -0.155, 0.02)
    flat(b, "caution", disc(0.29, 0.21, 0.02, 8), -0.17, 0.02)
    b.box("steel", (0.28, 0.3), (-0.14, -0.11), (0.2, 0.22))
    return {"front": "wheel", "lamp": [0.29, 0.34, 0.06]}


def build_plant_climate(b):
    # The climate works: a rounded cabinet with a snowflake, a large fan on top and a duct down one side.
    rounded(b, "rock-light", (-0.42, 0.42), (-0.38, 0.38), (0, 0.08), 0.06)
    rounded(b, "metal-light", (-0.34, 0.3), (-0.29, 0.29), (0.08, 0.6), 0.07, 0.03)
    front = -0.29
    b.box("bath-roof", (-0.29, 0.05), (front - 0.012, front + 0.02), (0.13, 0.53))
    for k in range(5):
        b.prism("metal-light", [(front - 0.03, 0.165 + 0.074 * k), (front - 0.005, 0.2 + 0.074 * k), (front - 0.005, 0.18 + 0.074 * k), (front - 0.03, 0.15 + 0.074 * k)], (-0.27, 0.03))
    flat(b, "stall-white", disc(0.175, 0.36, 0.085, 14), front - 0.015, 0.02)
    for turn in (0, 60, 120):
        flat(b, "stall-blue", turned(rect(0.165, 0.185, 0.292, 0.428), turn, 0.175, 0.36), front - 0.024, 0.01)
        for end in (0, 180):
            for side in (-1, 1):
                flat(b, "stall-blue", turned(turned(rect(0.168, 0.182, 0.405, 0.435), side * 42, 0.175, 0.402), turn + end, 0.175, 0.36), front - 0.024, 0.01)
    # The fan in its ring.
    c = (-0.02, 0, 0)
    b.lathe("bath-roof", [(0.24, 0.59), (0.25, 0.7), (0.225, 0.7), (0.21, 0.62), (0.21, 0.6)], c, segments=18)
    b.lathe("stall-dark", [(0.215, 0.615), (0, 0.615)], c, segments=18)
    for i in range(5):
        a = math.radians(72 * i)
        ca, sa = math.cos(a), math.sin(a)
        piece = bmesh.new()
        spot = lambda r, w, z: piece.verts.new((c[0] + r * ca - w * sa, c[1] + r * sa + w * ca, z))
        piece.faces.new((spot(0.03, -0.03, 0.64), spot(0.195, -0.055, 0.635), spot(0.195, 0.05, 0.69), spot(0.03, 0.03, 0.67)))
        piece.faces.new((spot(0.03, 0.03, 0.665), spot(0.195, 0.05, 0.685), spot(0.195, -0.055, 0.63), spot(0.03, -0.03, 0.635)))
        add(b, "stall-white", piece, smooth=False)
    b.lathe("steel", [(0, 0.62), (0.045, 0.62), (0.045, 0.69), (0.02, 0.71), (0, 0.71)], c, segments=10)
    # The duct.
    b.lathe("steel", [(0.06, 0.06), (0.06, 0.42)], (0.355, 0.12, 0), segments=10)
    b.lathe("steel", zoo.ball(0.064, 4), (0.355, 0.12, 0.42), segments=10)
    b.lathe("steel", [(0.06, 0), (0.06, 0.08)], (0.355, 0.12, 0.42), segments=10, tilt=(90, 180))
    for z in (0.14, 0.3):
        b.lathe("metal-light", [(0.06, z), (0.07, z), (0.07, z + 0.025), (0.06, z + 0.025)], (0.355, 0.12, 0), segments=10)
    return {"front": "snowflake", "lamp": [0.22, 0.64, 0.2]}


# ----------------------------------------------------------------------------------------- repairs and litter

def build_sign_repair(b):
    # A folding caution sign with a spanner on both faces, and a striped cone beside it.
    for face in (-1, 1):
        lean = 14 * face
        start = len(b.bm.verts)
        y = face * 0.075
        flat(b, "caution-dark", outline((-0.12, 0.12), (0.0, 0.34), 0.025, 2), -0.008, 0.016)
        near = -0.014 if face < 0 else 0.004
        flat(b, "caution", outline((-0.103, 0.103), (0.045, 0.323), 0.018, 2), near, 0.01)
        for points in spanner(0, 0.185, 0.15):
            flat(b, "caution-dark", points, near - 0.006 if face < 0 else near + 0.008, 0.01)
        b.bm.verts.ensure_lookup_table()
        matrix = Matrix.Translation((-0.09, y, 0)) @ Matrix.Rotation(math.radians(lean), 4, "X")
        bmesh.ops.transform(b.bm, matrix=matrix, verts=b.bm.verts[start:])
    b.lathe("caution-dark", [(0, 0), (0.075, 0), (0.075, 0.018), (0, 0.018)], (0.16, -0.02, 0), segments=4)
    b.lathe("stall-orange", [(0.055, 0.015), (0.012, 0.2), (0, 0.2)], (0.16, -0.02, 0), segments=10)
    b.lathe("stall-white", [(0.044, 0.07), (0.049, 0.07), (0.037, 0.115), (0.032, 0.115)], (0.16, -0.02, 0), segments=10)
    return {"faces": 2, "cones": 1}


def marker(field):
    def make(b):
        # Floats over the broken thing: a round badge with a spanner on both faces.
        b.prism("stall-white", disc(0, 0.2, 0.2, 20), (-0.025, 0.025), "y")
        b.prism(field, disc(0, 0.2, 0.17, 20), (-0.034, 0.034), "y")
        for face in (-1, 1):
            for points in spanner(0, 0.2, 0.19):
                flat(b, "stall-white", points, -0.046 if face < 0 else 0.03, 0.016)
        return {"faces": 2, "floats": True}
    return make


def ribbon(b, mat, places, half, thick=0.008):
    """A flat strip through ``places`` [(x, y, z), ...], ``half`` wide to each side at each."""
    piece = bmesh.new()
    rows = []
    for k, place in enumerate(places):
        p, before, after = Vector(place), Vector(places[max(0, k - 1)]), Vector(places[min(len(places) - 1, k + 1)])
        way = (after - before).normalized()
        side = way.cross(Vector((0, 0, 1)))
        side = side.normalized() * half[k]
        up = side.cross(way).normalized() * thick
        rows.append([piece.verts.new(v) for v in (p - side, p + side, p + side + up, p - side + up)])
    piece.faces.new(rows[0])
    for a, c in zip(rows, rows[1:]):
        for i in range(4):
            j = (i + 1) % 4
            piece.faces.new((a[i], a[j], c[j], c[i]))
    piece.faces.new(rows[-1][::-1])
    bmesh.ops.recalc_face_normals(piece, faces=piece.faces)
    add(b, mat, piece)


def paper_ball(b, x, y, r, seed):
    b.lathe("stall-white", zoo.ball(r, 4), (x, y, r * 0.8), segments=7, lump=lambda a, z: 1 + 0.16 * math.sin(3 * a + seed) + 0.1 * math.sin(5 * a + 9 * z / r))


def build_litter_peel(b):
    # A banana peel and a paper ball.
    b.lathe("caution", [(0, 0.02), (0.018, 0.02), (0.016, 0.05), (0.007, 0.075), (0, 0.075)], (-0.03, 0, 0), segments=6)
    b.lathe("patty", [(0.008, 0.07), (0.008, 0.085), (0, 0.085)], (-0.03, 0, 0), segments=5)
    for turn in (20, 110, 200, 290):
        a = math.radians(turn)
        spot = lambda r, z: (-0.03 + r * math.cos(a), r * math.sin(a), z)
        ribbon(b, "caution", [spot(0.012, 0.05), spot(0.045, 0.055), spot(0.085, 0.02), spot(0.115, 0.004)], (0.014, 0.022, 0.02, 0.006))
    paper_ball(b, 0.11, -0.05, 0.036, 1.1)
    return {"things": 2}


def build_litter_cup(b):
    # A cup on its side with its straw, and a napkin.
    b.lathe("red", [(0, 0), (0.03, 0), (0.042, 0.1), (0, 0.095)], (-0.06, 0, 0.04), segments=10, tilt=(86, 25))
    b.lathe("stall-white", [(0.034, 0.035), (0.036, 0.035), (0.0405, 0.07), (0.039, 0.07)], (-0.06, 0, 0.0405), segments=10, tilt=(86, 25))
    b.lathe("stall-white", [(0.007, 0), (0.007, 0.13), (0, 0.13)], (0.03, 0.03, 0.045), segments=5, tilt=(97, 32))
    ribbon(b, "stall-white", [(-0.05, -0.09, 0.004), (0.0, -0.085, 0.022), (0.05, -0.075, 0.004)], (0.04, 0.036, 0.034), 0.004)
    return {"things": 3}


def build_litter_can(b):
    # A dented can and a crisp packet.
    b.lathe("tank", [(0, 0), (0.028, 0), (0.033, 0.01), (0.024, 0.045), (0.033, 0.085), (0.026, 0.095), (0, 0.095)], (-0.07, -0.01, 0.031), segments=9, tilt=(88, 60))
    b.lathe("metal-light", [(0.026, 0.094), (0.02, 0.098), (0, 0.098)], (-0.07, -0.01, 0.031), segments=9, tilt=(88, 60))
    ribbon(b, "purple", [(0.02, -0.06, 0.004), (0.045, -0.04, 0.03), (0.085, -0.005, 0.034), (0.115, 0.02, 0.005)], (0.04, 0.05, 0.048, 0.04), 0.012)
    ribbon(b, "caution", [(0.048, -0.037, 0.043), (0.082, -0.008, 0.047)], (0.026, 0.026), 0.004)
    return {"things": 2}


# ------------------------------------------------------------------------------------ what stands in a habitat

def shelter(wide, deep, wall, top):
    def make(b):
        # Four posts under a thatched roof, closed at the back, with straw on the floor.
        x, y = wide / 2 - 0.05, deep / 2 - 0.05
        rounded(b, "thatch", (-x + 0.02, x - 0.02), (-y - 0.02, y), (0, 0.02), 0.05)
        for side in (-1, 1):
            for end in (-y, y):
                b.lathe("wood", [(0, 0), (0.035, 0), (0.028, wall + 0.03), (0, wall + 0.03)], (side * x, end, 0), segments=8)
            b.box("wood-dark", tuple(sorted((side * (x - 0.02), side * (x + 0.02)))), (-y, y), (wall - 0.04, wall))
        planks = 6
        for i in range(planks):  # the back wall, planks of two heights
            x0 = -x + 2 * x * i / planks
            b.box("wood" if i % 2 else "trunk", (x0 + 0.004, x0 + 2 * x / planks - 0.004), (y - 0.02, y + 0.012), (0.02, wall - (0.02 if i % 2 else 0)))
        b.box("wood-dark", (-x, x), (-y - 0.02, -y + 0.02), (wall - 0.04, wall))
        # The thatch: two thick slopes in two courses and a bound ridge.
        eave, rise = deep / 2 + 0.03, top - wall
        for side in (-1, 1):
            for near, far, mat, lift in ((1.0, 0.45, "thatch", 0.0), (0.55, 0.0, "thatch-dark", 0.022)):
                slope = [(side * eave * near, wall - 0.03 + rise * (1 - near) + lift), (side * eave * far, wall - 0.03 + rise * (1 - far) + lift),
                         (side * eave * far, wall + 0.035 + rise * (1 - far) + lift), (side * (eave * near + 0.012), wall + 0.02 + rise * (1 - near) + lift)]
                b.prism(mat, slope if side < 0 else slope[::-1], (-wide / 2, wide / 2))
        b.prism("cut-wood", [(-0.05, top + 0.01), (0.05, top + 0.01), (0.03, top + 0.065), (-0.03, top + 0.065)], (-wide / 2 - 0.01, wide / 2 + 0.01))
        for px in (-0.6, 0, 0.6):
            b.box("wood-dark", (px * wide / 2 - 0.012, px * wide / 2 + 0.012), (-0.058, 0.058), (top - 0.005, top + 0.07))
        return {"open": "front", "wall": wall}
    return make


def log(b, x, y, z, radius, length, turn=0.0, mat="trunk"):
    c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    start = (x - c * length / 2, y - s * length / 2, z)
    b.lathe(mat, [(radius * 0.94, 0), (radius, 0.02), (radius * 0.97, length / 2), (radius, length - 0.02), (radius * 0.94, length)], start, segments=9, tilt=(90, turn))
    b.lathe("cut-wood", [(0, 0), (radius * 0.94, 0), (radius * 0.94, length), (0, length)], start, segments=9, tilt=(90, turn))
    b.lathe("wood", [(0, -0.003), (radius * 0.45, -0.003), (radius * 0.45, length + 0.003), (0, length + 0.003)], start, segments=9, tilt=(90, turn))


def build_play_logs(b):
    # Logs to climb and rub against.
    log(b, 0.0, -0.13, 0.075, 0.075, 0.7, 4)
    log(b, 0.02, 0.05, 0.08, 0.08, 0.74, -3, "wood")
    log(b, -0.02, 0.22, 0.07, 0.07, 0.6, 2)
    log(b, 0.0, -0.03, 0.2, 0.07, 0.62, 8, "wood")
    b.lathe("trunk", [(0.028, 0), (0.024, 0.12), (0, 0.13)], (0.2, 0.03, 0.12), segments=6, tilt=(35, 60))
    return {"logs": 4}


def build_play_boulder(b):
    # A smooth boulder to climb, with a ball lying against it.
    b.lathe("rock", [(0, 0), (0.27, 0), (0.33, 0.08), (0.32, 0.2), (0.24, 0.32), (0.1, 0.38), (0, 0.385)], (-0.05, 0.05, 0), segments=11, lump=lambda a, z: 1 + 0.07 * math.sin(2 * a + 0.6) + 0.05 * math.sin(3 * a + 7 * z), scale=(1.05, 0.9, 1))
    b.lathe("rock-light", [(0, 0), (0.1, 0), (0.13, 0.05), (0.09, 0.11), (0, 0.125)], (-0.34, -0.14, 0), segments=8, lump=lambda a, z: 1 + 0.08 * math.sin(3 * a + 1))
    b.lathe("red", zoo.ball(0.1, 8), (0.28, -0.2, 0.1), segments=12, tilt=(35, 40))
    b.lathe("stall-white", [(0.0985, -0.02), (0.102, -0.02), (0.102, 0.02), (0.0985, 0.02)], (0.28, -0.2, 0.1), segments=12, tilt=(35, 40))
    return {"ball": True}


def trough(level, mat):
    def make(b):
        # A hollow log on two feet with water in it.
        for x in (-0.17, 0.17):
            b.box("wood-dark", (x - 0.025, x + 0.025), (-0.1, 0.1), (0, 0.05))
        section = [(-0.115, 0.14), (-0.11, 0.075), (-0.06, 0.03), (0.06, 0.03), (0.11, 0.075), (0.115, 0.14), (0.085, 0.14), (0.08, 0.085), (-0.08, 0.085), (-0.085, 0.14)]
        b.prism("wood", section, (-0.27, 0.27))
        for x in (-0.27, 0.245):
            b.prism("cut-wood", [(-0.105, 0.13), (-0.1, 0.075), (-0.055, 0.035), (0.055, 0.035), (0.1, 0.075), (0.105, 0.13)], (x, x + 0.025))
        b.box(mat, (-0.245, 0.245), (-0.083, 0.083), (0.086, level))
        return {"water": level}
    return make


def build_bench_family(b):
    # The park bench at the size of Zoo's people: a low seat, a rounded back and cast feet.
    half = 0.35
    for y in (-0.125, -0.055, 0.015):
        rounded(b, "wood", (-half, half), (y, y + 0.058), (0.115, 0.14), 0.012, steps=1)
    for z, y in ((0.175, 0.085), (0.24, 0.1)):
        b.box("wood", (-half, half), (y, y + 0.022), (z, z + 0.05))
    for x in (-0.28, 0.28):
        b.box("iron", (x - 0.018, x + 0.018), (-0.12, 0.09), (0.095, 0.115))
        b.box("iron", (x - 0.018, x + 0.018), (-0.115, -0.085), (0, 0.1))
        b.box("iron", (x - 0.018, x + 0.018), (0.09, 0.125), (0, 0.29))
        b.box("iron", (x - 0.018, x + 0.018), (-0.12, 0.1), (0.205, 0.22))
        b.box("iron", (x - 0.018, x + 0.018), (-0.12, -0.1), (0.14, 0.205))
    return {"seatHeight": 0.14, "seats": 2}


BUILDERS = {
    ("gate", "entrance"): build_gate_entrance, ("booth", "ticket"): build_booth_ticket, ("depot", "care"): build_depot_care, ("crate", "feed"): build_crate_feed,
    ("stall", "food"): build_stall_food, ("stall", "drink"): build_stall_drink, ("toilets", "park"): build_toilets_park, ("board", "closed"): build_board_closed,
    ("plant", "water"): build_plant_water, ("plant", "climate"): build_plant_climate,
    ("sign", "repair"): build_sign_repair, ("marker", "waiting"): marker("red"), ("marker", "assigned"): marker("stall-orange"),
    ("litter", "peel"): build_litter_peel, ("litter", "cup"): build_litter_cup, ("litter", "can"): build_litter_can,
    ("shelter", "basic"): shelter(0.86, 0.66, 0.5, 0.78), ("shelter", "large"): shelter(0.99, 0.94, 0.66, 1.06),
    ("play", "logs"): build_play_logs, ("play", "boulder"): build_play_boulder,
    ("trough", "full"): trough(0.125, "water"), ("trough", "low"): trough(0.095, "murky"),
    ("bench", "family"): build_bench_family,
}


def bind(source):
    global zoo
    zoo = source
    zoo.MATERIALS.update(MATERIALS)


def build(kind, variant, collection, location=(0, 0, 0)):
    """Build one piece under an empty root ``zoo.<kind>.<variant>`` at ``location`` (glTF axes)."""
    root = bpy.data.objects.new(f"zoo.{kind}.{variant}", None)
    root.empty_display_size = 0.2
    collection.objects.link(root)
    b = zoo.Builder(f"zoo.{kind}.{variant}.mesh")
    info = BUILDERS[(kind, variant)](b)
    if kind == "board":  # it hangs about its middle, below y = 0 too, which finish() would press to the ground
        bmesh.ops.translate(b.bm, verts=b.bm.verts, vec=(0, 0, 0.09))
        info["hangs"] = 0.09
    b.finish(collection, root)
    x, y, z = location
    root.location = Vector((x, -z, y))
    return root, info


def generate(output_path, arguments, inputs):
    if not isinstance(arguments, dict) or set(arguments) != {"schemaVersion", "kind", "variant"} or arguments["schemaVersion"] != 1:
        raise ValueError("zoo buildings arguments must be exactly {schemaVersion: 1, kind, variant}")
    kind, variant = arguments["kind"], arguments["variant"]
    if (kind, variant) not in BUILDERS:
        raise ValueError(f"zoo building must be one of {', '.join(f'{k}/{v}' for k, v in BUILDERS)}")
    bind(SimpleNamespace(**inputs.load_source("zoo")))
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    root, info = build(kind, variant, bpy.context.scene.collection)
    objects = [root] + list(root.children_recursive)
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
    bpy.context.view_layer.update()
    bpy.ops.export_scene.gltf(
        filepath=output_path, export_format="GLB", use_selection=True,
        export_yup=True, export_texcoords=False, export_normals=True, export_tangents=False,
        export_vertex_color="NONE", export_animations=False, export_skins=False, export_morph=False,
        export_cameras=False, export_lights=False, export_extras=False)
    return {"recipe": "zoo-buildings-v1", "kind": kind, "variant": variant, "unit": "meter", "axes": "right-handed-y-up",
            "origin": "footprint-ground-center", "facing": "+Z", "piece": info}
