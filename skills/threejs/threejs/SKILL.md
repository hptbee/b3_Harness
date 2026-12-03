---
name: threejs
description: "Three.js & R3F: GPU disposal (geometry/material/texture/GLTF/renderer), draw calls, instancing, frame allocs, Canvas/useFrame/unmount. Not DOM React perf."
---

# Three.js and React Three Fiber

Own every GPU resource. Keep frame loops allocation-free. Separate React UI state from the render loop.

## When to use

- GPU lifecycle (`BufferGeometry`, `Material`, `Texture`, `WebGLRenderTarget`, GLTF, `renderer`)
- Low FPS, draw calls, instancing, LOD, textures/shadows, per-frame allocations
- `@react-three/fiber` `<Canvas>`, `useFrame`, `Suspense`+`useGLTF`, unmount teardown

## When not to use

- DOM React waterfalls/bundles/HTML lists → `../../frontend/react-performance/SKILL.md`; DOM components/hooks → `../../frontend/react-components/SKILL.md`
- Unmeasured instancing/LOD on a few healthy meshes → do not optimize

## Procedure

Apply only the steps matching the task; load the reference below on demand.

1. **GPU disposal:** own dispose paths for every `BufferGeometry`, `Material` (incl. arrays and maps), `Texture`, `WebGLRenderTarget`, plus `renderer.dispose()` on teardown (handle context-lost if needed).
2. **GLTF & reuse:** traverse GLTF scenes to dispose geometries/materials/textures (GC won't free GPU memory); reuse identical geometries/materials and avoid unused resident assets.
3. **Measure first:** follow `../../engineering/performance-engineering/SKILL.md`; inspect `renderer.info.render.calls`, FPS, and GPU vs CPU frame time first.
4. **Draw calls & frame loop:** `InstancedMesh` or static merge only when measured high (never for 3 healthy meshes); ban per-frame `new` allocations/`getWorldPosition` spam — reuse cached vectors/matrices.
5. **Assets, lighting & DPR:** power-of-two/KTX2 textures (no blanket 4k), stagger huge GLTF parses, minimize shadow lights/tighten frustums/bake static lighting, LOD/culling on large scenes only, cap `devicePixelRatio`.
6. **R3F boundaries:** mutate refs/`Object3D` in `useFrame` (never `setState` per frame); keep React state for discrete UI. Prefer JSX meshes, `Suspense`+`useGLTF`, `frameloop="demand"` for mostly static scenes. Never double-dispose JSX-owned objects; **do** dispose non-JSX resources (e.g., custom `WebGLRenderTarget`).

## Progressive disclosure

- [`references/r3f-and-performance.md`](references/r3f-and-performance.md) — disposal, perf table, R3F guide.

## Verification

Verify the area you changed (else `INCOMPLETE`):
- **Resource disposal / teardown:** `renderer.info.memory` stays flat across mount/unmount or route exit.
- **Rendering performance:** before/after `renderer.info.render.calls`, frame time, or FPS.
- **R3F lifecycle / state boundary:** clean unmount (no leaked GPU resources) and no per-frame React re-renders.

## Failure handling

- `WebGPURenderer`, TSL, Drei, Rapier are **version-sensitive** — match installed versions; physics out of scope unless dominating frame time.

## Provenance

ADAPT Three.js/R3F docs + `emalorenzo/three-agent-skills` (memory/render/r3f).
