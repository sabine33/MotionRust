# MotionScript Schema Migration Guide (`v1` -> `v2`)

## Overview

MotionRust supports both `motionrust/v1` and `motionrust/v2`:

- **Automatic In-Memory Migration**: Loading a `motionrust/v1` project automatically migrates it to `motionrust/v2` in memory and emits `info[I001]`. All `v1` projects continue to pass `check`, `frame`, and `render`.
- **On-Disk Migration CLI**: Upgrade a project or composition YAML file explicitly:

```bash
motionrust migrate video.yaml --output video.v2.yaml
motionrust migrate compositions/intro.yaml
```

## Changes from `v1` to `v2`

1. **Schema Header**: `schema: motionrust/v1` -> `schema: motionrust/v2`.
2. **Layers**: Top-level `objects:` in a composition is still accepted in `v2` (and wrapped into an implicit `default` layer), while `migrate` on a composition file explicitly wraps `objects:` into `layers: [{ id: default, name: "Default Layer", order: 0, objects: ... }]`.
3. **New Capabilities in `v2`**:
   - Typed spatial/angle/time/opacity units (`px`, `%`, `norm`, `deg`, `rad`, `turn`, `ms`, `f`, `m`)
   - Project & composition `color` configuration and `$palette` tokens
   - `assets` declarations and `@asset` / `asset:` references
   - `components` and `instance` expansion with `props`
   - `defaults` and parent-child property inheritance
   - `validation: strict | permissive`
