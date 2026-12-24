#!/usr/bin/env python3
"""Generate the MotionScript project for the Lumen showcase film.

The film is a single 1280x720 composition built entirely from vector shapes,
gradients, blend modes and procedural motion — no bitmap artwork.
Run: python3 examples/showcase/lumen/generate.py
"""
from __future__ import annotations

import math
from pathlib import Path

import yaml

HERE = Path(__file__).resolve().parent
W, H = 1280, 720
DUR = 8.0


def silk_band(knots, close=True):
    """Return an SVG path for a smooth band through (x, y_center, half_width) knots."""
    n = len(knots)
    top, bot = [], []
    for i, (x, y, hw) in enumerate(knots):
        xp, yp, _ = knots[max(0, i - 1)]
        xn, yn, _ = knots[min(n - 1, i + 1)]
        dx = xn - xp
        m = (yn - yp) / dx if dx else 0.0
        top.append((x, y - hw, m))
        bot.append((x, y + hw, m))

    def chain(pts, reverse=False):
        if reverse:
            pts = pts[::-1]
        out = []
        for (x0, y0, m0), (x1, y1, m1) in zip(pts, pts[1:]):
            dx = (x1 - x0) / 3.0
            out.append((x1, y1, x0 + dx, y0 + m0 * dx, x1 - dx, y1 - m1 * dx))
        return out

    top_segs = chain(top)
    bot_segs = chain(bot, reverse=True)
    d = f"M {top[0][0]:.1f} {top[0][1]:.1f} "
    for x1, y1, c1x, c1y, c2x, c2y in top_segs:
        d += f"C {c1x:.1f} {c1y:.1f}, {c2x:.1f} {c2y:.1f}, {x1:.1f} {y1:.1f} "
    d += f"L {bot[-1][0]:.1f} {bot[-1][1]:.1f} "
    for x1, y1, c1x, c1y, c2x, c2y in bot_segs:
        d += f"C {c1x:.1f} {c1y:.1f}, {c2x:.1f} {c2y:.1f}, {x1:.1f} {y1:.1f} "
    if close:
        d += "Z"
    return d.strip()


def anim(prop, expr):
    return {"property": prop, "start": "0s", "duration": "999s", "expression": expr}


def fade(prop, a, b, t0, t1):
    c = "clamp((time - ({})) / ({}), 0, 1)".format(t0, t1 - t0)
    return anim(prop, f"{a} + ({b} - ({a})) * ease_out({c})")


def key(prop, frames):
    return {"property": prop, "start": "0s", "duration": f"{DUR}s", "keyframes": [
        {"time": f"{t}s", "value": v} for t, v in frames
    ]}


def radial(cx, cy, size, color, inner=0.0, mid=None, **kw):
    stops = [{"offset": inner, "color": color}]
    if mid:
        for off, col in mid:
            stops.append({"offset": off, "color": col})
    stops.append({"offset": 1.0, "color": color[:7] + "00" if len(color) == 7 else color})
    obj = {
        "type": "ellipse",
        "anchor": "center",
        "position": [cx, cy],
        "size": [size, size],
        "blend_mode": "screen",
        "style": {"gradient": {"type": "radial", "center": ["50%", "50%"], "radius": "50%", "stops": stops}},
    }
    obj.update(kw)
    return obj


def build():
    palette = {
        "ink": "#06050d",
        "cream": "#fff4e4",
        "amber": "#ffb067",
        "coral": "#ff6b57",
        "rose": "#ff3f92",
        "violet": "#7a5cff",
        "cyan": "#34d6e8",
    }

    assets = {
        "serif": {"type": "font", "src": "../assets/fonts/InstrumentSerif-Regular.ttf", "preload": True},
        "serif_italic": {"type": "font", "src": "../assets/fonts/InstrumentSerif-Italic.ttf", "preload": True},
        "mono": {"type": "font", "src": "../assets/fonts/SpaceMono-Regular.ttf", "preload": True},
        "mono_bold": {"type": "font", "src": "../assets/fonts/SpaceMono-Bold.ttf", "preload": True},
        "grotesk": {"type": "font", "src": "../assets/fonts/SpaceGrotesk-Medium.ttf", "preload": True},
        "audio": {"type": "audio", "src": "assets/lumen.wav", "preload": False,
                  "metadata": {"role": "music", "fade_in": "0.1", "fade_out": "0.5", "gain_db": "0"}},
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
                        {"offset": 0.0, "color": "#05040b"},
                        {"offset": 0.45, "color": "#0b0920"},
                        {"offset": 0.78, "color": "#1b0922"},
                        {"offset": 1.0, "color": "#0a0717"},
                    ],
                }
            },
        },
        {
            "id": "bg_horizon_glow",
            "type": "rect",
            "position": [0, 430],
            "size": [W, 290],
            "style": {
                "gradient": {
                    "type": "linear", "from": [0, 0], "to": [0, 290],
                    "stops": [
                        {"offset": 0.0, "color": "#ff5b4200"},
                        {"offset": 0.55, "color": "#ff4d3d14"},
                        {"offset": 1.0, "color": "#ff3d7a26"},
                    ],
                }
            },
        },
    ]

    # --------------------------------------------------------- atmosphere
    atmo = []
    atmo_specs = [
        ("glow_sun", 250, 250, 900, "#ff7b3f", [
            anim("x", "190 + 95 * ease_in_out(clamp(time / 8, 0, 1)) + 18*sin(time*0.9)"),
            anim("y", "235 + 40 * sin(time * 0.55)"),
            anim("opacity", "0 + 0.95 * clamp(time / 1.1, 0, 1)"),
        ]),
        ("glow_rose", 660, 360, 860, "#ff2f86", [
            anim("x", "640 - 90 * ease_in_out(clamp(time / 8, 0, 1)) + 24*sin(time*0.7+1)"),
            anim("y", "330 + 50 * sin(time * 0.48 + 2)"),
            anim("opacity", "0 + 0.62 * clamp((time - 0.2) / 1.4, 0, 1)"),
        ]),
        ("glow_violet", 900, 300, 900, "#4d4dff", [
            anim("x", "960 - 70 * sin(time * 0.42)"),
            anim("y", "310 + 40 * cos(time * 0.6)"),
            anim("opacity", "0 + 0.72 * clamp((time - 0.1) / 1.2, 0, 1)"),
        ]),
        ("glow_cyan", 1080, 580, 780, "#19c8d8", [
            anim("x", "1090 + 40 * sin(time * 0.5 + 1)"),
            anim("y", "590 + 30 * sin(time * 0.7)"),
            anim("opacity", "0 + 0.50 * clamp((time - 0.4) / 1.4, 0, 1)"),
        ]),
    ]
    for oid, cx, cy, size, color, anims in atmo_specs:
        o = radial(cx, cy, size, color, opacity=1.0, blend_mode="screen")
        o["id"] = oid
        # smooth falloff: colour -> 55% -> fully transparent
        stops = [
            {"offset": 0.0, "color": color + "f2"},
            {"offset": 0.42, "color": color + "73"},
            {"offset": 0.78, "color": color + "1f"},
            {"offset": 1.0, "color": color + "00"},
        ]
        o["style"]["gradient"]["stops"] = stops
        o["animations"] = anims
        atmo.append(o)

    # ------------------------------------------------------------- ribbons
    # Silky bands of light sweeping across the frame. Each is a closed filled
    # path with a transparent -> light -> transparent gradient, screened on.
    ribbons = []
    ribbon_specs = [
        # id, y, x-drift expr, rotation expr, colors, scale, phase
        ("silk_amber", 118, "-210 + 26*sin(time*0.55)", "-9 + 5.5*sin(time*0.42 + 0.3)", ("#ff9a4d", "#ffe2bd", "#ff5d4a"), 1.05, 0),
        ("silk_rose", 236, "-170 - 24*sin(time*0.5 + 0.8)", "7 + 4.5*sin(time*0.37 + 1.6)", ("#ff3f92", "#ffd0e4", "#a34bff"), 0.95, 1),
        ("silk_violet", 352, "-260 + 20*sin(time*0.47 + 2.1)", "-4 + 6.0*sin(time*0.31 + 0.9)", ("#5b5cff", "#c9d2ff", "#2ed9e6"), 1.08, 2),
        ("silk_cyan", 466, "-190 - 18*sin(time*0.52 + 1.2)", "5 + 4.0*sin(time*0.4 + 2.4)", ("#1fc9d8", "#d6fbff", "#5661ff"), 0.88, 3),
        ("silk_ember", 548, "-230 + 22*sin(time*0.44 + 0.2)", "-6 + 4.8*sin(time*0.33 + 1.1)", ("#ff7247", "#ffe9d0", "#ff3f92"), 0.82, 4),
    ]
    for i, (oid, y, xexpr, rot, (c1, cm, c2), sc, ph) in enumerate(ribbon_specs):
        knots = [
            (-120, 150, 18 + 8 * math.sin(ph + 0.2)),
            (180, 128 - 26 * math.sin(ph + 0.8), 30),
            (500, 156 + 22 * math.cos(ph + 0.4), 34 + 6 * math.sin(ph)),
            (820, 122 - 30 * math.sin(ph + 1.6), 30),
            (1140, 154 + 24 * math.sin(ph + 2.2), 36),
            (1420, 132, 26),
            (1720, 148, 14),
        ]
        ribbons.append({
            "id": oid,
            "type": "path",
            "position": [-140, y],
            "size": [1720, 300],
            "pivot": [860, 150],
            "rotation": 0,
            "opacity": 0.0,
            "blend_mode": "screen",
            "path": silk_band(knots),
            "style": {
                "gradient": {
                    "type": "linear", "from": [0, 0], "to": [0, 300],
                    "stops": [
                        {"offset": 0.0, "color": c1 + "00"},
                        {"offset": 0.28, "color": c1 + "8c"},
                        {"offset": 0.48, "color": cm + "b8"},
                        {"offset": 0.62, "color": c2 + "66"},
                        {"offset": 0.82, "color": c2 + "24"},
                        {"offset": 1.0, "color": c2 + "00"},
                    ],
                }
            },
            "animations": [
                anim("x", xexpr),
                anim("y", f"{y} + 16*sin(time*0.62 + {ph * 1.3:.2f})"),
                anim("rotation", rot),
                anim("scale.y", f"{sc} + 0.12*sin(time*0.8 + {ph:.2f})"),
                anim("opacity", f"clamp(time / 1.3, 0, 1) * {[0.62, 0.56, 0.54, 0.46, 0.40][i]:.2f}"),
            ],
        })

    # --------------------------------------------------------------- dust
    import random
    rng = random.Random(41)
    dust = []
    for i in range(26):
        x = rng.uniform(40, 1240)
        y = rng.uniform(70, 650)
        r = rng.choice([1.6, 1.8, 2.2, 2.6, 3.2])
        dust.append({
            "id": f"mote_{i:02d}",
            "type": "circle",
            "anchor": "center",
            "position": [round(x, 1), round(y, 1)],
            "size": [r * 2, r * 2],
            "blend_mode": "screen",
            "style": {"fill": rng.choice(["#ffe9cf", "#ffc9ad", "#d7e6ff", "#ffd9ec"])},
            "animations": [
                anim("x", f"{x:.1f} + {rng.uniform(10, 26):.1f} * sin(time*{rng.uniform(0.22, 0.5):.2f} + {rng.uniform(0, 6.28):.2f})"),
                anim("y", f"{y:.1f} + {rng.uniform(8, 22):.1f} * sin(time*{rng.uniform(0.2, 0.42):.2f} + {rng.uniform(0, 6.28):.2f})"),
                anim("opacity", f"clamp(time/1.2, 0, 1) * ({rng.uniform(0.25, 0.75):.2f} + 0.25*sin(time*{rng.uniform(0.7, 1.6):.2f} + {rng.uniform(0, 6.28):.2f}))"),
            ],
        })

    # --------------------------------------------------------- centrepiece
    # The "eclipse jewel": a luminous gradient orb wrapped by an orbiting halo.
    OX, OY = 942, 328
    jewel = []

    # halo glow
    halo_glow = radial(OX, OY, 760, "#ff8f55", blend_mode="screen", opacity=0.75)
    halo_glow["id"] = "halo_glow"
    halo_glow["style"]["gradient"]["stops"] = [
        {"offset": 0.0, "color": "#ff9d5cf2"},
        {"offset": 0.28, "color": "#ff74429c"},
        {"offset": 0.58, "color": "#ff4f7a3d"},
        {"offset": 1.0, "color": "#ff4f7a00"},
    ]
    halo_glow["animations"] = [
        anim("scale", "0.92 + 0.10 * sin(time * 0.75) + 0.08*clamp(time/2,0,1)"),
        anim("opacity", "clamp((time - 0.25) / 1.0, 0, 1) * (0.68 + 0.08*sin(time*1.1))"),
    ]
    jewel.append(halo_glow)

    # back orbit rings (rotated ellipses with layered translucent strokes)
    orbit_group = {
        "id": "orbit_group",
        "type": "group",
        "position": [OX, OY],
        "size": [0, 0],
        "pivot": [0, 0],
        "rotation": -24,
        "animations": [
            key("rotation", [(0, -31), (2.0, -22), (5.2, -17), (8.0, -10)]),
            anim("y", f"{OY} + 7*sin(time*0.9 + 0.4)"),
        ],
        "children": [
            {
                "id": "orbit_outer",
                "type": "ellipse",
                "anchor": "center",
                "position": [0, 0],
                "size": [584, 124],
                "rotation": 0,
                "style": {
                    "strokes": [
                        {"color": "rgba(255,170,110,0.10)", "width": 16},
                        {"color": "rgba(255,190,140,0.22)", "width": 6},
                        {"color": "rgba(255,236,210,0.80)", "width": 1.6},
                    ]
                },
                "animations": [anim("opacity", "clamp((time - 0.35) / 1.1, 0, 1)")],
            },
            {
                "id": "orbit_inner",
                "type": "ellipse",
                "anchor": "center",
                "position": [0, 0],
                "size": [504, 44],
                "rotation": 0,
                "opacity": 0.65,
                "style": {
                    "strokes": [
                        {"color": "rgba(120,150,255,0.12)", "width": 12},
                        {"color": "rgba(190,205,255,0.55)", "width": 1.2},
                    ]
                },
                "animations": [anim("opacity", "0.65 * clamp((time - 0.6) / 1.0, 0, 1)")],
            },
        ],
    }
    # NOTE: group children are positioned in the group's local space. The group
    # itself sits at [OX, OY]; rotating it rotates the orbit around the jewel.
    jewel.append(orbit_group)

    # satellite on the outer orbit (kept outside the rotating group so its
    # position is explicit): follows the tilted ellipse in world space.
    sat_a, sat_b, sat_ang = 292.0, 62.0, math.radians(-24)

    def sat_xy(t_deg):
        a = math.radians(t_deg) + sat_ang
        # point on ellipse rotated by sat_ang around (OX, OY)
        ex, ey = sat_a * math.cos(math.radians(t_deg)), sat_b * math.sin(math.radians(t_deg))
        return OX + ex * math.cos(sat_ang) - ey * math.sin(sat_ang), OY + ex * math.sin(sat_ang) + ey * math.cos(sat_ang)

    sx0, sy0 = sat_xy(205)
    jewel.append({
        "id": "sat_halo",
        "type": "circle",
        "anchor": "center",
        "position": [round(sx0, 1), 140],
        "size": [64, 64],
        "blend_mode": "screen",
        "style": {
            "gradient": {
                "type": "radial", "center": ["50%", "50%"], "radius": "50%",
                "stops": [
                    {"offset": 0.0, "color": "#fff3d6"},
                    {"offset": 0.16, "color": "#ffc27d"},
                    {"offset": 0.36, "color": "#ff7a5c66"},
                    {"offset": 1.0, "color": "#ff4f6b00"},
                ],
            }
        },
        "animations": [
            anim("x", f"{OX} + 292*cos(rad(205 + 155*clamp(time/8,0,1)))*cos(rad(-31 + 21*ease_in_out(clamp(time/8,0,1)))) - 62*sin(rad(205 + 155*clamp(time/8,0,1)))*sin(rad(-31 + 21*ease_in_out(clamp(time/8,0,1))))"),
            anim("y", f"{OY} + 7*sin(time*0.9+0.4) + 292*cos(rad(205 + 155*clamp(time/8,0,1)))*sin(rad(-31 + 21*ease_in_out(clamp(time/8,0,1)))) + 62*sin(rad(205 + 155*clamp(time/8,0,1)))*cos(rad(-31 + 21*ease_in_out(clamp(time/8,0,1))))"),
            anim("opacity", "clamp((time - 0.8) / 0.8, 0, 1) * (0.80 + 0.20*sin(time*5))"),
        ],
    })

    # eye / lens halo: thin luminous ring rendered with a radial gradient.
    ring_halo = {
        "id": "halo_ring_wide",
        "type": "ellipse",
        "anchor": "center",
        "position": [OX, OY],
        "size": [470, 470],
        "blend_mode": "screen",
        "style": {
            "gradient": {
                "type": "radial", "center": ["50%", "50%"], "radius": "50%",
                "stops": [
                    {"offset": 0.0, "color": "#ffffff00"},
                    {"offset": 0.60, "color": "#ffb36b00"},
                    {"offset": 0.70, "color": "#ffb36b33"},
                    {"offset": 0.80, "color": "#ffe4bd7a"},
                    {"offset": 0.83, "color": "#ffb576cc"},
                    {"offset": 0.87, "color": "#ff7a5a66"},
                    {"offset": 0.94, "color": "#ff7a5a14"},
                    {"offset": 1.0, "color": "#ff7a5a00"},
                ],
            }
        },
        "animations": [
            anim("scale", "0.86 + 0.06*ease_out(clamp(time/1.6,0,1)) + 0.015*sin(time*1.4)"),
            anim("opacity", "clamp((time - 0.35) / 1.0, 0, 1)"),
            anim("rotation", "time * 2.0"),
        ],
    }
    # a rotating, off-centre inner ring gives the halo a living, lens-like feel
    ring_halo["style"]["gradient"]["radius"] = "50%"
    jewel.append(ring_halo)

    # The orb itself: off-centre radial gradient for a glassy 3D feel.
    orb = {
        "id": "orb",
        "type": "circle",
        "anchor": "center",
        "position": [OX, OY],
        "size": [306, 306],
        "style": {
            "gradient": {
                "type": "radial", "center": ["34%", "28%"], "radius": "74%",
                "stops": [
                    {"offset": 0.0, "color": "#fff6e6"},
                    {"offset": 0.10, "color": "#ffd59a"},
                    {"offset": 0.24, "color": "#ff9b62"},
                    {"offset": 0.43, "color": "#ff4f6f"},
                    {"offset": 0.64, "color": "#9a3fe0"},
                    {"offset": 0.83, "color": "#37207a"},
                    {"offset": 1.0, "color": "#0c0820"},
                ],
            }
        },
        "animations": [
            anim("scale", "0.62 + 0.38 * ease_out(clamp((time - 0.15) / 1.25, 0, 1)) + 0.018*sin(time*1.3)"),
            anim("y", f"{OY} + 7*sin(time*0.9 + 0.4)"),
        ],
    }
    jewel.append(orb)

    # crisp top-left specular highlight
    spec = {
        "id": "orb_spec",
        "type": "ellipse",
        "anchor": "center",
        "position": [OX - 54, OY - 62],
        "size": [108, 44],
        "rotation": -38,
        "blend_mode": "screen",
        "style": {
            "gradient": {
                "type": "linear", "from": [0, 0], "to": [108, 0],
                "stops": [
                    {"offset": 0.0, "color": "#ffffff00"},
                    {"offset": 0.45, "color": "#fffaf0d9"},
                    {"offset": 1.0, "color": "#ffffff00"},
                ],
            }
        },
        "animations": [
            anim("opacity", "0.0 + 0.85 * ease_out(clamp((time - 0.9) / 0.8, 0, 1))"),
        ],
    }
    jewel.append(spec)

    # front half of the orbit that passes across the face of the orb
    jewel.append({
        "id": "orbit_front",
        "type": "path",
        "position": [OX, OY],
        "size": [0, 0],
        "pivot": [0, 0],
        "rotation": 0,
        "path": "M -292 46 C -246 112, -84 136, 76 102 C 160 84, 238 46, 284 -12",
        "opacity": 0.0,
        "style": {
            "strokes": [
                {"color": "rgba(255,170,110,0.10)", "width": 14},
                {"color": "rgba(255,210,160,0.20)", "width": 5},
                {"color": "rgba(255,240,220,0.72)", "width": 1.5},
            ]
        },
        "animations": [
            anim("rotation", "-31 + 21*ease_in_out(clamp(time/8,0,1)) + 5*sin(time*0.9)"),
            anim("y", f"{OY} + 7*sin(time*0.9 + 0.4)"),
            anim("opacity", "clamp((time - 0.7) / 1.0, 0, 1)"),
        ],
    })

    # ---------------------------------------------------------------- type
    type_obs = [
        {
            "id": "meta_left",
            "type": "text",
            "text": "MOTIONRUST  /  SHOWCASE 01",
            "position": [66, 42],
            "size": [600, 24],
            "style": {"font": "@mono_bold", "font_size": 13, "color": "#fff4e4cc", "letter_spacing": 3.2},
            "animations": [anim("opacity", "clamp((time - 0.25) / 0.7, 0, 1)")],
        },
        {
            "id": "meta_right",
            "type": "text",
            "text": "H.264  ·  1280 × 720  ·  30 FPS",
            "position": [680, 42],
            "size": [534, 24],
            "style": {"font": "@mono", "font_size": 13, "color": "#fff4e49e", "letter_spacing": 2.0, "align": "right"},
            "animations": [anim("opacity", "clamp((time - 0.4) / 0.7, 0, 1)")],
        },
        {
            "id": "top_rule",
            "type": "rect",
            "position": [66, 76],
            "size": [1148, 1],
            "pivot": [0, 0.5],
            "style": {"fill": "#fff4e438"},
            "animations": [anim("scale.x", "ease_in_out(clamp((time - 0.3) / 1.2, 0, 1))")],
        },
        {
            "id": "kicker",
            "type": "text",
            "text": "A  STUDY  IN  LIGHT  &  MOTION",
            "position": [82, 170],
            "size": [620, 26],
            "style": {"font": "@mono_bold", "font_size": 14, "color": "#ffc48f", "letter_spacing": 4.2},
            "animations": [
                anim("opacity", "clamp((time - 0.55) / 0.7, 0, 1)"),
                anim("x", "82 + 18 * (1 - ease_out(clamp((time - 0.55) / 0.9, 0, 1)))"),
            ],
        },
        {
            "id": "title",
            "type": "text",
            "text": "Lumen",
            "position": [68, 182],
            "size": [800, 320],
            "text_reveal": {"mode": "characters", "start": "0.55s", "duration": "1.05s"},
            "style": {"font": "@serif", "font_size": 292, "color": "#fff4e4", "letter_spacing": -5.0},
            "animations": [
                anim("y", "218 + 46 * (1 - ease_out(clamp((time - 0.5) / 1.3, 0, 1)))"),
                anim("scale", "1.0 + 0.035 * (1 - ease_out(clamp((time - 0.4) / 1.6, 0, 1)))"),
            ],
        },
        {
            "id": "title_ghost",
            "type": "text",
            "text": "Lumen",
            "position": [68, 182],
            "size": [800, 320],
            "opacity": 0.0,
            "blend_mode": "screen",
            "style": {"font": "@serif", "font_size": 292, "color": "#ff7a5a", "letter_spacing": -5.0},
            "animations": [
                anim("x", "68 + 10*sin(time*0.7) + 6"),
                anim("y", "218 + 46 * (1 - ease_out(clamp((time - 0.5) / 1.3, 0, 1))) + 6*cos(time*0.6)"),
                anim("opacity", "0.0 + 0.28 * ease_out(clamp((time - 1.0) / 1.0, 0, 1))"),
            ],
        },
        {
            "id": "title_italic",
            "type": "text",
            "text": "in motion",
            "position": [640, 452],
            "size": [560, 150],
            "style": {"font": "@serif_italic", "font_size": 118, "color": "#ffe1c4", "letter_spacing": -1.0},
            "animations": [
                anim("x", "674 - 34 * ease_out(clamp((time - 1.05) / 1.1, 0, 1))"),
                anim("y", "486 - 34 * ease_out(clamp((time - 1.05) / 1.1, 0, 1))"),
                anim("opacity", "clamp((time - 1.05) / 0.65, 0, 1)"),
            ],
        },
        {
            "id": "desc_rule",
            "type": "rect",
            "position": [82, 566],
            "size": [1, 52],
            "style": {"fill": "#ffb067"},
            "animations": [
                anim("scale.y", "ease_in_out(clamp((time - 1.45) / 0.8, 0, 1))"),
                anim("opacity", "clamp((time - 1.4) / 0.5, 0, 1)"),
            ],
        },
        {
            "id": "desc_line1",
            "type": "text",
            "text": "One YAML file. Gradients, blend modes, light and",
            "position": [104, 562],
            "size": [760, 30],
            "style": {"font": "@grotesk", "font_size": 21, "color": "#fff4e4db", "letter_spacing": 0.1},
            "animations": [
                anim("opacity", "clamp((time - 1.55) / 0.7, 0, 1)"),
                anim("x", "120 - 16 * ease_out(clamp((time - 1.55) / 0.9, 0, 1))"),
            ],
        },
        {
            "id": "desc_line2",
            "type": "text",
            "text": "procedural curves — rendered on the CPU, no GPU.",
            "position": [104, 589],
            "size": [760, 30],
            "style": {"font": "@grotesk", "font_size": 21, "color": "#fff4e4a8", "letter_spacing": 0.1},
            "animations": [
                anim("opacity", "clamp((time - 1.7) / 0.7, 0, 1)"),
                anim("x", "120 - 16 * ease_out(clamp((time - 1.7) / 0.9, 0, 1))"),
            ],
        },
    ]

    # --------------------------------------------------------------- fades
    fade_obs = [
        {
            "id": "fade_black",
            "type": "rect",
            "position": [0, 0],
            "size": [W, H],
            "style": {"fill": "#04030a"},
            "animations": [
                key("opacity", [(0, 1), (0.55, 0), (7.35, 0), (7.95, 1)]),
            ],
        }
    ]

    comp = {
        "id": "main",
        "name": "Lumen",
        "duration": f"{DUR}s",
        "background": "#06050d",
        "camera": {
            "zoom": 1.0,
            "target": [W / 2, H / 2],
            "animate": [
                key("camera.zoom", [(0, 1.025), (1.8, 1.0), (5.4, 1.028), (7.2, 1.04), (8, 1.045)]),
                key("camera.position.x", [(0, -5), (2.2, 0), (5.4, 4), (8, 9)]),
                key("camera.position.y", [(0, 3), (8, -5)]),
                key("camera.rotation.z", [(0, -0.7), (2.4, -0.1), (5.4, 0.25), (8, 0.7)]),
            ],
        },
        "effects": [
            {"type": "chromatic_aberration", "amount": 1.15, "angle_degrees": 0},
            {"type": "vignette", "amount": 0.40, "radius": 0.56, "softness": 0.55},
            {"type": "grain", "amount": 0.034, "seed": 41},
        ],
        "layers": [
            {"id": "base", "name": "Base", "order": 0, "objects": base},
            {"id": "atmosphere", "name": "Atmosphere", "order": 1, "objects": atmo},
            {"id": "ribbons", "name": "Light silk", "order": 2, "objects": ribbons},
            {"id": "dust", "name": "Dust", "order": 3, "objects": dust},
            {"id": "jewel", "name": "Eclipse jewel", "order": 4, "objects": jewel},
            {"id": "type", "name": "Typography", "order": 5, "objects": type_obs},
            {"id": "fades", "name": "Fades", "order": 9, "objects": fade_obs},
        ],
    }

    doc = {
        "schema": "motionrust/v1",
        "validation": "strict",
        "project": {
            "name": "Lumen — A Study in Light & Motion",
            "version": "1.0.0",
            "description": "Editorial light study: gradient silk ribbons, a luminous eclipse jewel, serif typography and a slow camera push — all procedural YAML.",
            "settings": {"width": W, "height": H, "fps": 30, "duration": f"{DUR}s", "background": palette["ink"]},
        },
        "assets": assets,
        "default_composition": "main",
        "compositions": [comp],
        "timelines": [
            {
                "id": "film",
                "name": "Lumen (with score)",
                "duration": f"{DUR}s",
                "work_area": {"start": "0s", "end": f"{DUR}s"},
                "tracks": [
                    {"id": "picture", "order": 0, "clips": [
                        {"id": "lumen", "composition": "main", "start": "0s", "duration": f"{DUR}s"}
                    ]},
                    {"id": "music", "order": 1, "clips": [
                        {"id": "score", "asset": "audio", "start": "0s", "duration": f"{DUR}s"}
                    ]},
                ],
            }
        ],
        "default_timeline": "film",
    }
    return doc


def main():
    doc = build()
    out = HERE / "video.yaml"
    out.write_text(
        "# Generated by generate.py — edit the generator, not this file.\n"
        + yaml.safe_dump(doc, sort_keys=False, allow_unicode=True, width=1000)
    )
    print(f"wrote {out} ({out.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
