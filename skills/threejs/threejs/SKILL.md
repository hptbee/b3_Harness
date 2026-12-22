---
name: threejs
description: "Three.js & R3F: owned vs shared GPU/GLTF disposal, delta/frame allocs, draw calls, Canvas/useFrame. Not DOM React perf."
---

# Three.js and React Three Fiber

Dispose only GPU resources you exclusively own. Keep frame loops allocation-free and `delta`-scaled. Keep React state out of the render loop.

## When to use

- GPU lifecycle (`BufferGeometry`, `Material`, `Texture`, `WebGLRenderTarget`, `InstancedMesh`, GLTF caches, `renderer.dispose()`)
- Low FPS, draw calls, instancing/batching, shadow/DPR cost, frame-rate-dependent motion, or per-frame allocs
- `@react-three/fiber` `<Canvas>`, `useFrame`, `useLoader`/`useGLTF` caches, raycasting, and unmount teardown

## When not to use

- DOM waterfalls, bundles, or HTML lists → `../../frontend/react-performance/SKILL.md`; DOM components/hooks → `../../frontend/react-components/SKILL.md`
- Unmeasured instancing/LOD on healthy 60 FPS meshes, or non-3D files in a repo with `three` → do not optimize

## Procedure

Apply matching steps; open [`references/r3f-and-performance.md`](references/r3f-and-performance.md) on demand.

1. **Exclusive GPU disposal:** dispose owned `BufferGeometry`, `Material` (single/array) + owned texture maps/uniforms (`Material.dispose()` leaves textures; `.close()` `ImageBitmap`s), `WebGLRenderTarget` (auto-frees attachments), unshared `Skeleton`, `InstancedMesh`/`BatchedMesh`, controls, and `renderer.dispose()` on teardown.
2. **Shared GLTF & material caches:** `useLoader`/`useGLTF` caches globally by URL, and `Mesh.clone()` shares `geometry`/`material` refs. **Never** traverse-dispose cached `useGLTF`/`useLoader` scenes or shared material/texture pools on unmount. Render via `<primitive object={scene} />` (`useMemo`/`SkeletonUtils.clone` per extra copy) or `<group dispose={null}>`; traverse-dispose cached GLTFs **only** when evicting via `.clear(url)` with zero live consumers.
3. **Measure first:** follow `../../engineering/performance-engineering/SKILL.md`; check `renderer.info.render.calls`, triangles, and CPU vs GPU time (`autoReset = false` on multi-pass).
4. **Frame loop & `delta` clamping:** hoist scratch `Vector3`/`Matrix4`/`Quaternion`/`Color` (zero per-frame `new` allocs). Scale motion/damping by `delta` and clamp tab-resume spikes (`Math.min(delta, 0.1)`; prefer `THREE.Timer` over `Clock` in `r183+`).
5. **Draw calls, color, resize & raycasting:** use `InstancedMesh` (`needsUpdate` + `computeBoundingSphere()`) or `BatchedMesh` only when measured high. Tag color maps `SRGBColorSpace`; keep data maps (`normalMap`/`roughnessMap`/`metalnessMap`/`aoMap`) `NoColorSpace`. Update `camera.aspect` + `updateProjectionMatrix()` on resize, cap DPR (`<= 2`), and scope raycasting/handlers to interactive meshes (`raycast={() => null}` on heavy decor; `e.stopPropagation()`).
6. **R3F boundaries:** mutate refs/uniforms in `useFrame` (never `setState`); never pass `useFrame` `priority > 0` unless taking over `gl.render` (order with negative priorities). Keep `<Canvas>` sRGB/`dpr={[1, 2]}`, `frameloop="demand"` + `invalidate()` for static viewers, no JSX double-dispose, and **do** dispose imperative allocations (`WebGLRenderTarget`, `DataTexture`).

## Progressive disclosure

- [`references/r3f-and-performance.md`](references/r3f-and-performance.md) — ownership matrix, perf table, R3F guide.

## Verification

Verify changed area (else `INCOMPLETE`):
- **Disposal vs cache:** across `>= 3` mount/unmount cycles (post-idle), `renderer.info.memory.{geometries, textures}` & `programs.length` plateau (`delta = 0`) while shared `useGLTF` siblings stay intact.
- **Perf / motion:** before/after `renderer.info.render.calls` or frame time, plus `delta`-independent motion.

## Failure handling

- `WebGPURenderer`, TSL, `THREE.Timer` (`r183+`), Drei, and Rapier are **version-sensitive** — match `package.json`.

## Provenance

ADOPT Three.js (`4ce9a101`, MIT) & `@react-three/fiber` (`d23a8b4b`, MIT) (`decision-020`, `decision-024`).
