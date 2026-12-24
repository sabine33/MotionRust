#!/usr/bin/env python3
"""Generate the MotionScript project for the Orbital showcase film.

A fully procedural space flyby: 160 twinkling stars, three mapped orbits, a
ringed gas giant with cut-to-disc atmospheric bands, a comet and a camera
push — all vector shapes and expressions in a single YAML project.
Run: python3 examples/showcase/orbital/generate.py
"""
from __future__ import annotations

import math
import random
from pathlib import Path

import yaml

HERE = Path(__file__).resolve().parent
W, H = 1280, 720
DUR = 8.0


def anim(prop, expr):
    return {"property": prop, "start": "0s", "duration": "999s", "expression": expr}


def key(prop, frames):
    return {"property": prop, "start": "0s", "duration": f"{DUR}s", "keyframes": [
        {"time": f"{t}s", "value": v} for t, v in frames
    ]}


def lens_band(R, y1, y2):
    """Path for the slice of a circle (centre 0,0 radius R) between y1 and y2."""
    w1 = math.sqrt(max(R * R - y1 * y1, 0))
    w2 = math.sqrt(max(R * R - y2 * y2, 0))
    return (f"M {-w1:.2f} {y1:.2f} A {R} {R} 0 0 1 {w1:.2f} {y1:.2f} "
            f"L {w2:.2f} {y2:.2f} A {R} {R} 0 0 0 {-w2:.2f} {y2:.2f} Z")


def half_ellipse(a, b, front=True):
    """Bottom (front=True) or top half of an ellipse centred on the origin."""
    s = 1 if front else -1
    k = 0.5522847498
    return (f"M {-a} 0 C {-a} {s * k * b:.2f}, {-k * a:.2f} {s * b}, 0 {s * b} "
            f"C {k * a:.2f} {s * b}, {a} {s * k * b:.2f}, {a} 0")


def orbit_xy(a, b, theta_expr, phi_expr, cx, cy, ybob=""):
    """World-space x/y expressions for a point on a rotated ellipse."""
    xe = f"{cx} + {a}*cos(rad({theta_expr}))*cos({phi_expr}) - {b}*sin(rad({theta_expr}))*sin({phi_expr})"
    ye = f"{cy}{ybob} + {a}*cos(rad({theta_expr}))*sin({phi_expr}) + {b}*sin(rad({theta_expr}))*cos({phi_expr})"
    return xe, ye


def build():
    rng = random.Random(20261224)
    SUN = (236.0, 188.0)
    GX, GY, GR = 906.0, 326.0, 166.0

    assets = {
        "mono": {"type": "font", "src": "../assets/fonts/SpaceMono-Regular.ttf", "preload": True},
        "mono_bold": {"type": "font", "src": "../assets/fonts/SpaceMono-Bold.ttf", "preload": True},
        "grotesk": {"type": "font", "src": "../assets/fonts/SpaceGrotesk-Medium.ttf", "preload": True},
        "display": {"type": "font", "src": "../assets/fonts/Unbounded-ExtraBold.ttf", "preload": True},
        "audio": {"type": "audio", "src": "assets/orbital.wav", "preload": False,
                  "metadata": {"role": "music", "fade_in": "0.05", "fade_out": "0.6", "gain_db": "0"}},
    }

    # ---------------------------------------------------------------- base
    base = [
        {
            "id": "bg",
            "type": "rect",
            "position": [0, 0],
            "size": [W, H],
            "style": {
                "gradient": {
                    "type": "linear", "from": [0, 0], "to": [W, H],
                    "stops": [
                        {"offset": 0.0, "color": "#02040d"},
                        {"offset": 0.42, "color": "#070b22"},
                        {"offset": 0.78, "color": "#0c1034"},
                        {"offset": 1.0, "color": "#040618"},
                    ],
                }
            },
        },
    ]

    # ------------------------------------------------------------- nebulae
    atmo = []
    for oid, cx, cy, size, color, a1, a2, anims in [
        ("nebula_violet", 540, 120, 980, "#5a3cff", "cc", "52", [
            anim("x", "560 + 30*sin(time*0.35)"), anim("y", "130 + 18*cos(time*0.42)"),
            anim("opacity", "0.70 * clamp(time/1.3, 0, 1)")]),
        ("nebula_teal", 1120, 420, 860, "#0fb6d8", "b8", "4a", [
            anim("x", "1110 + 26*sin(time*0.31 + 1.2)"), anim("y", "420 + 22*cos(time*0.38)"),
            anim("opacity", "0.52 * clamp((time-0.1)/1.4, 0, 1)")]),
        ("nebula_rose", 300, 620, 760, "#c02a8a", "a0", "3d", [
            anim("x", "300 + 24*sin(time*0.28 + 2.4)"), anim("y", "610 + 16*cos(time*0.4)"),
            anim("opacity", "0.42 * clamp((time-0.2)/1.5, 0, 1)")]),
    ]:
        atmo.append({
            "id": oid, "type": "ellipse", "anchor": "center", "position": [cx, cy],
            "size": [size, size], "blend_mode": "screen",
            "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "50%", "stops": [
                {"offset": 0.0, "color": color + a1},
                {"offset": 0.40, "color": color + a2},
                {"offset": 0.75, "color": color + "14"},
                {"offset": 1.0, "color": color + "00"},
            ]}},
            "animations": anims,
        })

    # ------------------------------------------------------------- starfield
    far_stars, mid_stars, bright_stars = [], [], []
    for i in range(132):
        x, y = rng.uniform(0, W), rng.uniform(0, H)
        r = rng.choice([0.9, 1.0, 1.2, 1.5, 1.8])
        col = rng.choice(["#ffffff", "#cfe4ff", "#ffe9d2", "#b9c9ff", "#ffd9e8"])
        baseop = rng.uniform(0.35, 0.9)
        tw_speed = rng.uniform(0.8, 2.4)
        tw_phase = rng.uniform(0, 6.283)
        obj = {
            "id": f"star_{i:03d}", "type": "circle", "anchor": "center",
            "position": [round(x, 1), round(y, 1)], "size": [r * 2, r * 2],
            "style": {"fill": col},
            "animations": [
                anim("opacity", f"{baseop:.2f} * (0.72 + 0.28*sin(time*{tw_speed:.2f} + {tw_phase:.2f})) * clamp(time/0.8, 0, 1)"),
            ],
        }
        if i < 86:
            obj["animations"].append(anim("x", f"{x:.1f} - {rng.uniform(2, 9):.1f}*clamp(time/8,0,1)"))
            obj["animations"].append(anim("y", f"{y:.1f} + {rng.uniform(1, 5):.1f}*clamp(time/8,0,1)"))
            far_stars.append(obj)
        else:
            obj["animations"].append(anim("x", f"{x:.1f} - {rng.uniform(10, 22):.1f}*clamp(time/8,0,1)"))
            obj["animations"].append(anim("y", f"{y:.1f} + {rng.uniform(3, 9):.1f}*clamp(time/8,0,1)"))
            mid_stars.append(obj)

    for i in range(9):
        x, y = rng.uniform(80, 1200), rng.uniform(50, 520)
        r = rng.choice([2.2, 2.6, 3.0, 3.6])
        tw = rng.uniform(1.2, 2.2)
        ph = rng.uniform(0, 6.283)
        bright_stars.append({
            "id": f"flare_{i}", "type": "group", "position": [round(x, 1), round(y, 1)], "size": [0, 0],
            "opacity": 0.85,
            "children": [
                {"id": f"flare_{i}_halo", "type": "circle", "anchor": "center", "position": [0, 0], "size": [r * 7, r * 7],
                 "blend_mode": "screen",
                 "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "50%", "stops": [
                     {"offset": 0.0, "color": "#ffffff80"}, {"offset": 0.35, "color": "#9cc8ff33"},
                     {"offset": 1.0, "color": "#9cc8ff00"}]}}},
                {"id": f"flare_{i}_h", "type": "rect", "position": [-r * 5, -0.6], "size": [r * 10, 1.2],
                 "style": {"gradient": {"type": "linear", "from": [0, 0], "to": [r * 10, 0], "stops": [
                     {"offset": 0.0, "color": "#ffffff00"}, {"offset": 0.5, "color": "#ffffffe6"},
                     {"offset": 1.0, "color": "#ffffff00"}]}}},
                {"id": f"flare_{i}_v", "type": "rect", "position": [-0.6, -r * 5], "size": [1.2, r * 10],
                 "style": {"gradient": {"type": "linear", "from": [0, 0], "to": [0, r * 10], "stops": [
                     {"offset": 0.0, "color": "#ffffff00"}, {"offset": 0.5, "color": "#ffffffe6"},
                     {"offset": 1.0, "color": "#ffffff00"}]}}},
                {"id": f"flare_{i}_core", "type": "circle", "anchor": "center", "position": [0, 0], "size": [r * 2, r * 2],
                 "style": {"fill": "#ffffff"}},
            ],
            "animations": [
                anim("x", f"{x:.1f} - {rng.uniform(10, 20):.1f}*clamp(time/8,0,1)"),
                anim("opacity", f"(0.55 + 0.35*sin(time*{tw:.2f} + {ph:.2f})) * clamp((time-0.2)/0.9, 0, 1)"),
                anim("scale", f"0.8 + 0.25*sin(time*{tw * 0.8:.2f} + {ph:.2f})"),
            ],
        })

    # --------------------------------------------------------------- orbits
    # Three heliocentric orbits around the distant sun, drawn as faint
    # ellipses behind everything else.
    orbit_back = []
    for i, (a, b, rot, col, w, alpha) in enumerate([
        (720, 410, -14, "#7dd3fc", 1.4, "59"),
        (1060, 600, -14, "#a78bfa", 1.3, "40"),
        (1390, 800, -14, "#67e8f9", 1.2, "2e"),
    ]):
        orbit_back.append({
            "id": f"orbit_{i}", "type": "ellipse", "anchor": "center", "position": [SUN[0], SUN[1]],
            "size": [a * 2, b * 2], "rotation": rot, "opacity": 1.0,
            "style": {"dash": [3, 10], "strokes": [
                {"color": col + alpha, "width": w},
            ]},
            "animations": [
                anim("opacity", "clamp((time - 0.2 - 0.15*%d) / 1.2, 0, 1) * 0.85" % i),
            ],
        })

    # ------------------------------------------------------------------ sun
    sun = []
    for oid, size, stops, op in [
        ("sun_glow_outer", 780, [(0.0, "#ffb35cea"), (0.22, "#ff7a403d"), (0.55, "#ff4f6b14"), (1.0, "#ff4f6b00")], 0.80),
        ("sun_glow_inner", 360, [(0.0, "#fff3d6ff"), (0.20, "#ffd187b8"), (0.50, "#ff9a5a4a"), (1.0, "#ff7a4000")], 0.95),
    ]:
        sun.append({
            "id": oid, "type": "ellipse", "anchor": "center", "position": [SUN[0], SUN[1]],
            "size": [size, size], "blend_mode": "screen",
            "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "50%", "stops": [
                {"offset": off, "color": col} for off, col in stops
            ]}},
            "animations": [
                anim("scalex", "1") if False else anim("scale", f"{op * 0.9:.2f} + 0.035*sin(time*1.3) + 0.05*clamp(time/2,0,1)"),
                anim("opacity", f"clamp(time/0.9, 0, 1) * {op:.2f}"),
            ],
        })
    # horizontal flare
    sun.append({
        "id": "sun_flare_h", "type": "ellipse", "anchor": "center", "position": [SUN[0], SUN[1]],
        "size": [560, 12], "blend_mode": "screen", "opacity": 0.0,
        "style": {"gradient": {"type": "linear", "from": [0, 0], "to": [560, 6], "stops": [
            {"offset": 0.0, "color": "#ffe8c400"}, {"offset": 0.32, "color": "#ffc78a66"},
            {"offset": 0.5, "color": "#fff1d9cc"}, {"offset": 0.68, "color": "#ffc78a66"},
            {"offset": 1.0, "color": "#ffe8c400"}]}},
        "animations": [anim("opacity", "0.42 * clamp((time-0.4)/1.0, 0, 1) * (0.8 + 0.2*sin(time*2.1))")],
        "rotation": 0,
    })
    sun.append({
        "id": "sun_core", "type": "circle", "anchor": "center", "position": [SUN[0], SUN[1]],
        "size": [148, 148], "blend_mode": "screen",
        "style": {"gradient": {"type": "radial", "center": ["42%", "40%"], "radius": "66%", "stops": [
            {"offset": 0.0, "color": "#ffffff"}, {"offset": 0.42, "color": "#ffefc2"},
            {"offset": 0.72, "color": "#ffb860"}, {"offset": 0.92, "color": "#ff7e4a"},
            {"offset": 1.0, "color": "#ff6a3d"}]}},
        "animations": [
            anim("scale", "0.7 + 0.3*ease_out(clamp(time/1.4,0,1)) + 0.025*sin(time*1.8)"),
            anim("opacity", "clamp(time/0.8, 0, 1)"),
        ],
    })

    sun.append({
        "id": "sun_white_hot", "type": "circle", "anchor": "center", "position": [SUN[0] - 6, SUN[1] - 8],
        "size": [96, 96], "blend_mode": "screen",
        "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "50%", "stops": [
            {"offset": 0.0, "color": "#ffffffff"}, {"offset": 0.42, "color": "#fff6dcf2"},
            {"offset": 0.72, "color": "#ffd48c66"}, {"offset": 1.0, "color": "#ffd48c00"}]}},
        "animations": [
            anim("scale", "0.72 + 0.28*ease_out(clamp(time/1.4,0,1)) + 0.03*sin(time*2.3)"),
            anim("opacity", "clamp(time/0.8, 0, 1)"),
        ],
    })

    # ------------------------------------------------------------ inner planet
    # A small ember planet drifting between the sun and the giant.
    ix0, iy0 = 596.0, 150.0
    inner_planet = {
        "id": "ember_planet", "type": "group", "position": [ix0, iy0], "size": [0, 0],
        "children": [
            {"id": "ember_glow", "type": "circle", "anchor": "center", "position": [0, 0], "size": [116, 116], "blend_mode": "screen",
             "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "50%", "stops": [
                 {"offset": 0.0, "color": "#ffb37a99"}, {"offset": 0.4, "color": "#ff6b5a3d"}, {"offset": 1.0, "color": "#ff6b5a00"}]}}},
            {"id": "ember_body", "type": "circle", "anchor": "center", "position": [0, 0], "size": [40, 40],
             "style": {"gradient": {"type": "radial", "center": ["34%", "30%"], "radius": "72%", "stops": [
                 {"offset": 0.0, "color": "#fff2da"}, {"offset": 0.22, "color": "#ffc07d"},
                 {"offset": 0.50, "color": "#ff7048"}, {"offset": 0.78, "color": "#8a2f6a"},
                 {"offset": 1.0, "color": "#1d0c3a"}]}}},
            {"id": "ember_shadow", "type": "circle", "anchor": "center", "position": [7, 7], "size": [40, 40],
             "style": {"gradient": {"type": "radial", "center": ["34%", "30%"], "radius": "82%", "stops": [
                 {"offset": 0.0, "color": "#12072600"}, {"offset": 0.48, "color": "#12072600"},
                 {"offset": 0.80, "color": "#1207265c"}, {"offset": 1.0, "color": "#0b041ae6"}]}}},
        ],
        "animations": [
            key("x", [(0, 640), (2.4, 588), (5.2, 528), (8, 500)]),
            key("y", [(0, 128), (2.4, 182), (5.2, 236), (8, 284)]),
            anim("opacity", "clamp((time - 0.5)/0.8, 0, 1)"),
        ],
    }

    # ----------------------------------------------------------- gas giant
    giant = []
    # back half of the ring system (full ellipses, hidden by the disc where
    # they pass "behind" the planet)
    ring_back = {
        "id": "ring_back", "type": "group", "position": [GX, GY], "size": [0, 0], "pivot": [0, 0], "rotation": -19,
        "animations": [anim("y", f"{GY} + 6*sin(time*0.7 + 0.8)")],
        "children": [
            {"id": "ring_outer", "type": "ellipse", "anchor": "center", "position": [0, 0], "size": [716, 186], "rotation": 0,
             "style": {"strokes": [
                 {"color": "rgba(148,180,255,0.28)", "width": 1.6},
             ]}},
            {"id": "ring_mid", "type": "ellipse", "anchor": "center", "position": [0, 0], "size": [664, 164],
             "style": {"strokes": [
                 {"color": "rgba(255,196,140,0.16)", "width": 14},
                 {"color": "rgba(255,224,186,0.62)", "width": 3.2},
                 {"color": "rgba(255,255,255,0.75)", "width": 1.1},
             ]}},
            {"id": "ring_inner", "type": "ellipse", "anchor": "center", "position": [0, 0], "size": [612, 140],
             "style": {"strokes": [
                 {"color": "rgba(120,170,255,0.20)", "width": 8},
                 {"color": "rgba(170,208,255,0.48)", "width": 1.4},
             ]}},
        ],
    }
    giant.append(ring_back)

    # orbit of the moon around the giant (behind the planet)
    giant.append({
        "id": "moon_orbit", "type": "ellipse", "anchor": "center", "position": [GX, GY],
        "size": [560, 196], "rotation": -18, "opacity": 0.55,
        "style": {"strokes": [{"color": "rgba(140,180,255,0.26)", "width": 1.2}]},
        "animations": [anim("y", f"{GY} + 6*sin(time*0.7 + 0.8)"), anim("opacity", "0.55 * clamp((time-0.7)/1.0,0,1)")],
    })

    # planet disc
    planet = {
        "id": "gas_giant", "type": "group", "position": [GX, GY], "size": [0, 0], "pivot": [0, 0],
        "animations": [
            anim("y", f"{GY} + 6*sin(time*0.7 + 0.8)"),
            anim("scale", "0.90 + 0.10*ease_out(clamp((time-0.1)/1.5,0,1))"),
            anim("rotation", "0 + 4*sin(time*0.35)"),
        ],
        "children": [
            {"id": "giant_glow", "type": "circle", "anchor": "center", "position": [0, 0], "size": [620, 620], "blend_mode": "screen",
             "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "50%", "stops": [
                 {"offset": 0.0, "color": "#3aa0ff00"}, {"offset": 0.44, "color": "#3aa0ff00"},
                 {"offset": 0.52, "color": "#5ab8ff40"}, {"offset": 0.60, "color": "#7fd4ff24"},
                 {"offset": 0.72, "color": "#5ab8ff0c"}, {"offset": 1.0, "color": "#5ab8ff00"}]}}},
            {"id": "giant_disc", "type": "circle", "anchor": "center", "position": [0, 0], "size": [GR * 2, GR * 2],
             "style": {"gradient": {"type": "radial", "center": ["33%", "28%"], "radius": "76%", "stops": [
                 {"offset": 0.0, "color": "#e6fbff"},
                 {"offset": 0.10, "color": "#9fe9ff"},
                 {"offset": 0.27, "color": "#55a7ff"},
                 {"offset": 0.46, "color": "#3a5fe0"},
                 {"offset": 0.66, "color": "#2b2d9c"},
                 {"offset": 0.84, "color": "#16144f"},
                 {"offset": 0.96, "color": "#0a0828"},
                 {"offset": 1.0, "color": "#05041a"}]}}},
            # atmospheric bands, cut exactly to the disc
            {"id": "band_a", "type": "path", "position": [0, 0], "size": [0, 0], "pivot": [0, 0], "rotation": 7,
             "path": lens_band(GR - 0.5, -0.68 * GR, -0.57 * GR),
             "style": {"fill": "rgba(196,242,255,0.24)"}},
            {"id": "band_b", "type": "path", "position": [0, 0], "size": [0, 0], "pivot": [0, 0], "rotation": 7,
             "path": lens_band(GR - 0.5, -0.47 * GR, -0.28 * GR),
             "style": {"fill": "rgba(100,200,255,0.22)"}},
            {"id": "band_c", "type": "path", "position": [0, 0], "size": [0, 0], "pivot": [0, 0], "rotation": 7,
             "path": lens_band(GR - 0.5, -0.10 * GR, 0.10 * GR),
             "style": {"fill": "rgba(255,196,150,0.16)"}},
            {"id": "band_d", "type": "path", "position": [0, 0], "size": [0, 0], "pivot": [0, 0], "rotation": 7,
             "path": lens_band(GR - 0.5, 0.27 * GR, 0.44 * GR),
             "style": {"fill": "rgba(8,10,64,0.34)"}},
            {"id": "band_e", "type": "path", "position": [0, 0], "size": [0, 0], "pivot": [0, 0], "rotation": 7,
             "path": lens_band(GR - 0.5, 0.57 * GR, 0.72 * GR),
             "style": {"fill": "rgba(70,88,220,0.25)"}},
            {"id": "band_f", "type": "path", "position": [0, 0], "size": [0, 0], "pivot": [0, 0], "rotation": 7,
             "path": lens_band(GR - 0.5, 0.775 * GR, 0.835 * GR),
             "style": {"fill": "rgba(10,8,40,0.40)"}},
            # storm eye
            {"id": "giant_storm", "type": "ellipse", "anchor": "center", "position": [-24, 38], "size": [78, 28], "rotation": 7,
             "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "40px", "stops": [
                 {"offset": 0.0, "color": "#ffd4a8a6"}, {"offset": 0.55, "color": "#ff8d7a70"},
                 {"offset": 1.0, "color": "#ff7a7000"}]}}},
            # terminator shadow on the lower right
            {"id": "giant_terminator", "type": "circle", "anchor": "center", "position": [0, 0], "size": [GR * 2, GR * 2],
             "style": {"gradient": {"type": "radial", "center": ["33%", "28%"], "radius": "88%", "stops": [
                 {"offset": 0.0, "color": "#03041c00"},
                 {"offset": 0.36, "color": "#03041c00"},
                 {"offset": 0.62, "color": "#03041c2e"},
                 {"offset": 0.82, "color": "#03041c99"},
                 {"offset": 0.95, "color": "#020313db"},
                 {"offset": 1.0, "color": "#020313f5"}]}}},
            # thin sunlit rim on the upper-left
            {"id": "giant_rim", "type": "circle", "anchor": "center", "position": [0, 0], "size": [GR * 2, GR * 2],
             "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "50%", "stops": [
                 {"offset": 0.0, "color": "#ffffff00"}, {"offset": 0.900, "color": "#ffffff00"},
                 {"offset": 0.945, "color": "#bfe9ff40"}, {"offset": 0.975, "color": "#d9f4ffa6"},
                 {"offset": 0.992, "color": "#9bdcff59"}, {"offset": 1.0, "color": "#9bdcff00"}]}}},
        ],
    }
    giant.append(planet)

    # front half of the rings — the near side crossing the face of the planet
    def ring_arc(oid, a, b, passes):
        return {
            "id": oid, "type": "path", "position": [GX, GY], "size": [0, 0], "pivot": [0, 0], "rotation": -19,
            "path": half_ellipse(a, b, front=True),
            "style": {"strokes": passes},
            "animations": [
                anim("y", f"{GY} + 6*sin(time*0.7 + 0.8)"),
                anim("scale", "0.90 + 0.10*ease_out(clamp((time-0.1)/1.5,0,1))"),
            ],
        }
    giant.append(ring_arc("ring_front_outer", 358, 93, [{"color": "rgba(148,180,255,0.42)", "width": 1.6}]))
    giant.append(ring_arc("ring_front_mid", 332, 82, [
        {"color": "rgba(255,196,140,0.16)", "width": 14},
        {"color": "rgba(255,224,186,0.70)", "width": 3.2},
        {"color": "rgba(255,255,255,0.82)", "width": 1.1},
    ]))
    giant.append(ring_arc("ring_front_inner", 306, 70, [
        {"color": "rgba(120,170,255,0.24)", "width": 8},
        {"color": "rgba(170,208,255,0.52)", "width": 1.4},
    ]))

    # ring sparkles: deterministic dust embedded in the near ring
    for i in range(20):
        t = math.radians(rng.uniform(18, 162))
        aa, bb = rng.choice([(332, 82), (333, 83), (306, 70), (358, 93)])
        ex, ey = aa * math.cos(t), bb * math.sin(t)
        rot = math.radians(-19)
        px = GX + ex * math.cos(rot) - ey * math.sin(rot)
        py = GY + ex * math.sin(rot) + ey * math.cos(rot)
        rr = rng.choice([1.0, 1.3, 1.6, 2.0])
        giant.append({
            "id": f"ring_dust_{i:02d}", "type": "circle", "anchor": "center",
            "position": [round(px, 1), round(py, 1)], "size": [rr * 2, rr * 2], "blend_mode": "screen",
            "style": {"fill": rng.choice(["#ffe8cc", "#ffffff", "#bcd9ff"])},
            "animations": [
                anim("y", f"{py:.1f} + 6*sin(time*0.7 + 0.8)"),
                anim("opacity", f"clamp((time-1.0)/0.9,0,1) * ({rng.uniform(0.35,0.9):.2f} + 0.25*sin(time*{rng.uniform(1.2,2.6):.2f}+{rng.uniform(0,6.28):.2f}))"),
            ],
        })

    # ------------------------------------------------------------- moon
    ma, mb, mrot = 280.0, 98.0, math.radians(-18)
    mtheta = "105 + 140*clamp(time/8,0,1)"
    mphi = f"rad({math.degrees(mrot):.2f})"
    mx0 = GX + ma * math.cos(math.radians(105)) * math.cos(mrot) - mb * math.sin(math.radians(105)) * math.sin(mrot)
    my0 = GY + ma * math.cos(math.radians(105)) * math.sin(mrot) + mb * math.sin(math.radians(105)) * math.cos(mrot)
    mx, my = orbit_xy(ma, mb, mtheta, mphi, GX, GY, "+ 6*sin(time*0.7 + 0.8)")
    moon = {
        "id": "moon", "type": "group", "position": [round(mx0, 1), round(my0, 1)], "size": [0, 0],
        "children": [
            {"id": "moon_glow", "type": "circle", "anchor": "center", "position": [0, 0], "size": [118, 118], "blend_mode": "screen",
             "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "50%", "stops": [
                 {"offset": 0.0, "color": "#7ee8ff66"}, {"offset": 0.4, "color": "#3a9dff26"}, {"offset": 1.0, "color": "#3a9dff00"}]}}},
            {"id": "moon_body", "type": "circle", "anchor": "center", "position": [0, 0], "size": [44, 44],
             "style": {"gradient": {"type": "radial", "center": ["34%", "30%"], "radius": "72%", "stops": [
                 {"offset": 0.0, "color": "#e9fbff"}, {"offset": 0.24, "color": "#92e4ff"},
                 {"offset": 0.52, "color": "#3f8fe8"}, {"offset": 0.78, "color": "#243c94"},
                 {"offset": 1.0, "color": "#0a1038"}]}}},
        ],
        "animations": [
            anim("x", mx), anim("y", my),
            anim("opacity", "clamp((time - 0.8)/0.9, 0, 1)"),
        ],
    }

    # -------------------------------------------------------------- comet
    comet = {
        "id": "comet", "type": "group", "position": [1320, 92], "size": [0, 0], "opacity": 1.0,
        "animations": [
            key("x", [(0, 1360), (3.2, 1040), (5.6, 760), (8, 520)]),
            key("y", [(0, 64), (3.2, 150), (5.6, 246), (8, 348)]),
            anim("opacity", "clamp((time-0.25)/0.5, 0, 1) * clamp((7.1-time)/0.8, 0, 1)"),
        ],
        "children": [
            # tail: long feathered gradient band pointing up-right (opposite travel)
            {"id": "tail_long", "type": "rect", "position": [4, -5], "size": [390, 10], "rotation": -15,
             "blend_mode": "screen",
             "style": {"gradient": {"type": "linear", "from": [0, 0], "to": [390, 10], "stops": [
                 {"offset": 0.0, "color": "#ffffffe6"}, {"offset": 0.10, "color": "#d6efff99"},
                 {"offset": 0.45, "color": "#9fd8ff38"}, {"offset": 1.0, "color": "#ffffff00"}]}}},
            {"id": "tail_core", "type": "rect", "position": [2, -2], "size": [170, 4], "rotation": -15,
             "blend_mode": "screen",
             "style": {"gradient": {"type": "linear", "from": [0, 0], "to": [170, 4], "stops": [
                 {"offset": 0.0, "color": "#ffffffff"}, {"offset": 0.35, "color": "#ffe6cda6"}, {"offset": 1.0, "color": "#ffffff00"}]}}},
            {"id": "coma", "type": "circle", "anchor": "center", "position": [0, 0], "size": [76, 76], "blend_mode": "screen",
             "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "50%", "stops": [
                 {"offset": 0.0, "color": "#ffffffd9"}, {"offset": 0.22, "color": "#ffe6c080"},
                 {"offset": 0.52, "color": "#9cc8ff33"}, {"offset": 1.0, "color": "#9cc8ff00"}]}}},
            {"id": "nucleus", "type": "circle", "anchor": "center", "position": [0, 0], "size": [12, 12],
             "style": {"fill": "#ffffff"}},
        ],
    }

    # ------------------------------------------------------------ HUD marks
    hud = [
        # four reticle corners hugging the giant
        {"id": "ret_a", "type": "path", "position": [694, 132], "size": [0, 0], "rotation": -19,
         "path": "M 0 26 L 0 0 L 26 0", "style": {"strokes": [{"color": "rgba(210,232,255,0.62)", "width": 1.6}]},
         "animations": [anim("opacity", "clamp((time-1.6)/0.8, 0, 1)")]},
        {"id": "ret_b", "type": "path", "position": [1122, 186], "size": [0, 0], "rotation": -19,
         "path": "M -26 0 L 0 0 L 0 26", "style": {"strokes": [{"color": "rgba(210,232,255,0.62)", "width": 1.6}]},
         "animations": [anim("opacity", "clamp((time-1.6)/0.8, 0, 1)")]},
        {"id": "ret_c", "type": "path", "position": [716, 552], "size": [0, 0], "rotation": -19,
         "path": "M 0 -26 L 0 0 L 26 0", "style": {"strokes": [{"color": "rgba(210,232,255,0.62)", "width": 1.6}]},
         "animations": [anim("opacity", "clamp((time-1.6)/0.8, 0, 1)")]},
        {"id": "ret_d", "type": "path", "position": [1144, 602], "size": [0, 0], "rotation": -19,
         "path": "M -26 0 L 0 0 L 0 -26", "style": {"strokes": [{"color": "rgba(210,232,255,0.62)", "width": 1.6}]},
         "animations": [anim("opacity", "clamp((time-1.6)/0.8, 0, 1)")]},
        # callout label for the giant
        {"id": "callout_line", "type": "path", "position": [1128, 118], "size": [0, 0],
         "path": "M 0 0 L 42 0 L 70 46", "style": {"strokes": [{"color": "rgba(210,232,255,0.55)", "width": 1.2}]},
         "animations": [anim("opacity", "clamp((time-1.75)/0.7, 0, 1)")]},
        {"id": "callout_dot", "type": "circle", "anchor": "center", "position": [1126, 118], "size": [6, 6],
         "style": {"fill": "#9fe9ff"},
         "animations": [anim("opacity", "clamp((time-1.75)/0.7, 0, 1)")]},
        {"id": "callout_text", "type": "text", "text": "FIG. 02 — RINGED GIANT", "position": [884, 90], "size": [240, 20],
         "style": {"font": "@mono_bold", "font_size": 11, "color": "#d6ecffd9", "letter_spacing": 2.2, "align": "right"},
         "animations": [anim("opacity", "clamp((time-1.9)/0.7, 0, 1)")]},
        {"id": "callout_sub", "type": "text", "text": "5 bands · 3 rings · 1 orbit", "position": [864, 108], "size": [260, 18],
         "style": {"font": "@mono", "font_size": 10, "color": "#d6ecffa6", "letter_spacing": 1.5, "align": "right"},
         "animations": [anim("opacity", "clamp((time-2.05)/0.7, 0, 1)")]},
    ]

    # --------------------------------------------------------------- scrims
    # bottom and left scrims keep the title readable over the busy sky
    scrims = [
        {"id": "scrim_bottom", "type": "rect", "position": [0, 400], "size": [W, 320],
         "style": {"gradient": {"type": "linear", "from": [0, 0], "to": [0, 320], "stops": [
             {"offset": 0.0, "color": "#03050f00"}, {"offset": 0.52, "color": "#03050f8c"},
             {"offset": 0.82, "color": "#03050fd9"}, {"offset": 1.0, "color": "#03050ff5"}]}}},
    ]

    # ---------------------------------------------------------------- type
    type_obs = [
        {"id": "meta_left", "type": "text", "text": "MOTIONRUST  /  SHOWCASE 02", "position": [66, 42], "size": [600, 24],
         "style": {"font": "@mono_bold", "font_size": 13, "color": "#eaf4ffcc", "letter_spacing": 3.2},
         "animations": [anim("opacity", "clamp((time - 0.25) / 0.7, 0, 1)")]},
        {"id": "meta_right", "type": "text", "text": "YAML  ·  1280 × 720  ·  30 FPS", "position": [680, 42], "size": [534, 24],
         "style": {"font": "@mono", "font_size": 13, "color": "#eaf4ff9e", "letter_spacing": 2.0, "align": "right"},
         "animations": [anim("opacity", "clamp((time - 0.4) / 0.7, 0, 1)")]},
        {"id": "top_rule", "type": "rect", "position": [66, 76], "size": [1148, 1], "pivot": [0, 0.5],
         "style": {"fill": "#eaf4ff33"},
         "animations": [anim("scale.x", "ease_in_out(clamp((time - 0.3) / 1.2, 0, 1))")]},
        {"id": "kicker", "type": "text", "text": "A  PROCEDURAL  FLYBY  IN  ONE  FILE", "position": [68, 480], "size": [620, 26],
         "style": {"font": "@mono_bold", "font_size": 13, "color": "#9fe0ff", "letter_spacing": 3.6},
         "animations": [
             anim("opacity", "clamp((time - 0.75) / 0.7, 0, 1)"),
             anim("x", "68 + 18 * (1 - ease_out(clamp((time - 0.75) / 0.9, 0, 1)))"),
         ]},
        # ghost copies for a soft chromatic bloom around the headline
        {"id": "title_ghost_a", "type": "text", "text": "ORBITAL", "position": [66, 500], "size": [1100, 140], "opacity": 0.0,
         "blend_mode": "screen",
         "style": {"font": "@display", "font_size": 112, "color": "#4da8ff", "letter_spacing": -3.0},
         "animations": [
             anim("x", "66 + 7*sin(time*0.6) - 5"),
             anim("y", "534 + 3*cos(time*0.5) - 5"),
             anim("opacity", "0.55 * ease_out(clamp((time - 0.95)/0.9, 0, 1))"),
         ]},
        {"id": "title", "type": "text", "text": "ORBITAL", "position": [66, 500], "size": [1100, 140],
         "text_reveal": {"mode": "characters", "start": "0.8s", "duration": "0.95s"},
         "style": {"font": "@display", "font_size": 112, "color": "#f7fbff", "letter_spacing": -3.0},
         "animations": [
             anim("y", "534 + 30 * (1 - ease_out(clamp((time - 0.75) / 1.2, 0, 1)))"),
         ]},
        {"id": "desc", "type": "text", "text": "Planets, rings and starlight are pure sine, cosine and YAML.",
         "position": [70, 644], "size": [760, 30],
         "style": {"font": "@grotesk", "font_size": 20, "color": "#dfeeffd9"},
         "animations": [
             anim("opacity", "clamp((time - 1.75) / 0.7, 0, 1)"),
             anim("x", "84 - 14 * ease_out(clamp((time - 1.75) / 0.9, 0, 1))"),
         ]},
        {"id": "coords", "type": "text", "text": "RA 14h 29m  ·  DEC −62° 40′  ·  T+00:08", "position": [70, 690], "size": [620, 18],
         "style": {"font": "@mono", "font_size": 10, "color": "#b8d4f080", "letter_spacing": 2.0},
         "animations": [anim("opacity", "clamp((time - 2.0) / 0.8, 0, 1)")]},
    ]

    fade_obs = [{
        "id": "fade_black", "type": "rect", "position": [0, 0], "size": [W, H], "style": {"fill": "#02030b"},
        "animations": [key("opacity", [(0, 1), (0.5, 0), (7.35, 0), (7.95, 1)])],
    }]

    comp = {
        "id": "main", "name": "Orbital", "duration": f"{DUR}s", "background": "#03050f",
        "camera": {
            "zoom": 1.0, "target": [600, 360],
            "animate": [
                key("camera.zoom", [(0, 1.022), (1.6, 1.0), (5.2, 1.035), (7.2, 1.056), (8, 1.062)]),
                key("camera.position.x", [(0, -6), (2.0, 0), (5.4, 3), (8, 7)]),
                key("camera.position.y", [(0, 3), (8, -5)]),
                key("camera.rotation.z", [(0, -0.65), (2.4, -0.08), (5.4, 0.22), (8, 0.62)]),
            ],
        },
        "effects": [
            {"type": "chromatic_aberration", "amount": 1.0, "angle_degrees": 0},
            {"type": "vignette", "amount": 0.42, "radius": 0.58, "softness": 0.55},
            {"type": "grain", "amount": 0.026, "seed": 19},
        ],
        "layers": [
            {"id": "base", "order": 0, "objects": base},
            {"id": "nebulae", "order": 1, "objects": atmo},
            {"id": "stars_far", "order": 2, "objects": far_stars},
            {"id": "stars_mid", "order": 3, "objects": mid_stars},
            {"id": "stars_bright", "order": 4, "objects": bright_stars},
            {"id": "orbits", "order": 5, "objects": orbit_back},
            {"id": "sun", "order": 6, "objects": sun},
            {"id": "inner_planet", "order": 7, "objects": [inner_planet]},
            {"id": "gas_giant", "order": 8, "objects": giant},
            {"id": "moon", "order": 9, "objects": [moon]},
            {"id": "comet", "order": 10, "objects": [comet]},
            {"id": "hud", "order": 11, "objects": hud},
            {"id": "scrims", "order": 12, "objects": scrims},
            {"id": "type", "order": 13, "objects": type_obs},
            {"id": "fades", "order": 20, "objects": fade_obs},
        ],
    }

    doc = {
        "schema": "motionrust/v1", "validation": "strict",
        "project": {
            "name": "Orbital — A Procedural Flyby",
            "version": "1.0.0",
            "description": "A procedural space flyby: twinkling starfield, mapped orbits, a banded ringed gas giant, comet and HUD typography, driven by expressions in one YAML file.",
            "settings": {"width": W, "height": H, "fps": 30, "duration": f"{DUR}s", "background": "#03050f"},
        },
        "assets": assets,
        "default_composition": "main",
        "compositions": [comp],
        "timelines": [{
            "id": "film", "name": "Orbital (with score)", "duration": f"{DUR}s",
            "work_area": {"start": "0s", "end": f"{DUR}s"},
            "tracks": [
                {"id": "picture", "order": 0, "clips": [
                    {"id": "orbital", "composition": "main", "start": "0s", "duration": f"{DUR}s"}]},
                {"id": "music", "order": 1, "clips": [
                    {"id": "score", "asset": "audio", "start": "0s", "duration": f"{DUR}s"}]},
            ],
        }],
        "default_timeline": "film",
    }
    return doc


def main():
    out = HERE / "video.yaml"
    out.write_text(
        "# Generated by generate.py — edit the generator, not this file.\n"
        + yaml.safe_dump(build(), sort_keys=False, allow_unicode=True, width=1000)
    )
    print(f"wrote {out} ({out.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
