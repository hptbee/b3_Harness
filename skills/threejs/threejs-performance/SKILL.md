---
name: threejs-performance
description: "Use for slow Three.js rendering: draw calls, instancing, LOD, culling, textures, shadows, frame-loop work. Not for React DOM perf, dispose-only leaks, or unmeasured instancing."
---

# Three.js GPU performance

Fewer draws. Less per-frame allocation. Smaller textures.

## When to use

- Low FPS, GPU-bound frames, excessive draw calls/meshes
- Shadows or heavy assets degrading mobile/client frame time

## When not to use

- Dispose/teardown → `threejs-resources`
- R3F React-tree re-renders → `react-three-fiber` (and `react-performance` for DOM)

## Procedure

Follow `../../engineering/performance-engineering/SKILL.md` for baseline/after measurement discipline, then isolate Three.js bottlenecks:

1. **Classify bottleneck:** inspect `renderer.info.render.calls`, FPS, and GPU vs CPU frame time (JS loop vs asset parse).
2. **Draw calls:** use `InstancedMesh` or merge static geometry for crowds/repeating props — never instance three healthy meshes.
3. **Frame loop:** no `new` objects, array allocations, or `getWorldPosition` spam inside `animate`/render loops; reuse cached vectors/matrices.
4. **Assets & textures:** offload or stagger huge GLTF parsing; size textures appropriately (power-of-two, KTX2 compression when pipeline exists; avoid 4k everywhere).
5. **Lights/shadows:** minimize real-time shadow-casting lights; tighten shadow camera frustums; bake static lighting.
6. **LOD / frustum culling:** apply on large scenes — not tiny scenes.
7. **Pixel ratio:** cap `devicePixelRatio` (especially mobile).

## Verification

Before/after `renderer.info.render.calls`, frame time, or FPS measurements; otherwise INCOMPLETE.

## Failure handling

- WebGPU/TSL — **version-sensitive**; skip if WebGL-only
- Physics engines — out of scope unless dominating frame time

## Provenance

ADAPT `three-agent-skills` performance categories (render, drawcall, material). Official Three.js performance docs win on conflict.
