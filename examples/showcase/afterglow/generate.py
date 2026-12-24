#!/usr/bin/env python3
"""Generate the MotionScript project for the Afterglow showcase film.

An outrun sunset: a striped vector sun, layered mountain silhouettes, two
hand-built palms, a perspective neon grid scrolling toward the camera, a
stylised sports car with glowing tail lamps, and Unbounded display type.
Run: python3 examples/showcase/afterglow/generate.py
"""
from __future__ import annotations

import math
import random
from pathlib import Path

import yaml

HERE = Path(__file__).resolve().parent
W, H = 1280, 720
HORIZON = 392
DUR = 8.0

SKY_STOPS = [
    (0.00, "#06021a"),
    (0.30, "#160737"),
    (0.55, "#461066"),
    (0.76, "#931b7e"),
    (0.90, "#e63e79"),
    (1.00, "#ff9a5c"),
]


def hex_to_rgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


def sky_color(y):
    f = max(0.0, min(1.0, y / HORIZON))
    for (f0, c0), (f1, c1) in zip(SKY_STOPS, SKY_STOPS[1:]):
        if f0 <= f <= f1:
            k = (f - f0) / (f1 - f0) if f1 > f0 else 0
            a, b = hex_to_rgb(c0), hex_to_rgb(c1)
            return "#%02x%02x%02x" % tuple(round(a[i] + (b[i] - a[i]) * k) for i in range(3))
    return SKY_STOPS[-1][1]


def anim(prop, expr):
    return {"property": prop, "start": "0s", "duration": "999s", "expression": expr}


def key(prop, frames):
    return {"property": prop, "start": "0s", "duration": f"{DUR}s", "keyframes": [
        {"time": f"{t}s", "value": v} for t, v in frames
    ]}


def build():
    rng = random.Random(1986)
    SUN_X, SUN_Y, SUN_R = 640.0, 372.0, 186.0

    assets = {
        "mono": {"type": "font", "src": "../assets/fonts/SpaceMono-Regular.ttf", "preload": True},
        "mono_bold": {"type": "font", "src": "../assets/fonts/SpaceMono-Bold.ttf", "preload": True},
        "display": {"type": "font", "src": "../assets/fonts/Unbounded-ExtraBold.ttf", "preload": True},
        "audio": {"type": "audio", "src": "assets/afterglow.wav", "preload": False,
                  "metadata": {"role": "music", "fade_in": "0.05", "fade_out": "0.5", "gain_db": "0"}},
    }

    # ---------------------------------------------------------------- base
    base = [
        {
            "id": "sky",
            "type": "rect",
            "position": [0, 0],
            "size": [W, HORIZON + 1],
            "style": {
                "gradient": {
                    "type": "linear", "from": [0, 0], "to": [0, HORIZON],
                    "stops": [{"offset": off, "color": col} for off, col in SKY_STOPS],
                }
            },
        },
    ]
    ground = [{
        "id": "ground",
        "type": "rect",
        "position": [0, HORIZON],
        "size": [W, H - HORIZON],
        "style": {
            "gradient": {
                "type": "linear", "from": [0, HORIZON], "to": [0, H],
                "stops": [
                    {"offset": 0.0, "color": "#2a0748"},
                    {"offset": 0.18, "color": "#150530"},
                    {"offset": 0.62, "color": "#0a0320"},
                    {"offset": 1.0, "color": "#050112"},
                ],
            }
        },
    }]

    # --------------------------------------------------------------- stars
    stars = []
    for i in range(84):
        x, y = rng.uniform(0, W), rng.uniform(8, 290)
        r = rng.choice([0.9, 1.0, 1.2, 1.5, 1.9, 2.2])
        col = rng.choice(["#ffffff", "#ffd9f2", "#cfe6ff", "#fff1cc"])
        op = rng.uniform(0.35, 0.9)
        sp = rng.uniform(0.7, 2.2)
        ph = rng.uniform(0, 6.283)
        stars.append({
            "id": f"star_{i:02d}", "type": "circle", "anchor": "center",
            "position": [round(x, 1), round(y, 1)], "size": [r * 2, r * 2],
            "style": {"fill": col},
            "animations": [
                anim("opacity", f"{op:.2f} * (0.65 + 0.35*sin(time*{sp:.2f} + {ph:.2f})) * clamp(time/0.9, 0, 1)"),
                anim("y", f"{y:.1f} - {rng.uniform(1, 5):.1f}*clamp(time/8,0,1)"),
            ],
        })

    # ----------------------------------------------------------- sun + glow
    sun_layer = []
    sun_layer.append({
        "id": "sun_glow_big", "type": "ellipse", "anchor": "center", "position": [SUN_X, SUN_Y - 18],
        "size": [1120, 700], "blend_mode": "screen",
        "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "430px", "stops": [
            {"offset": 0.0, "color": "#ff6f9bc0"},
            {"offset": 0.30, "color": "#ff3d8a66"},
            {"offset": 0.62, "color": "#ff2e7a26"},
            {"offset": 1.0, "color": "#ff2e7a00"},
        ]}},
        "animations": [
            anim("opacity", "clamp(time/1.1, 0, 1) * (0.86 + 0.10*sin(time*0.9))"),
            anim("scale", "0.92 + 0.08*ease_out(clamp(time/2.2, 0, 1)) + 0.02*sin(time*0.8)"),
        ],
    })
    # cut-out stripes in the lower half of the sun (classic outrun look)
    stripes = []
    stripe_rows = [(292, 7), (311, 9), (331, 11), (352, 13), (374, 15)]
    # sun moves up 14px over the film; stripes are part of the sun group, so
    # group the disc + stripes together instead of animating separately.
    # (handled below by rebuilding sun_layer as a group)
    sun_layer = [sun_layer[0]]  # keep only the wide glow outside the group

    sun_children = [
        {
            "id": "sun_disc", "type": "circle", "anchor": "center", "position": [0, 0],
            "size": [SUN_R * 2, SUN_R * 2],
            "style": {"gradient": {"type": "linear", "from": [0, -SUN_R], "to": [0, SUN_R], "stops": [
                {"offset": 0.00, "color": "#fff7a0"},
                {"offset": 0.28, "color": "#ffd05a"},
                {"offset": 0.52, "color": "#ff8a52"},
                {"offset": 0.74, "color": "#ff3b7d"},
                {"offset": 0.90, "color": "#ff2a9d"},
                {"offset": 1.00, "color": "#e01f8c"},
            ]}},
        }
    ]
    for i, (ly, hh) in enumerate(stripe_rows):
        sun_children.append({
            "id": f"sun_stripe_{i}", "type": "rect",
            "position": [-SUN_R - 4, ly - SUN_Y], "size": [SUN_R * 2 + 8, hh],
            "style": {"fill": sky_color(ly)},
        })
    sun_group = {
        "id": "sun", "type": "group", "position": [SUN_X, SUN_Y], "size": [0, 0],
        "children": sun_children,
        "animations": [
            anim("y", f"{SUN_Y} - 14*ease_out(clamp(time/6.5, 0, 1)) + 2.5*sin(time*0.8)"),
        ],
    }
    sun_layer.append(sun_group)
    # hot inner core glow (keeps the sun from looking flat)
    sun_layer.append({
        "id": "sun_core_bloom", "type": "ellipse", "anchor": "center", "position": [SUN_X, SUN_Y - 96],
        "size": [360, 280], "blend_mode": "screen",
        "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "160px", "stops": [
            {"offset": 0.0, "color": "#fffbd0b8"},
            {"offset": 0.45, "color": "#ffd36a3d"},
            {"offset": 1.0, "color": "#ffb34700"},
        ]}},
        "animations": [anim("opacity", "0.85 * clamp(time/1.0, 0, 1) * (0.85 + 0.15*sin(time*1.3))")],
    })

    # ----------------------------------------------------------- mountains
    mountains = [
        # far left range
        {"id": "mtn_l_back", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 0 392 L 0 326 L 44 306 L 82 330 L 128 278 L 170 316 L 214 262 L 258 310 L 300 292 L 342 336 L 382 358 L 420 392 Z",
         "style": {"fill": "#330b5c"}},
        {"id": "mtn_l_rim", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 128 278 L 170 316 L 214 262 L 258 310 L 300 292", "opacity": 0.50,
         "style": {"strokes": [{"color": "rgba(255,98,192,0.55)", "width": 1.6}]}},
        # near left range
        {"id": "mtn_l_front", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 0 392 L 0 348 L 58 324 L 102 350 L 152 302 L 198 342 L 244 326 L 292 364 L 334 392 Z",
         "style": {"fill": "#180534"}},
        # far right range
        {"id": "mtn_r_back", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 862 392 L 902 360 L 944 372 L 990 304 L 1032 340 L 1078 268 L 1122 318 L 1162 288 L 1206 330 L 1250 310 L 1280 330 L 1280 392 Z",
         "style": {"fill": "#330b5c"}},
        {"id": "mtn_r_rim", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 990 304 L 1032 340 L 1078 268 L 1122 318 L 1162 288", "opacity": 0.50,
         "style": {"strokes": [{"color": "rgba(255,98,192,0.55)", "width": 1.6}]}},
        # near right range
        {"id": "mtn_r_front", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 922 392 L 962 364 L 1004 342 L 1050 372 L 1098 334 L 1150 368 L 1210 340 L 1262 370 L 1280 356 L 1280 392 Z",
         "style": {"fill": "#180534"}},
        # horizon neon seam
        {"id": "horizon_seam", "type": "rect", "position": [0, 389], "size": [W, 3], "blend_mode": "screen",
         "style": {"gradient": {"type": "linear", "from": [0, 0], "to": [W, 0], "stops": [
             {"offset": 0.0, "color": "#ff5db800"}, {"offset": 0.32, "color": "#ff73c866"},
             {"offset": 0.5, "color": "#ffe4a6e6"}, {"offset": 0.68, "color": "#ff73c866"},
             {"offset": 1.0, "color": "#ff5db800"}]}},
         "animations": [anim("opacity", "0.6 + 0.25*clamp(time/1.2,0,1)")]},
    ]

    # ---------------------------------------------------------------- grid
    grid = []

    # Horizontal lines rushing toward the viewer: p = fract(time/T + phase);
    # y = horizon + depth * p^2.3. Fast near the camera, slow at the horizon.
    N_H = 15
    T_H = 2.35
    for i in range(N_H):
        phase = i / N_H
        p = f"fract(time/{T_H} + {phase:.4f})"
        grid.append({
            "id": f"grid_h_{i:02d}", "type": "rect", "position": [0, HORIZON],
            "size": [W, 2.2 + 1.4 * (i % 2)], "blend_mode": "screen",
            "style": {"fill": "#ff3fae"},
            "animations": [
                anim("y", f"{HORIZON} + {(H - HORIZON)} * pow({p}, 2.25)"),
                anim("opacity", f"clamp({p}*14, 0, 1) * (0.30 + 0.55*{p})"),
                anim("scale.x", "1.0"),
            ],
        })

    # Vertical lines converging on the vanishing point.
    for k in range(-12, 13):
        bx = 640 + k * 96
        lane = abs(k) in (3, 4)
        grid.append({
            "id": f"grid_v_{k:+03d}".replace("+", "p").replace("-", "m"),
            "type": "path", "position": [640, HORIZON], "size": [0, 0],
            "opacity": 0.88 if lane else 0.60,
            "style": {"strokes": [{
                "color": "rgba(103,246,255,0.95)" if lane else "rgba(255,72,182,0.85)",
                "width": 2.6 if lane else 1.7,
            }]},
            "path": f"M 0 0 L {bx - 640} {H - HORIZON}",
            "animations": [
                anim("opacity", ("0.92" if lane else "0.64") + " * clamp((time - 0.15)/1.1, 0, 1)"),
            ],
        })

    # --------------------------------------------------------------- palms
    def palm(pid, x, base_y, top_x, top_y, s=1.0, flip=1):
        """A silhouette palm built from a curved trunk and solid leaf blades."""
        fronds = [
            # (path, fill) — authored around a crown at (top_x, top_y)
            (f"M {top_x} {top_y} C {top_x-46*s*flip} {top_y-40*s}, {top_x-98*s*flip} {top_y-52*s}, {top_x-142*s*flip} {top_y-34*s} "
             f"C {top_x-100*s*flip} {top_y-34*s}, {top_x-54*s*flip} {top_y-14*s}, {top_x-14*s*flip} {top_y+16*s} Z", "#0b0320"),
            (f"M {top_x-4*s*flip} {top_y+2*s} C {top_x-46*s*flip} {top_y+4*s}, {top_x-96*s*flip} {top_y+22*s}, {top_x-124*s*flip} {top_y+68*s} "
             f"C {top_x-84*s*flip} {top_y+38*s}, {top_x-42*s*flip} {top_y+24*s}, {top_x+2*s*flip} {top_y+18*s} Z", "#090218"),
            (f"M {top_x+2*s*flip} {top_y-2*s} C {top_x+40*s*flip} {top_y-44*s}, {top_x+90*s*flip} {top_y-58*s}, {top_x+136*s*flip} {top_y-40*s} "
             f"C {top_x+96*s*flip} {top_y-38*s}, {top_x+52*s*flip} {top_y-16*s}, {top_x+12*s*flip} {top_y+16*s} Z", "#0b0320"),
            (f"M {top_x+6*s*flip} {top_y+2*s} C {top_x+48*s*flip} {top_y+2*s}, {top_x+96*s*flip} {top_y+20*s}, {top_x+128*s*flip} {top_y+68*s} "
             f"C {top_x+86*s*flip} {top_y+38*s}, {top_x+44*s*flip} {top_y+24*s}, {top_x+4*s*flip} {top_y+18*s} Z", "#090218"),
            (f"M {top_x-4*s*flip} {top_y-2*s} C {top_x-28*s*flip} {top_y-44*s}, {top_x-38*s*flip} {top_y-84*s}, {top_x-22*s*flip} {top_y-126*s} "
             f"C {top_x-8*s*flip} {top_y-86*s}, {top_x+2*s*flip} {top_y-46*s}, {top_x+8*s*flip} {top_y-4*s} Z", "#0d0424"),
            (f"M {top_x+8*s*flip} {top_y-2*s} C {top_x+34*s*flip} {top_y-40*s}, {top_x+56*s*flip} {top_y-74*s}, {top_x+92*s*flip} {top_y-92*s} "
             f"C {top_x+64*s*flip} {top_y-60*s}, {top_x+36*s*flip} {top_y-26*s}, {top_x+14*s*flip} {top_y+8*s} Z", "#0d0424"),
        ]
        mid_x = top_x - (top_x - x) * 0.45
        mid_y = top_y + (base_y - top_y) * 0.46
        trunk = {
            "id": f"{pid}_trunk", "type": "path", "position": [0, 0], "size": [0, 0],
            "path": (f"M {x - 16*s} {base_y} C {x - 12*s} {base_y - 140*s}, {mid_x - 14*s} {mid_y + 80*s}, {mid_x} {mid_y} "
                     f"C {mid_x + 10*s} {mid_y - 90*s}, {top_x - 8*s} {top_y + 60*s}, {top_x - 7*s} {top_y} "
                     f"L {top_x + 9*s} {top_y} C {top_x + 8*s} {top_y + 70*s}, {mid_x + 22*s} {mid_y - 40*s}, {mid_x + 20*s} {mid_y + 20*s} "
                     f"C {mid_x + 4*s} {mid_y + 120*s}, {x + 10*s} {base_y - 120*s}, {x + 18*s} {base_y} Z"),
            "style": {"fill": "#0a0219"},
        }
        objs = [trunk]
        for j, (d, col) in enumerate(fronds):
            objs.append({"id": f"{pid}_frond_{j}", "type": "path", "position": [0, 0], "size": [0, 0],
                         "path": d, "style": {"fill": col}})
        # coconuts / crown knot
        for j, (dx, dy, r) in enumerate([(-10, 10, 7), (6, 12, 7), (-2, 22, 6)]):
            objs.append({"id": f"{pid}_nut_{j}", "type": "circle", "anchor": "center",
                         "position": [top_x + dx * s * flip, top_y + dy * s], "size": [r * 2 * s, r * 2 * s],
                         "style": {"fill": "#070113"}})
        return {
            "id": pid, "type": "group", "position": [0, 0], "size": [0, 0], "pivot": [top_x, top_y], "children": objs,
            "animations": [
                anim("rotation", f"{-1.4 if flip > 0 else 1.4} + {1.2 if flip > 0 else -1.2}*sin(time*0.55 + {0.4 if flip > 0 else 2.1})"),
            ],
        }

    palms = [
        palm("palm_left", 86, 722, 196, 224, s=1.0, flip=1),
        palm("palm_right", 1248, 722, 1130, 292, s=0.74, flip=-1),
    ]

    # ---------------------------------------------------------------- car
    # A rear-view retro sports car, authored in a local 360x190 box.
    CX, CY = 460.0, 520.0
    car_children = [
        # contact shadow
        {"id": "car_shadow", "type": "ellipse", "anchor": "center", "position": [180, 154], "size": [344, 60],
         "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "172px", "stops": [
             {"offset": 0.0, "color": "#02000bd9"}, {"offset": 0.55, "color": "#02000b99"},
             {"offset": 1.0, "color": "#02000b00"}]}}},
        # rear tyres
        {"id": "tyre_l", "type": "rounded-rect", "position": [34, 126], "size": [48, 52], "corner_radius": 13,
         "style": {"fill": "#04020c", "stroke": "#1b0a38", "stroke_width": 2}},
        {"id": "tyre_r", "type": "rounded-rect", "position": [278, 126], "size": [48, 52], "corner_radius": 13,
         "style": {"fill": "#04020c", "stroke": "#1b0a38", "stroke_width": 2}},
        # exhaust glow clouds (cyan, under the bumper)
        {"id": "exhaust_glow_l", "type": "ellipse", "anchor": "center", "position": [120, 154], "size": [94, 26],
         "blend_mode": "screen",
         "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "46px", "stops": [
             {"offset": 0.0, "color": "#76f7ffd9"}, {"offset": 0.42, "color": "#38cfff66"},
             {"offset": 1.0, "color": "#38cfff00"}]}}},
        {"id": "exhaust_glow_r", "type": "ellipse", "anchor": "center", "position": [240, 154], "size": [94, 26],
         "blend_mode": "screen",
         "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "46px", "stops": [
             {"offset": 0.0, "color": "#76f7ffd9"}, {"offset": 0.42, "color": "#38cfff66"},
             {"offset": 1.0, "color": "#38cfff00"}]}}},
        # main body shell
        {"id": "car_body", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": ("M 24 108 C 32 88, 54 78, 86 74 L 98 48 C 104 34, 122 26, 148 24 L 214 24 "
                  "C 240 24, 258 32, 270 48 L 290 76 C 316 80, 332 94, 334 112 L 328 130 "
                  "C 322 142, 300 148, 270 150 L 90 150 C 58 148, 34 140, 22 126 Z"),
         "style": {
             "gradient": {"type": "linear", "from": [0, 24], "to": [0, 152], "stops": [
                 {"offset": 0.00, "color": "#4c1478"},
                 {"offset": 0.34, "color": "#2a0a50"},
                 {"offset": 0.68, "color": "#140530"},
                 {"offset": 1.00, "color": "#070215"},
             ]},
             "strokes": [
                 {"color": "rgba(255,63,174,0.20)", "width": 14},
                 {"color": "rgba(255,92,196,0.9)", "width": 2.2},
             ],
         }},
        # cabin roof rim light
        {"id": "roof_rim", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 100 48 C 106 34, 122 27, 148 25 L 214 25 C 238 25, 256 32, 268 48",
         "style": {"strokes": [{"color": "rgba(126,249,255,0.9)", "width": 2.2}]}},
        # rear window
        {"id": "rear_window", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 112 64 C 118 48, 132 40, 150 38 L 212 38 C 232 38, 246 44, 256 60 L 264 78 L 98 78 Z",
         "style": {
             "gradient": {"type": "linear", "from": [0, 38], "to": [0, 80], "stops": [
                 {"offset": 0.0, "color": "#1b0a3e"}, {"offset": 0.55, "color": "#2c0d58"},
                 {"offset": 1.0, "color": "#4a1678"}]},
             "stroke": "rgba(126,249,255,0.45)", "stroke_width": 1.4,
         }},
        # window reflection slashes
        {"id": "window_glint_a", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 150 42 L 170 42 L 140 76 L 122 76 Z", "style": {"fill": "rgba(255,196,236,0.20)"}},
        {"id": "window_glint_b", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 190 42 L 200 42 L 172 76 L 162 76 Z", "style": {"fill": "rgba(126,249,255,0.16)"}},
        # rear spoiler
        {"id": "spoiler", "type": "rounded-rect", "position": [62, 86], "size": [236, 15], "corner_radius": 5,
         "style": {"gradient": {"type": "linear", "from": [0, 86], "to": [0, 101], "stops": [
             {"offset": 0.0, "color": "#3b1066"}, {"offset": 1.0, "color": "#100428"}]},
             "stroke": "rgba(255,102,200,0.75)", "stroke_width": 1.4}},
        {"id": "spoiler_leg_l", "type": "rect", "position": [104, 96], "size": [12, 12], "style": {"fill": "#0a0320"}},
        {"id": "spoiler_leg_r", "type": "rect", "position": [244, 96], "size": [12, 12], "style": {"fill": "#0a0320"}},
        # tail-light halo + lamps
        {"id": "tail_halo", "type": "ellipse", "anchor": "center", "position": [180, 118], "size": [332, 104],
         "blend_mode": "screen", "opacity": 0.95,
         "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "166px", "stops": [
             {"offset": 0.0, "color": "#ff4f8fe6"}, {"offset": 0.38, "color": "#ff2d7a73"},
             {"offset": 0.72, "color": "#ff2d7a1f"}, {"offset": 1.0, "color": "#ff2d7a00"}]}},
         "animations": [anim("opacity", "0.90 + 0.10*sin(time*7.0)")]},
        {"id": "lamp_l_glow", "type": "rounded-rect", "position": [28, 98], "size": [56, 28], "corner_radius": 9,
         "blend_mode": "screen", "opacity": 0.55, "style": {"fill": "#ff2d7a"}},
        {"id": "lamp_r_glow", "type": "rounded-rect", "position": [276, 98], "size": [56, 28], "corner_radius": 9,
         "blend_mode": "screen", "opacity": 0.55, "style": {"fill": "#ff2d7a"}},
        {"id": "lamp_l", "type": "rounded-rect", "position": [34, 104], "size": [44, 16], "corner_radius": 5,
         "style": {"gradient": {"type": "linear", "from": [34, 104], "to": [78, 120], "stops": [
             {"offset": 0.0, "color": "#ff8f7a"}, {"offset": 0.5, "color": "#ff2d7a"},
             {"offset": 1.0, "color": "#ff2d7a"}]}}},
        {"id": "lamp_r", "type": "rounded-rect", "position": [282, 104], "size": [44, 16], "corner_radius": 5,
         "style": {"gradient": {"type": "linear", "from": [282, 104], "to": [326, 120], "stops": [
             {"offset": 0.0, "color": "#ff2d7a"}, {"offset": 0.5, "color": "#ff2d7a"},
             {"offset": 1.0, "color": "#ff8f7a"}]}}},
        {"id": "tail_bar", "type": "rounded-rect", "position": [86, 108], "size": [188, 14], "corner_radius": 5,
         "style": {"gradient": {"type": "linear", "from": [86, 0], "to": [274, 0], "stops": [
             {"offset": 0.0, "color": "#ff2d7a"}, {"offset": 0.28, "color": "#ff5a8a"},
             {"offset": 0.50, "color": "#ffd38a"}, {"offset": 0.72, "color": "#ff5a8a"},
             {"offset": 1.0, "color": "#ff2d7a"}]}}},
        {"id": "tail_bar_core", "type": "rounded-rect", "position": [112, 113], "size": [136, 3.5], "corner_radius": 2,
         "style": {"fill": "#fff4e0"}},
        # bumper + diffuser
        {"id": "bumper_light", "type": "rect", "position": [46, 132], "size": [268, 1.6],
         "style": {"gradient": {"type": "linear", "from": [46, 0], "to": [314, 0], "stops": [
             {"offset": 0.0, "color": "#7ef9ff00"}, {"offset": 0.25, "color": "#7ef9ff99"},
             {"offset": 0.5, "color": "#d6fbffd9"}, {"offset": 0.75, "color": "#7ef9ff99"},
             {"offset": 1.0, "color": "#7ef9ff00"}]}}},
        {"id": "diffuser", "type": "rounded-rect", "position": [104, 140], "size": [152, 12], "corner_radius": 4,
         "style": {"fill": "#05010f", "stroke": "#31105a", "stroke_width": 1.2}},
        {"id": "diffuser_fin_a", "type": "rect", "position": [124, 142], "size": [3, 8], "style": {"fill": "#4a1a78"}},
        {"id": "diffuser_fin_b", "type": "rect", "position": [160, 142], "size": [3, 8], "style": {"fill": "#4a1a78"}},
        {"id": "diffuser_fin_c", "type": "rect", "position": [197, 142], "size": [3, 8], "style": {"fill": "#4a1a78"}},
        {"id": "diffuser_fin_d", "type": "rect", "position": [233, 142], "size": [3, 8], "style": {"fill": "#4a1a78"}},
        # plate
        {"id": "plate", "type": "rounded-rect", "position": [150, 124], "size": [60, 14], "corner_radius": 3,
         "style": {"fill": "#f4e8ff", "stroke": "#7b3fb0", "stroke_width": 1}},
        {"id": "plate_text", "type": "text", "text": "MR·80", "position": [156, 126], "size": [50, 12],
         "style": {"font": "@mono_bold", "font_size": 8.5, "color": "#1c073d", "letter_spacing": 1.0, "align": "center"}},
    ]
    car = {
        "id": "car", "type": "group", "position": [CX, CY], "size": [360, 190], "pivot": [180, 100],
        "children": car_children,
        "animations": [
            anim("x", f"{CX} + 4.5*sin(time*1.05) + 1.5*sin(time*2.2)"),
            anim("y", f"{CY} + 2.6*sin(time*5.2) + 1.2*sin(time*2.35)"),
            anim("rotation", "0.45*sin(time*1.35 + 0.4)"),
        ],
    }

    # --------------------------------------------------------------- type
    type_obs = [
        {"id": "meta_left", "type": "text", "text": "MOTIONRUST  /  SHOWCASE 03", "position": [66, 22], "size": [600, 22],
         "style": {"font": "@mono_bold", "font_size": 12, "color": "#ffe6f7cc", "letter_spacing": 3.0},
         "animations": [anim("opacity", "clamp((time - 0.25) / 0.7, 0, 1)")]},
        {"id": "meta_right", "type": "text", "text": "YAML  ·  1280 × 720  ·  30 FPS", "position": [680, 22], "size": [534, 22],
         "style": {"font": "@mono", "font_size": 12, "color": "#ffe6f79e", "letter_spacing": 2.0, "align": "right"},
         "animations": [anim("opacity", "clamp((time - 0.4) / 0.7, 0, 1)")]},
        {"id": "kicker", "type": "text", "text": "OUTRUN  THE  ORDINARY", "position": [290, 58], "size": [700, 24],
         "style": {"font": "@mono_bold", "font_size": 14, "color": "#ffd0ee", "letter_spacing": 5.5, "align": "center"},
         "animations": [
             anim("opacity", "clamp((time - 0.45) / 0.7, 0, 1)"),
             anim("y", "66 - 8 * ease_out(clamp((time - 0.45) / 0.9, 0, 1))"),
         ]},
        # chromatic ghost + hard offset shadow give the display type a chrome feel
        {"id": "title_glow", "type": "text", "text": "AFTERGLOW", "position": [40, 84], "size": [1200, 130],
         "opacity": 0.0, "blend_mode": "screen",
         "style": {"font": "@display", "font_size": 96, "color": "#ff3fb4", "letter_spacing": 1.0, "align": "center"},
         "animations": [
             anim("x", "40 + 6*sin(time*0.7) - 6"),
             anim("y", "122 + 4*cos(time*0.6) - 5"),
             anim("opacity", "0.50 * ease_out(clamp((time - 0.95)/0.9, 0, 1))"),
         ]},
        {"id": "title_cyan", "type": "text", "text": "AFTERGLOW", "position": [40, 84], "size": [1200, 130],
         "opacity": 0.0, "blend_mode": "screen",
         "style": {"font": "@display", "font_size": 96, "color": "#3fe6ff", "letter_spacing": 1.0, "align": "center"},
         "animations": [
             anim("x", "40 - 6*sin(time*0.7) + 6"),
             anim("y", "122 + 5"),
             anim("opacity", "0.42 * ease_out(clamp((time - 0.95)/0.9, 0, 1))"),
         ]},
        {"id": "title", "type": "text", "text": "AFTERGLOW", "position": [40, 84], "size": [1200, 130],
         "text_reveal": {"mode": "characters", "start": "0.85s", "duration": "0.95s"},
         "style": {"font": "@display", "font_size": 96, "color": "#fff7fd", "letter_spacing": 1.0, "align": "center"},
         "animations": [
             anim("y", "122 + 30 * (1 - ease_out(clamp((time - 0.75) / 1.2, 0, 1)))"),
             anim("scale", "1.0 + 0.035*(1 - ease_out(clamp((time - 0.6)/1.4, 0, 1)))"),
         ]},
        # corner captions
        {"id": "foot_left", "type": "text", "text": "ONE FILE  ·  ZERO BITMAPS", "position": [64, 684], "size": [360, 18],
         "style": {"font": "@mono", "font_size": 10, "color": "#ffd9f2a6", "letter_spacing": 2.0},
         "animations": [anim("opacity", "clamp((time - 2.0) / 0.8, 0, 1)")]},
        {"id": "foot_right", "type": "text", "text": "GRID 25 × 15  ·  120 BPM", "position": [856, 684], "size": [360, 18],
         "style": {"font": "@mono", "font_size": 10, "color": "#ffd9f2a6", "letter_spacing": 2.0, "align": "right"},
         "animations": [anim("opacity", "clamp((time - 2.1) / 0.8, 0, 1)")]},
    ]

    fade_obs = [{
        "id": "fade_black", "type": "rect", "position": [0, 0], "size": [W, H], "style": {"fill": "#04010c"},
        "animations": [key("opacity", [(0, 1), (0.5, 0), (7.35, 0), (7.95, 1)])],
    }]

    comp = {
        "id": "main", "name": "Afterglow", "duration": f"{DUR}s", "background": "#06021a",
        "camera": {
            "zoom": 1.0, "target": [640, 360],
            "animate": [
                key("camera.zoom", [(0, 1.022), (1.6, 1.0), (5.4, 1.024), (7.4, 1.036), (8, 1.04)]),
                key("camera.position.x", [(0, -4), (2.0, 0), (5.4, 3), (8, 7)]),
                key("camera.position.y", [(0, 2), (8, 4)]),
                key("camera.rotation.z", [(0, -0.45), (2.4, 0.0), (8, 0.45)]),
            ],
        },
        "effects": [
            {"type": "chromatic_aberration", "amount": 1.35, "angle_degrees": 0},
            {"type": "vignette", "amount": 0.42, "radius": 0.58, "softness": 0.55},
            {"type": "grain", "amount": 0.028, "seed": 33},
        ],
        "layers": [
            {"id": "base", "order": 0, "objects": base},
            {"id": "stars", "order": 1, "objects": stars},
            {"id": "sun", "order": 2, "objects": sun_layer},
            {"id": "ground", "order": 3, "objects": ground},
            {"id": "mountains", "order": 3, "objects": mountains},
            {"id": "grid", "order": 4, "objects": grid},
            {"id": "palms", "order": 5, "objects": palms},
            {"id": "car", "order": 6, "objects": [car]},
            {"id": "type", "order": 7, "objects": type_obs},
            {"id": "fades", "order": 20, "objects": fade_obs},
        ],
    }

    doc = {
        "schema": "motionrust/v1", "validation": "strict",
        "project": {
            "name": "Afterglow — Outrun the Ordinary",
            "version": "1.0.0",
            "description": "Synthwave sunset drive built from vector shapes: striped outrun sun, layered mountain silhouettes, a 25-line perspective grid scrolling toward camera, silhouetted palms, a hand-built sports car with glowing tail lamps and Unbounded display type.",
            "settings": {"width": W, "height": H, "fps": 30, "duration": f"{DUR}s", "background": "#06021a"},
        },
        "assets": assets,
        "default_composition": "main",
        "compositions": [comp],
        "timelines": [{
            "id": "film", "name": "Afterglow (with score)", "duration": f"{DUR}s",
            "work_area": {"start": "0s", "end": f"{DUR}s"},
            "tracks": [
                {"id": "picture", "order": 0, "clips": [
                    {"id": "afterglow", "composition": "main", "start": "0s", "duration": f"{DUR}s"}]},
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
