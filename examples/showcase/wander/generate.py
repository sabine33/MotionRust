#!/usr/bin/env python3
"""Generate the MotionScript project for the Wander showcase film.

A warm paper-cut travel poster: layered parallax ranges, snow caps, a winding
river, drifting clouds, a striped hot-air balloon, a paper plane on a
two-segment Bezier flight path with a dotted trail, pine silhouettes, a tiny
hiker and editorial serif type.
Run: python3 examples/showcase/wander/generate.py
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


def bez(p0, p1, p2, p3, u):
    return ((1 - u) ** 3 * p0[0] + 3 * (1 - u) ** 2 * u * p1[0] + 3 * (1 - u) * u ** 2 * p2[0] + u ** 3 * p3[0],
            (1 - u) ** 3 * p0[1] + 3 * (1 - u) ** 2 * u * p1[1] + 3 * (1 - u) * u ** 2 * p2[1] + u ** 3 * p3[1])


P0, C1, C2, P1 = (90.0, 520.0), (180.0, 380.0), (360.0, 320.0), (520.0, 420.0)
C3, C4, P2 = (700.0, 540.0), (850.0, 210.0), (1080.0, 150.0)


def plane_point(s):
    if s < 0.5:
        return bez(P0, C1, C2, P1, s * 2)
    return bez(P1, C3, C4, P2, (s - 0.5) * 2)


def plane_value_expr(kind):
    if kind == "x":
        return """
fn bz(a,b,c,d,u) = (1-u)^3*a + 3*(1-u)^2*u*b + 3*(1-u)*u^2*c + u^3*d;
let s = clamp((time - 0.8) / 6.0, 0, 1);
let first = s < 0.5;
let u = first ? s * 2 : (s - 0.5) * 2;
first ? bz(90, 180, 360, 520, u) : bz(520, 700, 850, 1080, u)
""".strip()
    if kind == "y":
        return """
fn bz(a,b,c,d,u) = (1-u)^3*a + 3*(1-u)^2*u*b + 3*(1-u)*u^2*c + u^3*d;
let s = clamp((time - 0.8) / 6.0, 0, 1);
let first = s < 0.5;
let u = first ? s * 2 : (s - 0.5) * 2;
first ? bz(520, 380, 320, 420, u) : bz(420, 540, 210, 150, u)
""".strip()
    # heading: derivative of the active cubic segment
    return """
fn dbz(a,b,c,d,u) = 3*(1-u)^2*(b-a) + 6*(1-u)*u*(c-b) + 3*u^2*(d-c);
let s = clamp((time - 0.8) / 6.0, 0, 1);
let first = s < 0.5;
let u = first ? s * 2 : (s - 0.5) * 2;
let dx = first ? dbz(90, 180, 360, 520, u) : dbz(520, 700, 850, 1080, u);
let dy = first ? dbz(520, 380, 320, 420, u) : dbz(420, 540, 210, 150, u);
atan2(dy, dx) * 180 / pi
""".strip()


def snowcap(px, py, w, h, jag=0.2):
    return (f"M {px - w:.1f} {py + h:.1f} "
            f"L {px - w * 0.58:.1f} {py + h * 0.60:.1f} "
            f"L {px - w * 0.26:.1f} {py + h * 0.86:.1f} "
            f"L {px:.1f} {py:.1f} "
            f"L {px + w * 0.28:.1f} {py + h * 0.78:.1f} "
            f"L {px + w * 0.58:.1f} {py + h * 0.52:.1f} "
            f"L {px + w:.1f} {py + h:.1f} "
            f"L {px + w * 0.45:.1f} {py + h * 0.72:.1f} "
            f"L {px + w * 0.05:.1f} {py + h * 0.98:.1f} "
            f"L {px - w * 0.36:.1f} {py + h * 0.72:.1f} Z")


def build():
    rng = random.Random(404)
    NAVY = "#123f4d"
    assets = {
        "serif": {"type": "font", "src": "../assets/fonts/InstrumentSerif-Regular.ttf", "preload": True},
        "serif_italic": {"type": "font", "src": "../assets/fonts/InstrumentSerif-Italic.ttf", "preload": True},
        "grotesk": {"type": "font", "src": "../assets/fonts/SpaceGrotesk-Medium.ttf", "preload": True},
        "mono": {"type": "font", "src": "../assets/fonts/SpaceMono-Regular.ttf", "preload": True},
        "mono_bold": {"type": "font", "src": "../assets/fonts/SpaceMono-Bold.ttf", "preload": True},
        "audio": {"type": "audio", "src": "assets/wander.wav", "preload": False,
                  "metadata": {"role": "music", "fade_in": "0.08", "fade_out": "0.6", "gain_db": "0"}},
    }

    # ---------------------------------------------------------------- sky
    base = [{
        "id": "sky", "type": "rect", "position": [0, 0], "size": [W, H],
        "style": {"gradient": {"type": "linear", "from": [0, 0], "to": [0, 520], "stops": [
            {"offset": 0.0, "color": "#fdf5e2"},
            {"offset": 0.38, "color": "#fbe8cc"},
            {"offset": 0.68, "color": "#f9d3b1"},
            {"offset": 0.90, "color": "#f6bda0"},
            {"offset": 1.0, "color": "#f4b096"},
        ]}},
    }, {
        "id": "sky_warmth", "type": "ellipse", "anchor": "center", "position": [900, 280], "size": [860, 540],
        "blend_mode": "screen",
        "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "360px", "stops": [
            {"offset": 0.0, "color": "#ffe6b599"}, {"offset": 0.5, "color": "#ffd0a04d"},
            {"offset": 1.0, "color": "#ffd0a000"}]}},
        "animations": [anim("opacity", "clamp(time/1.0, 0, 1)")],
    }]

    # ----------------------------------------------------------- sun + clouds
    sky_objs = []
    sky_objs.append({
        "id": "sun_halo", "type": "circle", "anchor": "center", "position": [922, 212], "size": [332, 332],
        "blend_mode": "screen",
        "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "166px", "stops": [
            {"offset": 0.0, "color": "#ffd482b8"}, {"offset": 0.45, "color": "#ffc06b52"},
            {"offset": 0.75, "color": "#ffb65a1f"}, {"offset": 1.0, "color": "#ffb65a00"}]}},
        "animations": [
            anim("y", "210 - 16*ease_in_out(clamp(time/8,0,1)) + 3*sin(time*0.8)"),
            anim("scale", "0.86 + 0.14*ease_out(clamp(time/1.8,0,1)) + 0.025*sin(time*1.1)"),
        ],
    })
    sky_objs.append({
        "id": "sun_ring", "type": "circle", "anchor": "center", "position": [922, 212], "size": [302, 302],
        "opacity": 0.55,
        "style": {"stroke": "#fff4dc", "stroke_width": 2.0},
        "animations": [anim("y", "210 - 16*ease_in_out(clamp(time/8,0,1))")],
    })
    sky_objs.append({
        "id": "sun_disc", "type": "circle", "anchor": "center", "position": [922, 236],
        "size": [244, 244],
        "style": {"gradient": {"type": "linear", "from": [0, -122], "to": [0, 122], "stops": [
            {"offset": 0.0, "color": "#fff8cf"},
            {"offset": 0.42, "color": "#ffd978"},
            {"offset": 0.80, "color": "#ffb24f"},
            {"offset": 1.0, "color": "#ff9849"}]}},
        "animations": [
            anim("y", "236 - 26*ease_in_out(clamp(time/7.5,0,1)) + 2*sin(time*0.8)"),
            anim("scale", "0.88 + 0.12*ease_out(clamp((time-0.1)/1.8,0,1))"),
        ],
    })
    sky_objs.append({
        "id": "sun_band", "type": "ellipse", "anchor": "center", "position": [922, 262], "size": [244, 34],
        "blend_mode": "soft-light", "opacity": 0.55,
        "style": {"fill": "#ff8f5a"},
        "animations": [anim("y", "262 - 26*ease_in_out(clamp((time-0.2)/7.5,0,1))")],
    })

    def cloud(cid, x, y, s, color, speed, phase):
        return {
            "id": cid, "type": "group", "position": [x, y], "size": [0, 0],
            "opacity": 0.94,
            "children": [
                {"id": f"{cid}_shadow", "type": "rounded-rect", "position": [-76 * s, 2 * s], "size": [152 * s, 30 * s],
                 "corner_radius": 15 * s, "style": {"fill": "#f0c3a4"}},
                {"id": f"{cid}_base", "type": "rounded-rect", "position": [-78 * s, -10 * s], "size": [156 * s, 30 * s],
                 "corner_radius": 15 * s, "style": {"fill": color}},
                {"id": f"{cid}_l", "type": "circle", "anchor": "center", "position": [-42 * s, -14 * s],
                 "size": [56 * s, 56 * s], "style": {"fill": color}},
                {"id": f"{cid}_m", "type": "circle", "anchor": "center", "position": [0, -28 * s],
                 "size": [72 * s, 72 * s], "style": {"fill": color}},
                {"id": f"{cid}_r", "type": "circle", "anchor": "center", "position": [42 * s, -12 * s],
                 "size": [50 * s, 50 * s], "style": {"fill": color}},
            ],
            "animations": [
                anim("x", f"{x} + {speed} * ease_in_out(clamp(time/8,0,1)) + {4 + 2 * phase}*sin(time*0.45 + {phase})"),
                anim("y", f"{y} + 3*sin(time*0.6 + {phase * 1.7 + 0.3})"),
                anim("opacity", "0.94 * clamp((time - 0.15 - 0.08*%d)/0.9, 0, 1)" % phase),
            ],
        }

    clouds = [
        cloud("cloud_a", 1110, 94, 0.92, "#fff8ec", 20, 0.2),
        cloud("cloud_b", 760, 102, 0.62, "#fff6e8", 30, 0.8),
        cloud("cloud_c", 1190, 360, 0.56, "#fdeeda", 24, 1.3),
        cloud("cloud_d", 470, 412, 0.52, "#fff5e5", 36, 1.9),
    ]

    # ---------------------------------------------------------------- birds
    birds = []
    for i, (bx, by, sc, sp, delay) in enumerate([(690, 168, 0.9, 40, 0.0), (730, 150, 0.7, 34, 0.3),
                                                 (668, 196, 0.66, 44, 0.6), (770, 186, 0.58, 30, 0.9),
                                                 (704, 132, 0.52, 38, 1.2)]):
        birds.append({
            "id": f"bird_{i}", "type": "group", "position": [bx, by], "size": [0, 0],
            "children": [
                {"id": f"bird_{i}_w", "type": "path", "position": [0, 0], "size": [0, 0],
                 "path": f"M {-14 * sc:.1f} 2 C {-8 * sc:.1f} {-8 * sc:.1f}, {-3 * sc:.1f} {-8 * sc:.1f}, 0 0 C {3 * sc:.1f} {-8 * sc:.1f}, {8 * sc:.1f} {-8 * sc:.1f}, {14 * sc:.1f} 2",
                 "style": {"strokes": [{"color": "rgba(18,63,77,0.82)", "width": 2.2 * sc + 0.6}]}},
            ],
            "animations": [
                anim("x", f"{bx} + {sp} * ease_in_out(clamp((time - {delay}) / 7.5, 0, 1)) + 6*sin(time*0.7 + {i})"),
                anim("y", f"{by} + 5*sin(time*1.1 + {i * 0.9}) - 3*clamp(time/8,0,1)"),
                anim("scale.y", f"0.72 + 0.30*sin(time*{5.0 + i * 0.4} + {i * 1.3})"),
                anim("opacity", f"clamp((time - {0.5 + delay * 0.2}) / 0.7, 0, 1)"),
            ],
        })

    # -------------------------------------------------------- far mountains
    far_group_children = [
        {"id": "range_far", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": ("M -160 540 L -120 500 L -60 470 L 10 410 L 52 442 L 112 386 L 152 424 L 214 372 "
                  "L 262 416 L 322 392 L 380 448 L 438 470 L 500 452 L 560 486 L 616 470 L 650 492 "
                  "L 720 412 L 762 438 L 806 360 L 852 402 L 902 328 L 952 386 L 1004 408 L 1062 366 "
                  "L 1118 420 L 1178 390 L 1238 446 L 1298 414 L 1360 468 L 1430 430 L 1490 474 L 1560 452 L 1560 560 L -160 560 Z"),
         "style": {"gradient": {"type": "linear", "from": [0, 328], "to": [0, 560], "stops": [
             {"offset": 0.0, "color": "#e9a99a"}, {"offset": 0.5, "color": "#eba999"},
             {"offset": 1.0, "color": "#dd8b82"}]}}},
        # soft secondary ridge for depth
        {"id": "range_far_shade", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": ("M -160 560 L -160 512 L -40 486 L 80 500 L 180 468 L 300 492 L 420 472 L 540 500 L 660 478 "
                  "L 790 450 L 930 472 L 1080 436 L 1200 462 L 1330 446 L 1470 478 L 1560 462 L 1560 560 Z"),
         "style": {"fill": "#d98a80"}},
    ]
    # snow caps on the higher peaks
    for i, (px, py, w, h) in enumerate([(112, 386, 32, 26), (214, 372, 36, 30), (806, 360, 38, 30),
                                        (902, 328, 46, 36), (1062, 366, 32, 24), (1178, 390, 28, 22),
                                        (1298, 414, 28, 22)]):
        far_group_children.append({
            "id": f"snowcap_{i}", "type": "path", "position": [0, 0], "size": [0, 0],
            "path": snowcap(px, py, w, h), "style": {"fill": "#fff4e3"},
        })
    # a few birds-free texture strokes following the far ridge
    far_group_children.append({
        "id": "far_ridge_light", "type": "path", "position": [0, 0], "size": [0, 0],
        "path": "M -120 500 L -60 470 L 10 410 L 52 442 L 112 386 L 152 424 L 214 372 L 262 416 L 322 392 L 380 448",
        "opacity": 0.36,
        "style": {"strokes": [{"color": "#fff0df", "width": 2.0}]},
    })

    # ------------------------------------------------------------- mid hills
    mid_group_children = [
        # sage ridge on the right with distant pines
        {"id": "hill_sage", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": ("M 470 552 C 560 494, 650 470, 750 486 C 850 502, 930 500, 1020 470 "
                  "C 1120 438, 1230 446, 1340 480 C 1440 510, 1520 508, 1600 498 L 1600 640 L 470 640 Z"),
         "style": {"gradient": {"type": "linear", "from": [0, 438], "to": [0, 620], "stops": [
             {"offset": 0.0, "color": "#93c9b2"}, {"offset": 0.55, "color": "#74b5a4"},
             {"offset": 1.0, "color": "#5a9d95"}]}}},
        {"id": "hill_sage_light", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 520 530 C 600 488, 670 478, 750 492 C 840 506, 920 502, 1010 476",
         "opacity": 0.42,
         "style": {"strokes": [{"color": "#d8f0de", "width": 3.0}]}},
        # terracotta valley
        {"id": "valley", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": ("M -160 650 C -40 570, 90 528, 250 520 C 390 512, 500 540, 620 548 "
                  "C 760 558, 880 528, 1010 530 C 1140 532, 1240 566, 1350 568 C 1440 570, 1520 550, 1600 532 "
                  "L 1600 780 L -160 780 Z"),
         "style": {"gradient": {"type": "linear", "from": [0, 512], "to": [0, 760], "stops": [
             {"offset": 0.0, "color": "#e08e77"}, {"offset": 0.36, "color": "#d37a6c"},
             {"offset": 0.72, "color": "#bd6065"}, {"offset": 1.0, "color": "#9f4a5c"}]}}},
        # contour ribbons on the valley
        {"id": "valley_contour_a", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M -60 600 C 80 556, 230 544, 380 556 C 470 564, 540 584, 610 610",
         "opacity": 0.34,
         "style": {"strokes": [{"color": "#ffc3a4", "width": 3.0}]}},
        {"id": "valley_contour_b", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 1090 580 C 1190 598, 1300 594, 1410 566 C 1470 550, 1520 540, 1580 534",
         "opacity": 0.30,
         "style": {"strokes": [{"color": "#ffc3a4", "width": 3.0}]}},
        # river winding out of the sage hills toward the foreground
        {"id": "river", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": ("M 1086 510 C 1030 528, 972 540, 930 562 C 880 588, 884 618, 822 640 "
                  "C 758 664, 690 678, 642 760 L 802 760 C 824 704, 880 684, 944 656 "
                  "C 1010 628, 1002 600, 1048 582 C 1094 564, 1142 552, 1196 536 Z"),
         "style": {"gradient": {"type": "linear", "from": [0, 520], "to": [0, 740], "stops": [
             {"offset": 0.0, "color": "#e6f6ef"}, {"offset": 0.35, "color": "#b8e4dc"},
             {"offset": 0.72, "color": "#84cfcd"}, {"offset": 1.0, "color": "#63b8c0"}]}}},
        {"id": "river_highlight", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M 1066 520 C 1012 538, 958 550, 914 574 C 868 599, 862 628, 806 650",
         "opacity": 0.75,
         "style": {"strokes": [{"color": "#ffffff", "width": 2.4}]}},
        {"id": "river_ripple_a", "type": "ellipse", "anchor": "center", "position": [962, 608], "size": [34, 7],
         "rotation": -32, "style": {"fill": "rgba(255,255,255,0.55)"},
         "animations": [anim("opacity", "0.45 + 0.35*sin(time*1.6 + 0.5)")]},
        {"id": "river_ripple_b", "type": "ellipse", "anchor": "center", "position": [910, 574], "size": [22, 5],
         "rotation": -30, "style": {"fill": "rgba(255,255,255,0.5)"},
         "animations": [anim("opacity", "0.4 + 0.3*sin(time*1.9 + 2.0)")]},
        {"id": "river_ripple_c", "type": "ellipse", "anchor": "center", "position": [872, 650], "size": [46, 9],
         "rotation": -40, "style": {"fill": "rgba(255,255,255,0.45)"},
         "animations": [anim("opacity", "0.4 + 0.3*sin(time*1.4 + 4.0)")]},
    ]

    def pine(tid, x, base, h, col, col2=None, trunk="#7b4b3a"):
        w = h * 0.40
        objs = [{"id": f"{tid}_trunk", "type": "rect", "position": [x - h * 0.035, base - h * 0.14],
                 "size": [h * 0.07, h * 0.18], "style": {"fill": trunk}}]
        # bottom tier first, then the two upper tiers
        tiers = [(0.08, 0.62, 1.0), (0.28, 0.84, 0.78), (0.47, 1.0, 0.56)]
        for j, (bot_frac, apex_frac, wf) in enumerate(tiers):
            apex_y = base - h * apex_frac
            bot_y = base - h * bot_frac
            half = w * wf
            d = (f"M {x:.1f} {apex_y:.1f} L {x + half:.1f} {bot_y:.1f} "
                 f"L {x + half * 0.42:.1f} {bot_y:.1f} L {x + half * 0.66:.1f} {bot_y + h * 0.055:.1f} "
                 f"L {x - half * 0.66:.1f} {bot_y + h * 0.055:.1f} L {x - half * 0.42:.1f} {bot_y:.1f} "
                 f"L {x - half:.1f} {bot_y:.1f} Z")
            objs.append({"id": f"{tid}_tier_{j}", "type": "path", "position": [0, 0], "size": [0, 0], "path": d,
                         "style": {"fill": col if j != 1 or col2 is None else col2}})
        return objs

    # distant pines along the sage ridge (mid group)
    for i, (tx, tb, th) in enumerate([(636, 490, 38), (668, 486, 52), (704, 484, 42), (748, 490, 56),
                                      (1004, 486, 46), (1038, 480, 58), (1076, 470, 44), (1150, 458, 52),
                                      (1190, 462, 62), (1236, 472, 48), (1296, 482, 56)]):
        mid_group_children += pine(f"dpine_{i}", tx, tb, th, "#3f877c", "#33786f", "#4f7c6b")

    # ---------------------------------------------------------- foreground
    fg_group_children = [
        {"id": "hill_front", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": ("M -180 700 C -20 618, 160 592, 350 610 C 540 628, 700 660, 880 622 "
                  "C 1050 586, 1220 560, 1400 588 C 1480 600, 1540 614, 1600 624 L 1600 800 L -180 800 Z"),
         "style": {"gradient": {"type": "linear", "from": [0, 580], "to": [0, 760], "stops": [
             {"offset": 0.0, "color": "#164c58"}, {"offset": 0.42, "color": "#0e3a49"},
             {"offset": 1.0, "color": "#072633"}]}}},
        {"id": "hill_front_rim", "type": "path", "position": [0, 0], "size": [0, 0],
         "path": "M -160 690 C -10 622, 160 598, 340 614 C 530 630, 700 658, 880 622 C 1050 588, 1220 566, 1390 590",
         "opacity": 0.5,
         "style": {"strokes": [{"color": "#4f8f93", "width": 3.0}]}},
    ]
    # foreground pines on the right
    for i, (tx, tb, th) in enumerate([(1012, 612, 150), (1078, 598, 206), (1148, 584, 168), (1222, 574, 228),
                                      (1288, 580, 184), (1360, 592, 154)]):
        fg_group_children += pine(f"fpine_{i}", tx, tb + 14, th, "#0c313f", "#0a2a38", "#221c33")
    # grass / leaves bottom-left and bottom-right
    for i, (gx, gh, rot) in enumerate([(22, 92, -18), (46, 122, -8), (74, 78, 4), (104, 104, 14),
                                       (138, 70, 24), (1260, 96, -14), (1296, 128, -4), (1332, 84, 12)]):
        fg_group_children.append({
            "id": f"blade_{i}", "type": "path", "position": [gx, 760], "size": [0, 0], "rotation": rot,
            "pivot": [0, 0],
            "path": f"M 0 0 C -16 {-gh * 0.45:.1f}, -12 {-gh * 0.78:.1f}, 6 {-gh:.1f} C 14 {-gh * 0.62:.1f}, 16 {-gh * 0.30:.1f}, 10 0 Z",
            "style": {"fill": "#0a2a38"},
        })
    # tiny hiker standing on the crest, pointing at the plane
    hx, hy = 640, 652
    fg_group_children.append({
        "id": "hiker", "type": "group", "position": [hx, hy], "size": [0, 0], "pivot": [0, -30],
        "children": [
            {"id": "hiker_leg_l", "type": "rounded-rect", "position": [-9, -22], "size": [7, 24], "corner_radius": 3,
             "style": {"fill": "#0c2f3d"}},
            {"id": "hiker_leg_r", "type": "rounded-rect", "position": [2, -22], "size": [7, 24], "corner_radius": 3,
             "style": {"fill": "#0c2f3d"}},
            {"id": "hiker_pack", "type": "rounded-rect", "position": [-22, -54], "size": [13, 28], "corner_radius": 6,
             "style": {"fill": "#f0b24c"}},
            {"id": "hiker_coat", "type": "rounded-rect", "position": [-12, -58], "size": [25, 36], "corner_radius": 9,
             "style": {"fill": "#e2685c"}},
            {"id": "hiker_head", "type": "circle", "anchor": "center", "position": [1, -70], "size": [17, 17],
             "style": {"fill": "#0c2f3d"}},
            {"id": "hiker_arm_l", "type": "rounded-rect", "position": [-17, -52], "size": [6, 24], "corner_radius": 3,
             "rotation": 12, "pivot": [3, 0], "style": {"fill": "#e2685c"}},
            {"id": "hiker_arm_r", "type": "rounded-rect", "position": [10, -56], "size": [6, 27], "corner_radius": 3,
             "rotation": 8, "pivot": [3, 0], "style": {"fill": "#e2685c"},
             "animations": [
                 key("rotation", [(0, 14), (2.2, 14), (3.0, -118), (7.0, -112), (7.9, -118)]),
             ]},
        ],
        "animations": [
            anim("scale", "1.0 + 0.06*sin(time*1.8)"),
            anim("y", f"{hy} + 1.5*sin(time*2.0)"),
        ],
    })
    # fireflies drifting over the foreground
    for i in range(16):
        fx, fy = rng.uniform(120, 1240), rng.uniform(590, 690)
        if 590 < fx < 700:
            fy = rng.uniform(600, 640)
        r = rng.choice([2.2, 2.8, 3.4, 4.2])
        fg_group_children.append({
            "id": f"firefly_{i:02d}", "type": "circle", "anchor": "center",
            "position": [round(fx, 1), round(fy, 1)], "size": [r * 2, r * 2], "blend_mode": "screen",
            "style": {"fill": rng.choice(["#ffe3a0", "#fff3c9", "#ffd27a"])},
            "animations": [
                anim("x", f"{fx:.1f} + {rng.uniform(10, 28):.1f}*sin(time*{rng.uniform(0.4, 0.8):.2f} + {rng.uniform(0, 6.28):.2f})"),
                anim("y", f"{fy:.1f} + {rng.uniform(8, 22):.1f}*sin(time*{rng.uniform(0.35, 0.7):.2f} + {rng.uniform(0, 6.28):.2f})"),
                anim("opacity", f"clamp((time-1.0)/1.0, 0, 1) * clamp(0.25 + 0.75*sin(time*{rng.uniform(1.0, 2.2):.2f} + {rng.uniform(0, 6.28):.2f}), 0, 1)"),
            ],
        })

    # ------------------------------------------------------------- balloon
    balloon = {
        "id": "balloon", "type": "group", "position": [588, 224], "size": [112, 150], "pivot": [56, 70],
        "children": [
            {"id": "balloon_rope_l", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": "M 40 112 L 48 132", "style": {"strokes": [{"color": "#8a5744", "width": 1.4}]}},
            {"id": "balloon_rope_r", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": "M 72 112 L 64 132", "style": {"strokes": [{"color": "#8a5744", "width": 1.4}]}},
            {"id": "balloon_basket", "type": "rounded-rect", "position": [43, 130], "size": [26, 20], "corner_radius": 4,
             "style": {"fill": "#b06442", "stroke": "#7a4433", "stroke_width": 1.6}},
            {"id": "balloon_basket_band", "type": "rect", "position": [43, 136], "size": [26, 4],
             "style": {"fill": "#f0b24c"}},
            {"id": "balloon_env", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": ("M 56 0 C 24 0, 2 28, 6 62 C 10 88, 34 100, 46 114 L 66 114 "
                      "C 78 100, 102 88, 106 62 C 110 28, 88 0, 56 0 Z"),
             "style": {"fill": "#fff4e2", "stroke": "#7a4433", "stroke_width": 2.0}},
            {"id": "balloon_gore_teal", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": ("M 46 2 C 28 6, 12 32, 14 62 C 16 86, 30 100, 44 113 "
                      "C 34 94, 27 76, 27 58 C 27 34, 34 14, 46 2 Z"),
             "style": {"fill": "#4fa39a"}},
            {"id": "balloon_gore_mustard", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": ("M 66 2 C 84 6, 100 32, 98 62 C 96 86, 82 100, 68 113 "
                      "C 78 94, 85 76, 85 58 C 85 34, 78 14, 66 2 Z"),
             "style": {"fill": "#ffc65c"}},
            {"id": "balloon_gore_coral", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": ("M 56 0 C 44 0, 35 30, 37 64 C 39 88, 48 102, 53 114 L 59 114 "
                      "C 64 102, 73 88, 75 64 C 77 30, 68 0, 56 0 Z"),
             "style": {"fill": "#e56a5c"}},
            {"id": "balloon_highlight", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": "M 27 24 C 18 38, 16 54, 19 68", "opacity": 0.55,
             "style": {"strokes": [{"color": "#fff8ec", "width": 3.2}]}},
        ],
        "animations": [
            anim("x", "588 + 64*ease_in_out(clamp(time/8,0,1)) + 6*sin(time*0.8 + 0.5)"),
            anim("y", "232 - 18*ease_in_out(clamp(time/8,0,1)) + 7*sin(time*0.72)"),
            anim("rotation", "-2.0 + 3.0*sin(time*0.55 + 0.4)"),
        ],
    }

    # ------------------------------------------------------- trail + plane
    trail = []
    N_DOTS = 42
    for i in range(N_DOTS):
        s = 0.035 + 0.93 * i / (N_DOTS - 1)
        px, py = plane_point(s)
        t_arrive = 0.8 + 6.0 * s
        r = 2.6 + 1.1 * (i % 3) / 2
        trail.append({
            "id": f"trail_{i:02d}", "type": "circle", "anchor": "center",
            "position": [round(px, 1), round(py, 1)], "size": [round(r * 2, 1), round(r * 2, 1)],
            "style": {"fill": "#fff8e8", "stroke": "#15424f", "stroke_width": 1.3},
            "animations": [
                anim("opacity", f"clamp((time - {t_arrive - 0.04:.3f}) / 0.30, 0, 1) * 0.92"),
                anim("scale", f"0.6 + 0.4*ease_out(clamp((time - {t_arrive - 0.04:.3f}) / 0.28, 0, 1))"),
            ],
        })

    plane = {
        "id": "paper_plane", "type": "group", "position": [90, 520], "size": [0, 0], "pivot": [0, 0],
        "children": [
            {"id": "plane_bottom", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": "M 34 0 L -8 0 L -19 16 Z",
             "style": {"fill": "#ffcf9e", "stroke": NAVY, "stroke_width": 2.0, "join": "round"}},
            {"id": "plane_keel", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": "M -8 0 L -25 8 L -19 16 Z",
             "style": {"fill": "#e2685c", "stroke": NAVY, "stroke_width": 2.0, "join": "round"}},
            {"id": "plane_top", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": "M 34 0 L -21 -21 L -8 0 Z",
             "style": {"fill": "#fffaf0", "stroke": NAVY, "stroke_width": 2.0, "join": "round"}},
            {"id": "plane_fold", "type": "path", "position": [0, 0], "size": [0, 0],
             "path": "M 34 0 L -8 0", "style": {"strokes": [{"color": "rgba(18,63,77,0.65)", "width": 1.6}]}},
        ],
        "animations": [
            anim("x", plane_value_expr("x")),
            anim("y", plane_value_expr("y")),
            anim("rotation", plane_value_expr("heading")),
            anim("opacity", "clamp((time - 0.55)/0.5, 0, 1) * clamp((7.35 - time)/0.5, 0, 1)"),
            anim("scale", "0.95 + 0.05*sin(time*3.0)"),
        ],
    }

    # ---------------------------------------------------------------- type
    type_obs = [
        {"id": "meta_left", "type": "text", "text": "MOTIONRUST  /  SHOWCASE 04", "position": [66, 36], "size": [600, 22],
         "style": {"font": "@mono_bold", "font_size": 12, "color": "#123f4dc7", "letter_spacing": 3.0},
         "animations": [anim("opacity", "clamp((time - 0.25) / 0.7, 0, 1)")]},
        {"id": "meta_right", "type": "text", "text": "YAML  ·  1280 × 720  ·  30 FPS", "position": [680, 36], "size": [534, 22],
         "style": {"font": "@mono", "font_size": 12, "color": "#123f4da3", "letter_spacing": 2.0, "align": "right"},
         "animations": [anim("opacity", "clamp((time - 0.4) / 0.7, 0, 1)")]},
        {"id": "top_rule", "type": "rect", "position": [66, 68], "size": [1148, 1], "pivot": [0, 0.5],
         "style": {"fill": "#123f4d40"},
         "animations": [anim("scale.x", "ease_in_out(clamp((time - 0.3) / 1.2, 0, 1))")]},
        {"id": "kicker", "type": "text", "text": "A  PAPER-CUT  POSTCARD  IN  MOTION", "position": [76, 84], "size": [720, 24],
         "style": {"font": "@mono_bold", "font_size": 12.5, "color": "#c85a4f", "letter_spacing": 3.6},
         "animations": [
             anim("opacity", "clamp((time - 0.45) / 0.7, 0, 1)"),
             anim("x", "76 + 16 * (1 - ease_out(clamp((time - 0.45) / 0.9, 0, 1)))"),
         ]},
        {"id": "title", "type": "text", "text": "Wander", "position": [62, 98], "size": [720, 240],
         "text_reveal": {"mode": "characters", "start": "0.5s", "duration": "1.0s"},
         "style": {"font": "@serif", "font_size": 214, "color": "#0f3543", "letter_spacing": -4.0},
         "animations": [
             anim("y", "136 + 38 * (1 - ease_out(clamp((time - 0.45) / 1.3, 0, 1)))"),
             anim("scale", "1.0 + 0.03*(1 - ease_out(clamp((time - 0.4)/1.6, 0, 1)))"),
         ]},
        {"id": "tagline", "type": "text", "text": "Go slowly. Look up. Let the frame do the rest.", "position": [78, 336], "size": [640, 34],
         "style": {"font": "@grotesk", "font_size": 21, "color": "#274c56e6", "letter_spacing": 0.1},
         "animations": [
             anim("opacity", "clamp((time - 1.55) / 0.7, 0, 1)"),
             anim("x", "92 - 14 * ease_out(clamp((time - 1.55) / 0.9, 0, 1))"),
         ]},
        # bottom editorial caption on the dark foreground
        {"id": "foot_rule", "type": "rect", "position": [76, 676], "size": [1, 30], "style": {"fill": "#ffc65c"},
         "animations": [
             anim("scale.y", "ease_in_out(clamp((time - 1.9) / 0.7, 0, 1))"),
             anim("opacity", "clamp((time - 1.85) / 0.5, 0, 1)"),
         ]},
        {"id": "foot_text", "type": "text", "text": "Mountains, river, balloon and plane — every pixel is vector.", "position": [96, 678], "size": [640, 28],
         "style": {"font": "@grotesk", "font_size": 18, "color": "#fff4e0e0"},
         "animations": [
             anim("opacity", "clamp((time - 1.95) / 0.7, 0, 1)"),
             anim("x", "108 - 12 * ease_out(clamp((time - 1.95) / 0.9, 0, 1))"),
         ]},
        {"id": "foot_right", "type": "text", "text": "FIG. 04  ·  PARALLAX × 4", "position": [876, 678], "size": [328, 24],
         "style": {"font": "@mono", "font_size": 10.5, "color": "#fff4e0a6", "letter_spacing": 2.0, "align": "right"},
         "animations": [anim("opacity", "clamp((time - 2.2) / 0.8, 0, 1)")]},
    ]

    fade_obs = [{
        "id": "fade_cream", "type": "rect", "position": [0, 0], "size": [W, H], "style": {"fill": "#fdf5e2"},
        "animations": [key("opacity", [(0, 1), (0.42, 0), (7.45, 0), (7.95, 1)])],
    }]

    # ------------------------------------------------------------ parallax
    p = "ease_in_out(clamp(time/8, 0, 1))"
    far_group = {"id": "far_group", "type": "group", "position": [0, 0], "size": [0, 0],
                 "children": far_group_children,
                 "animations": [anim("x", f"-2 - 16*{p}"), anim("y", f"4*{p}")]}
    mid_group = {"id": "mid_group", "type": "group", "position": [0, 0], "size": [0, 0],
                 "children": mid_group_children,
                 "animations": [anim("x", f"4 - 38*{p}"), anim("y", f"-3*{p}")]}
    fg_group = {"id": "fg_group", "type": "group", "position": [0, 0], "size": [0, 0],
                "children": fg_group_children,
                "animations": [anim("x", f"10 - 70*{p}"), anim("y", f"4*{p}")]}

    comp = {
        "id": "main", "name": "Wander", "duration": f"{DUR}s", "background": "#fdf5e2",
        "camera": {
            "zoom": 1.0, "target": [620, 350],
            "animate": [
                key("camera.zoom", [(0, 1.018), (1.8, 1.0), (5.4, 1.022), (7.4, 1.034), (8, 1.038)]),
                key("camera.position.x", [(0, -4), (2.0, 0), (8, 5)]),
                key("camera.position.y", [(0, 2), (8, -2)]),
                key("camera.rotation.z", [(0, -0.4), (2.4, 0.0), (8, 0.4)]),
            ],
        },
        "effects": [
            {"type": "chromatic_aberration", "amount": 0.55, "angle_degrees": 0},
            {"type": "vignette", "amount": 0.26, "radius": 0.62, "softness": 0.55},
            {"type": "grain", "amount": 0.020, "seed": 44},
        ],
        "layers": [
            {"id": "base", "order": 0, "objects": base},
            {"id": "sky_objects", "order": 1, "objects": sky_objs + clouds + birds},
            {"id": "far", "order": 2, "objects": [far_group]},
            {"id": "mid", "order": 3, "objects": [mid_group]},
            {"id": "foreground", "order": 4, "objects": [fg_group]},
            {"id": "balloon_layer", "order": 5, "objects": [balloon]},
            {"id": "trail", "order": 6, "objects": trail},
            {"id": "plane_layer", "order": 7, "objects": [plane]},
            {"id": "type", "order": 8, "objects": type_obs},
            {"id": "fades", "order": 20, "objects": fade_obs},
        ],
    }

    doc = {
        "schema": "motionrust/v1", "validation": "strict",
        "project": {
            "name": "Wander — A Paper-Cut Postcard",
            "version": "1.0.0",
            "description": "A warm vector travel poster: four parallax depths, paper-cut mountain ranges with snow caps, a river, pine silhouettes, a hot-air balloon, a paper plane following a two-segment Bezier with a dotted trail and editorial serif type.",
            "settings": {"width": W, "height": H, "fps": 30, "duration": f"{DUR}s", "background": "#fdf5e2"},
        },
        "assets": assets,
        "default_composition": "main",
        "compositions": [comp],
        "timelines": [{
            "id": "film", "name": "Wander (with score)", "duration": f"{DUR}s",
            "work_area": {"start": "0s", "end": f"{DUR}s"},
            "tracks": [
                {"id": "picture", "order": 0, "clips": [
                    {"id": "wander", "composition": "main", "start": "0s", "duration": f"{DUR}s"}]},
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
