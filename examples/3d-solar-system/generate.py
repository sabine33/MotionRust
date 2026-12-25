import yaml, sys, os

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "video.yaml")
W, H, FPS = 1280, 720, 30

class NoAliasDumper(yaml.SafeDumper):
    def ignore_aliases(self, data):
        return True

def anim(prop, expr, duration="10s"):
    return {"property": prop, "expression": expr, "start": "0s", "duration": duration}

def orbit_expr(radius, speed, phase, add=""):
    base_x = f"{radius} * cos({speed} * time + {phase})"
    base_z = f"{radius} * sin({speed} * time + {phase})"
    return f"{base_x} + {add}" if add else base_x, f"{base_z} + {add}" if add else base_z

def mesh_obj(id, radius, material, orbit=None, spin=0.0, tilt=None, dur="10s", seg=48, rings=24, position=None):
    obj = {
        "id": id,
        "type": "mesh",
        "position": position if position is not None else [0, 0, 0],
        "mesh": {
            "primitive": "sphere",
            "radius": radius,
            "segments": seg,
            "rings": rings,
            "material": material,
        },
    }
    if tilt:
        obj["rotation"] = list(tilt)
    anims = []
    if orbit is not None:
        r, speed, phase = orbit
        ex, ez = orbit_expr(r, speed, phase)
        anims.append(anim("position.x", ex, dur))
        anims.append(anim("position.z", ez, dur))
    if spin:
        anims.append(anim("rotation.y", f"{spin} * time", dur))
    if anims:
        obj["animations"] = anims
    return obj

def orbit_ring(id, radius, color="#6f8fd0", opacity=0.28, emissive="#6f8fd0", strength=0.32):
    return {
        "id": id,
        "type": "mesh",
        "position": [0, -0.15, 0],
        "mesh": {
            "primitive": "ring",
            "inner_radius": round(radius - 0.5, 2),
            "outer_radius": round(radius + 0.5, 2),
            "segments": 220,
            "material": {
                "color": color,
                "emissive": emissive,
                "emissive_strength": strength,
                "opacity": opacity,
                "double_sided": True,
                "specular": 0.0,
                "roughness": 0.9,
            },
        },
    }

def text_obj(id, text, x, y, size, font_size, color, fade=None, letter_spacing=None, align=None, weight_alpha=True, dur="10s"):
    obj = {
        "id": id,
        "type": "text",
        "text": text,
        "position": [x, y],
        "size": size,
        "style": {
            "font": "@display",
            "font_size": font_size,
            "color": color,
        },
    }
    if letter_spacing is not None:
        obj["style"]["letter_spacing"] = letter_spacing
    if align:
        obj["style"]["align"] = align
    if fade is not None:
        start, inn, out = fade
        expr = f"clamp((time - {start}) / {inn}, 0, 1)"
        if out is not None:
            expr += f" * clamp(({dur[:-1]} - time) / {out}, 0, 1)"
        obj["animations"] = [{"property": "opacity", "start": "0s", "duration": "999s", "expression": expr}]
    return obj

def project_shell():
    return {
        "schema": "motionrust/v1",
        "validation": "strict",
        "project": {
            "name": "Solar System — Native 3D in MotionScript",
            "version": "1.0.0",
            "description": "A fully procedural 3D solar system: native CPU mesh rendering, procedural planet surfaces, point-light sun, Saturn's rings, moons, starfield, bloom and filmic tone mapping — all from one MotionScript file.",
            "author": "MotionRust",
            "tags": ["3d", "solar-system", "science", "native-renderer"],
            "settings": {
                "width": W,
                "height": H,
                "fps": FPS,
                "duration": "10s",
                "background": "#01020a",
            },
        },
        "assets": {
            "display": {"type": "font", "src": "assets/DejaVuSans-Bold.ttf", "preload": True},
        },
        "default_composition": "solar_system",
    }

# ---------------------------------------------------------------------------
# Main overview composition
# ---------------------------------------------------------------------------
def solar_system_comp():
    dur = "10s"
    # Visual solar system: compressed orbits + enlarged planets for legibility.
    orbits = {
        "mercury": (54, 0.85, 0.3),
        "venus": (72, 0.62, 1.6),
        "earth": (94, 0.48, 0.9),
        "mars": (118, 0.36, 3.4),
        "jupiter": (160, 0.22, 5.0),
        "saturn": (202, 0.16, 2.4),
        "uranus": (238, 0.115, 0.2),
        "neptune": (268, 0.085, 4.1),
    }
    objects = [
        {"id": "ambient", "type": "light", "light": {"kind": "ambient", "color": "#5a74b8", "intensity": 0.19}},
        {"id": "sun_light", "type": "light", "position": [0, 0, 0], "light": {"kind": "point", "color": "#fff0d2", "intensity": 2.5, "range": 0}},
        mesh_obj("sun", 26, {
            "pattern": "sun",
            "color": "#ffd47a",
            "color2": "#ff6b12",
            "color3": "#fff2c8",
            "scale": 1.15,
            "emissive_strength": 1.65,
            "atmosphere": "#ff9a3c",
            "atmosphere_strength": 0.3,
            "seed": 11,
        }, spin=5.0, dur=dur, seg=64, rings=32),
        # Orbit guides.
        orbit_ring("orbit_mercury", 54),
        orbit_ring("orbit_venus", 72),
        orbit_ring("orbit_earth", 94),
        orbit_ring("orbit_mars", 118),
        orbit_ring("orbit_jupiter", 160),
        orbit_ring("orbit_saturn", 202),
        orbit_ring("orbit_uranus", 238),
        orbit_ring("orbit_neptune", 268),
        # Mercury.
        mesh_obj("mercury", 4.4, {
            "pattern": "rock", "color": "#b8ae9f", "color2": "#6a635a", "color3": "#e6dccb",
            "scale": 1.5, "roughness": 0.85, "specular": 0.08, "seed": 2,
        }, orbit=orbits["mercury"], spin=16, dur=dur, seg=36, rings=18),
        # Venus.
        mesh_obj("venus", 7.0, {
            "pattern": "bands", "color": "#f0cd8a", "color2": "#c58a42", "color3": "#fff2cf",
            "bands": 6, "turbulence": 1.1, "scale": 1.5, "roughness": 0.55, "specular": 0.2,
            "atmosphere": "#ffd9a8", "atmosphere_strength": 0.3, "seed": 7,
        }, orbit=orbits["venus"], spin=7, dur=dur, seg=40, rings=20),
        # Earth + Moon.
        mesh_obj("earth", 7.4, {
            "pattern": "earth", "color": "#0d3f8f", "color2": "#2f8a4a", "color3": "#f2f8ff",
            "scale": 1.0, "roughness": 0.45, "specular": 0.55, "atmosphere": "#4ea3ff",
            "atmosphere_strength": 1.0, "seed": 4,
        }, orbit=orbits["earth"], spin=24, dur=dur, seg=64, rings=32),
        mesh_obj("moon", 2.0, {
            "pattern": "rock", "color": "#cbc6bd", "color2": "#74706a", "color3": "#f0ede6",
            "scale": 1.7, "roughness": 0.9, "specular": 0.05, "seed": 9,
        }, spin=10, dur=dur, seg=28, rings=14),
        # Mars.
        mesh_obj("mars", 5.5, {
            "pattern": "mars", "color": "#c2552e", "color2": "#5a2a1a", "color3": "#f2eee8",
            "scale": 1.15, "roughness": 0.8, "specular": 0.12, "seed": 6,
        }, orbit=orbits["mars"], spin=17, dur=dur, seg=40, rings=20),
        # Jupiter + great red spot + moons.
        mesh_obj("jupiter", 18.0, {
            "pattern": "bands", "color": "#d9b98c", "color2": "#9c6b46", "color3": "#f1e0c0",
            "spot_color": "#a83b24", "spot_radius": 9.0, "spot_lat": -22.0, "spot_lon": 215.0,
            "bands": 11, "turbulence": 0.85, "scale": 1.0, "roughness": 0.78, "specular": 0.15,
            "seed": 5,
        }, orbit=orbits["jupiter"], spin=30, dur=dur, seg=64, rings=32),
        # Saturn + rings.
        mesh_obj("saturn", 15.0, {
            "pattern": "bands", "color": "#e2c99d", "color2": "#b08a5c", "color3": "#f6e9c9",
            "bands": 10, "turbulence": 0.5, "scale": 1.2, "roughness": 0.75, "specular": 0.15,
            "seed": 8,
        }, orbit=orbits["saturn"], spin=26, tilt=[32, 0, 14], dur=dur, seg=64, rings=32),
        # Uranus (tipped on its side).
        mesh_obj("uranus", 11.0, {
            "pattern": "bands", "color": "#a9dfe8", "color2": "#7cc4d4", "color3": "#e0f7f8",
            "bands": 7, "turbulence": 0.35, "scale": 1.3, "roughness": 0.55, "specular": 0.2,
            "atmosphere": "#bff0ff", "atmosphere_strength": 0.35, "seed": 12,
        }, orbit=orbits["uranus"], spin=14, tilt=[97, 0, 12], dur=dur, seg=48, rings=24),
        # Neptune.
        mesh_obj("neptune", 10.4, {
            "pattern": "bands", "color": "#3f6ed8", "color2": "#25479e", "color3": "#9bb8ff",
            "spot_color": "#16276e", "spot_radius": 6.0, "spot_lat": -25.0, "spot_lon": 120.0,
            "bands": 8, "turbulence": 0.45, "scale": 1.25, "roughness": 0.5, "specular": 0.22,
            "atmosphere": "#6f9cff", "atmosphere_strength": 0.45, "seed": 14,
        }, orbit=orbits["neptune"], spin=15, dur=dur, seg=48, rings=24),
    ]

    # Earth's Moon orbits Earth.
    eR, eS, eP = orbits["earth"]
    mR, mS, mP = 14.0, 2.6, 1.2
    moon = objects[[o["id"] for o in objects].index("moon")]
    moon["animations"] = [
        anim("position.x", f"{eR} * cos({eS} * time + {eP}) + {mR} * cos({mS} * time + {mP})", dur),
        anim("position.z", f"{eR} * sin({eS} * time + {eP}) + {mR} * sin({mS} * time + {mP})", dur),
        anim("rotation.y", "10 * time", dur),
    ]

    # Saturn ring (tilted with the planet) follows Saturn's orbit.
    sR, sS, sP = orbits["saturn"]
    ring = {
        "id": "saturn_rings",
        "type": "mesh",
        "position": [0, 0, 0],
        "rotation": [32, 0, 14],
        "mesh": {
            "primitive": "ring",
            "inner_radius": 20.0,
            "outer_radius": 33.0,
            "segments": 192,
            "material": {
                "pattern": "rings",
                "color": "#d8c6a2",
                "color2": "#b89c70",
                "color3": "#f6ead0",
                "scale": 1.0,
                "roughness": 0.9,
                "specular": 0.03,
                "double_sided": True,
                "seed": 21,
            },
        },
        "animations": [
            anim("position.x", f"{sR} * cos({sS} * time + {sP})", dur),
            anim("position.z", f"{sR} * sin({sS} * time + {sP})", dur),
        ],
    }
    objects.append(ring)

    # Jupiter's four Galilean moons.
    jR, jS, jP = orbits["jupiter"]
    for mid, mr, oR, oS, oP, spin in [
        ("io", 1.5, 26.0, 2.4, 0.4, 9),
        ("europa", 1.35, 32.0, 1.9, 2.2, 8),
        ("ganymede", 2.0, 39.0, 1.4, 4.0, 7),
        ("callisto", 1.85, 46.0, 1.05, 5.6, 6),
    ]:
        objects.append({
            "id": mid,
            "type": "mesh",
            "position": [0, 0, 0],
            "mesh": {
                "primitive": "sphere",
                "radius": mr,
                "segments": 24,
                "rings": 12,
                "material": {
                    "pattern": "rock",
                    "color": "#cfc7b8",
                    "color2": "#7d766c",
                    "color3": "#f2eee6",
                    "scale": 2.0,
                    "roughness": 0.85,
                    "specular": 0.08,
                    "seed": spin + 3,
                },
            },
            "animations": [
                anim("position.x", f"{jR} * cos({jS} * time + {jP}) + {oR} * cos({oS} * time + {oP})", dur),
                anim("position.z", f"{jR} * sin({jS} * time + {jP}) + {oR} * sin({oS} * time + {oP})", dur),
                anim("rotation.y", f"{spin} * time", dur),
            ],
        })

    # 2D overlay typography.
    overlay = [
        text_obj("eyebrow", "MOTIONRUST  ·  NATIVE 3D  ·  SOLAR SYSTEM", 64, 46, [760, 26], 14, "#9fc0ffdd",
                 fade=(0.2, 0.8, None), letter_spacing=3.2, dur=dur),
        text_obj("title", "THE SOLAR SYSTEM", 60, 74, [1000, 78], 60, "#f8fbff",
                 fade=(0.45, 0.9, 0.7), letter_spacing=1.5, dur=dur),
        text_obj("subtitle", "A procedural 3D orrery — eight worlds, one star, one MotionScript file.", 64, 160, [1050, 36], 21, "#b9c9e6ee",
                 fade=(0.9, 0.9, 0.7), letter_spacing=0.4, dur=dur),
        text_obj("footer_left", "POINT-LIGHT SUN  ·  PROCEDURAL SURFACES  ·  BLOOM + FILMIC TONE MAP", 64, 676, [900, 24], 12, "#8fa5c8cc",
                 fade=(1.4, 0.9, 0.7), letter_spacing=2.2, dur=dur),
        text_obj("footer_right", "CPU RENDER  ·  1280 × 720  ·  30 FPS", 916, 676, [300, 24], 12, "#8fa5c8cc",
                 fade=(1.4, 0.9, 0.7), letter_spacing=2.0, align="right", dur=dur),
    ]

    comp = {
        "id": "solar_system",
        "name": "The Solar System",
        "duration": dur,
        "background": "#01020a",
        "camera": {
            "projection": "perspective",
            "fov": 46,
            "position": [0, 250, 490],
            "target": [0, 0, 0],
            "near": 2,
            "far": 6000,
            "sky": "space",
            "sky_density": 1.0,
            "sky_seed": 2077,
            "sky_nebula": 0.55,
            "bloom": 0.95,
            "bloom_threshold": 0.72,
            "bloom_radius": 26,
            "exposure": 1.05,
            "ssaa": 1,
            "animate": [
                anim("camera.position.x", "490 * cos(0.10 * time + 0.25)", dur),
                anim("camera.position.z", "490 * sin(0.10 * time + 0.25)", dur),
                anim("camera.position.y", "250 + 18 * sin(0.22 * time + 0.5)", dur),
            ],
        },
        "layers": [
            {"id": "space", "objects": objects},
            {"id": "overlay", "objects": overlay},
        ],
    }
    return comp


# ---------------------------------------------------------------------------
# Close-up compositions
# ---------------------------------------------------------------------------
def earth_moon_comp():
    dur = "6s"
    objects = [
        {"id": "ambient", "type": "light", "light": {"kind": "ambient", "color": "#4a5f9e", "intensity": 0.17}},
        {"id": "sun_light", "type": "light", "position": [-190, 95, 70], "light": {"kind": "point", "color": "#fff3df", "intensity": 2.6, "range": 0}},
        mesh_obj("earth", 42, {
            "pattern": "earth", "color": "#0d3f8f", "color2": "#2f8a4a", "color3": "#f4f9ff",
            "scale": 1.0, "roughness": 0.48, "specular": 0.45, "atmosphere": "#57a8ff",
            "atmosphere_strength": 1.1, "seed": 4, "texture_width": 1024, "texture_height": 512,
        }, spin=9, dur=dur, seg=96, rings=48),
        {
            "id": "moon",
            "type": "mesh",
            "position": [0, 0, 0],
            "mesh": {
                "primitive": "sphere", "radius": 9.0, "segments": 48, "rings": 24,
                "material": {
                    "pattern": "rock", "color": "#cbc6bd", "color2": "#74706a", "color3": "#f0ede6",
                    "scale": 1.8, "roughness": 0.9, "specular": 0.05, "seed": 9,
                },
            },
            "animations": [
                anim("position.x", "57 * cos(1.1 * time + 0.5)", dur),
                anim("position.z", "57 * sin(1.1 * time + 0.5)", dur),
                anim("position.y", "10 * sin(1.1 * time + 0.5)", dur),
                anim("rotation.y", "20 * time", dur),
            ],
        },
    ]
    overlay = [
        text_obj("eyebrow", "EARTH  ·  LUNA  ·  PROCEDURAL WORLD", 64, 46, [700, 26], 14, "#9fc0ffdd",
                 fade=(0.2, 0.8, None), letter_spacing=3.2, dur=dur),
        text_obj("title", "BLUE MARBLE", 60, 74, [900, 78], 58, "#f8fbff",
                 fade=(0.45, 0.9, 0.6), letter_spacing=1.5, dur=dur),
        text_obj("subtitle", "Oceans, continents, ice and drifting clouds.", 64, 160, [1000, 36], 20, "#b9c9e6ee",
                 fade=(0.9, 0.9, 0.6), letter_spacing=0.3, dur=dur),
        text_obj("footer_left", "1.0 AU FROM THE SUN  ·  12,742 KM DIAMETER  ·  1 NATURAL SATELLITE", 64, 676, [900, 24], 12, "#8fa5c8cc",
                 fade=(1.3, 0.9, 0.6), letter_spacing=2.0, dur=dur),
    ]
    return {
        "id": "earth_moon",
        "name": "Earth & Moon",
        "duration": dur,
        "background": "#01020a",
        "camera": {
            "projection": "perspective", "fov": 40,
            "position": [0, 42, 155], "target": [-22, 10, 0],
            "near": 1, "far": 4000,
            "sky": "space", "sky_density": 0.8, "sky_seed": 303, "sky_nebula": 0.45,
            "bloom": 0.8, "bloom_threshold": 0.78, "bloom_radius": 24, "exposure": 1.05, "ssaa": 1,
            "animate": [
                anim("camera.position.x", "155 * cos(0.14 * time + 0.7)", dur),
                anim("camera.position.z", "155 * sin(0.14 * time + 0.7)", dur),
                anim("camera.position.y", "42 + 10 * sin(0.30 * time)", dur),
            ],
        },
        "layers": [{"id": "space", "objects": objects}, {"id": "overlay", "objects": overlay}],
    }

def jupiter_comp():
    dur = "6s"
    objects = [
        {"id": "ambient", "type": "light", "light": {"kind": "ambient", "color": "#55618f", "intensity": 0.2}},
        {"id": "sun_light", "type": "light", "position": [-150, 150, 330], "light": {"kind": "point", "color": "#fff2dc", "intensity": 2.55, "range": 0}},
        mesh_obj("jupiter", 82, {
            "pattern": "bands", "color": "#e2c090", "color2": "#9f6b45", "color3": "#f6e8cd",
            "spot_color": "#9f281b", "spot_radius": 10.0, "spot_lat": -18.0, "spot_lon": 68.0,
            "bands": 10, "turbulence": 0.95, "scale": 1.0, "roughness": 0.82, "specular": 0.12,
            "seed": 5, "texture_width": 1024, "texture_height": 512,
        }, spin=8, dur=dur, seg=96, rings=48),
        mesh_obj("io", 5.0, {"pattern": "rock", "color": "#d8b36a", "color2": "#8a6a35", "color3": "#f6e3b0", "scale": 2.0, "roughness": 0.85, "specular": 0.08, "seed": 31}, spin=22, dur=dur, seg=28, rings=14),
        mesh_obj("europa", 4.4, {"pattern": "rock", "color": "#d9d4c8", "color2": "#9c978c", "color3": "#ffffff", "scale": 2.0, "roughness": 0.65, "specular": 0.2, "seed": 32}, spin=16, dur=dur, seg=28, rings=14),
        mesh_obj("ganymede", 8.0, {"pattern": "rock", "color": "#a99f8f", "color2": "#625b50", "color3": "#e0d8c8", "scale": 1.8, "roughness": 0.85, "specular": 0.08, "seed": 33}, spin=12, dur=dur, seg=32, rings=16),
        mesh_obj("callisto", 7.4, {"pattern": "rock", "color": "#8f877c", "color2": "#4e4a43", "color3": "#cfc7b8", "scale": 1.8, "roughness": 0.9, "specular": 0.05, "seed": 34}, spin=10, dur=dur, seg=32, rings=16),
    ]
    for oid, oR, oS, oP in [("io", 112.0, 1.4, 0.2), ("europa", 132.0, 1.0, 2.1), ("ganymede", 158.0, 0.75, 4.1), ("callisto", 186.0, 0.55, 5.2)]:
        obj = objects[[o["id"] for o in objects].index(oid)]
        obj["animations"] = [
            anim("position.x", f"{oR} * cos({oS} * time + {oP})", dur),
            anim("position.z", f"{oR} * sin({oS} * time + {oP})", dur),
            anim("rotation.y", obj["animations"][0]["expression"].split(" * ")[0] + " * time", dur),
        ]
    overlay = [
        text_obj("eyebrow", "JUPITER  ·  GAS GIANT  ·  5.2 AU", 64, 46, [700, 26], 14, "#9fc0ffdd",
                 fade=(0.2, 0.8, None), letter_spacing=3.2, dur=dur),
        text_obj("title", "JUPITER", 60, 74, [900, 78], 58, "#f8fbff",
                 fade=(0.45, 0.9, 0.6), letter_spacing=1.5, dur=dur),
        text_obj("subtitle", "Sheared cloud bands and the Great Red Spot.", 64, 160, [1000, 36], 20, "#b9c9e6ee",
                 fade=(0.9, 0.9, 0.6), letter_spacing=0.3, dur=dur),
        text_obj("footer_left", "139,820 KM DIAMETER  ·  95 KNOWN MOONS  ·  GREAT RED SPOT WIDER THAN EARTH", 64, 676, [1000, 24], 12, "#8fa5c8cc",
                 fade=(1.3, 0.9, 0.6), letter_spacing=2.0, dur=dur),
    ]
    return {
        "id": "jupiter",
        "name": "Jupiter & Galilean Moons",
        "duration": dur,
        "background": "#01020a",
        "camera": {
            "projection": "perspective", "fov": 42,
            "position": [0, 50, 360], "target": [-11, 4, 0],
            "near": 1, "far": 4000,
            "sky": "space", "sky_density": 0.75, "sky_seed": 404, "sky_nebula": 0.4,
            "bloom": 0.5, "bloom_threshold": 0.85, "bloom_radius": 20, "exposure": 1.05, "ssaa": 1,
            "animate": [
                anim("camera.position.x", "360 * cos(0.07 * time + 0.6)", dur),
                anim("camera.position.z", "360 * sin(0.07 * time + 0.6)", dur),
                anim("camera.position.y", "50 + 12 * sin(0.30 * time)", dur),
            ],
        },
        "layers": [{"id": "space", "objects": objects}, {"id": "overlay", "objects": overlay}],
    }

def saturn_comp():
    dur = "6s"
    objects = [
        {"id": "ambient", "type": "light", "light": {"kind": "ambient", "color": "#55618f", "intensity": 0.19}},
        {"id": "sun_light", "type": "light", "position": [-320, 120, 220], "light": {"kind": "point", "color": "#fff2dc", "intensity": 2.55, "range": 0}},
        mesh_obj("saturn", 62, {
            "pattern": "bands", "color": "#e6d0a4", "color2": "#b08a5c", "color3": "#f8ecd0",
            "bands": 9, "turbulence": 0.45, "scale": 1.2, "roughness": 0.75, "specular": 0.14,
            "seed": 8, "texture_width": 1024, "texture_height": 512,
        }, spin=8, tilt=[26, 0, 16], dur=dur, seg=96, rings=48),
        {
            "id": "saturn_rings",
            "type": "mesh",
            "position": [0, 0, 0],
            "rotation": [26, 0, 16],
            "mesh": {
                "primitive": "ring", "inner_radius": 84.0, "outer_radius": 152.0, "segments": 256,
                "material": {
                    "pattern": "rings", "color": "#dcc9a4", "color2": "#b89c70", "color3": "#fff3d8",
                    "scale": 1.1, "roughness": 0.9, "specular": 0.03, "double_sided": True, "seed": 21,
                    "texture_width": 1536, "texture_height": 4,
                },
            },
        },
        {
            "id": "titan",
            "type": "mesh",
            "position": [0, 0, 0],
            "mesh": {
                "primitive": "sphere", "radius": 6.5, "segments": 32, "rings": 16,
                "material": {
                    "pattern": "noise", "color": "#d9a95c", "color2": "#9c6f32", "color3": "#f4dca8",
                    "scale": 1.6, "roughness": 0.8, "specular": 0.08, "seed": 41, "atmosphere": "#f0b860", "atmosphere_strength": 0.4,
                },
            },
            "animations": [
                anim("position.x", "176 * cos(0.55 * time + 1.6)", dur),
                anim("position.z", "176 * sin(0.55 * time + 1.6)", dur),
                anim("rotation.y", "12 * time", dur),
            ],
        },
    ]
    overlay = [
        text_obj("eyebrow", "SATURN  ·  RING SYSTEM  ·  9.5 AU", 64, 46, [700, 26], 14, "#9fc0ffdd",
                 fade=(0.2, 0.8, None), letter_spacing=3.2, dur=dur),
        text_obj("title", "SATURN", 60, 74, [900, 78], 58, "#f8fbff",
                 fade=(0.45, 0.9, 0.6), letter_spacing=1.5, dur=dur),
        text_obj("subtitle", "Ice and rock rings, 282,000 km wide.", 64, 160, [1050, 36], 20, "#b9c9e6ee",
                 fade=(0.9, 0.9, 0.6), letter_spacing=0.3, dur=dur),
        text_obj("footer_left", "TITAN  ·  SATURN VI", 64, 200, [420, 24], 12, "#8fa5c8cc",
                 fade=(1.3, 0.9, 0.6), letter_spacing=2.0, dur=dur),
    ]
    return {
        "id": "saturn",
        "name": "Saturn & Rings",
        "duration": dur,
        "background": "#01020a",
        "camera": {
            "projection": "perspective", "fov": 42,
            "position": [0, 85, 320], "target": [-6, 0, 0],
            "near": 1, "far": 4000,
            "sky": "space", "sky_density": 0.75, "sky_seed": 505, "sky_nebula": 0.35,
            "bloom": 0.45, "bloom_threshold": 0.88, "bloom_radius": 18, "exposure": 1.05, "ssaa": 1,
            "animate": [
                anim("camera.position.x", "320 * cos(0.06 * time + 0.5)", dur),
                anim("camera.position.z", "320 * sin(0.06 * time + 0.5)", dur),
                anim("camera.position.y", "85 + 15 * sin(0.25 * time)", dur),
            ],
        },
        "layers": [{"id": "space", "objects": objects}, {"id": "overlay", "objects": overlay}],
    }

def main():
    proj = project_shell()
    proj["compositions"] = [solar_system_comp(), earth_moon_comp(), jupiter_comp(), saturn_comp()]
    text = yaml.dump(proj, Dumper=NoAliasDumper, sort_keys=False, width=1000)
    header = "# Generated by generate.py — edit the generator, not this file.\n"
    with open(OUT, "w") as f:
        f.write(header + text)
    print("wrote", OUT, len(text), "bytes")

if __name__ == "__main__":
    main()
