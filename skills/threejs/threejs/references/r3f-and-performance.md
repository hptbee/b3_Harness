# Three.js Disposal, Rendering Performance & R3F Reference

Authority class: established Three.js and React Three Fiber practice (official Three.js / R3F docs win on version conflicts). Load on demand from `../SKILL.md`.

## 1. GPU Disposal Checklist (Vanilla & Non-JSX Resources)

JavaScript garbage collection does not release WebGL buffers or textures. Own disposal for every GPU allocation:

- **`BufferGeometry`:** `geometry.dispose()`
- **`Material` (single or `Material[]`):** iterate arrays; dispose every texture slot (`map`, `normalMap`, `roughnessMap`, `metalnessMap`, `aoMap`, `emissiveMap`, `envMap`, etc.) unless shared, then `material.dispose()`
- **`Texture` / `WebGLRenderTarget`:** `texture.dispose()`, `renderTarget.dispose()`
- **GLTF scenes:** `gltf.scene.traverse((obj) => ...)` disposing mesh geometries, materials, and unshared texture maps
- **Renderer:** `renderer.dispose()` on canvas unmount; wire `webglcontextlost` / `webglcontextrestored` when required by the product
- **Shared assets:** track ownership before disposing shared geometries/materials so live meshes are not broken

## 2. Measured Rendering Performance Tuning

Always capture baseline `renderer.info.render.calls`, `renderer.info.render.triangles`, frame time (ms), and FPS before editing:

| Symptom | First check | Action when measured | Avoid |
| --- | --- | --- | --- |
| High `render.calls` (hundreds/thousands) | Repeated meshes or static props | `InstancedMesh` for repeating meshes; merge static geometry | Instancing 3 healthy meshes at 60 FPS |
| CPU frame spikes / GC stutter | Allocations inside `animate` / `useFrame` | Hoist module/ref-scoped `Vector3`, `Matrix4`, `Quaternion`, `Euler` | `new THREE.Vector3()`, `.map()`/`.filter()`, `getWorldPosition()` spam per tick |
| VRAM bloat / slow load | Texture dimensions & GLTF size | Power-of-two sizing, KTX2/Basis compression if pipeline exists, stagger heavy parses | Blanket 4k textures on small props |
| GPU fragment / shadow cost | Real-time shadow lights & resolution | Reduce shadow-casting lights, tighten shadow camera frustum, bake static lightmaps | Unbounded shadow cameras covering empty space |
| High-DPI mobile jank | `window.devicePixelRatio` | Cap pixel ratio (e.g., `Math.min(window.devicePixelRatio, 2)`) | Leaving DPR uncapped on 3x–4x mobile displays |
| Huge open scene overdraw | Visible object count | `LOD` levels and frustum culling on large scenes | Adding LOD complexity to small scenes |

## 3. React Three Fiber (R3F) Integration Boundaries

```text
React DOM performance  !=  Three.js GPU  !=  R3F integration
```

- **Render loop (`useFrame`):** mutate `ref.current.position` / `.rotation` / material uniforms directly. Never call React `setState` inside `useFrame` (causes 60 Hz React reconciliation storms).
- **State split:** keep discrete UI state (selected item, modal, filter) in React/store; keep continuous animation values in refs or transient selectors (`subscribe`).
- **Declarative vs imperative:** prefer JSX (`<mesh>`, `<instancedMesh>`) over `scene.add(...)` so R3F tracks lifecycle cleanly.
- **Disposal boundary:** R3F auto-disposes JSX-created Three objects on unmount — do **not** double-dispose them manually. **Do** dispose resources allocated imperatively outside JSX (custom `WebGLRenderTarget`, `CanvasTexture`, manually created `BufferGeometry`/`Material` in `useMemo`/`useEffect`).
- **Loading & Suspense:** pair `useGLTF` with `<Suspense>` and error boundaries; avoid blocking initial UI hydration with huge synchronous parses.
- **Demand rendering:** for mostly static viewers/configurators, set `<Canvas frameloop="demand">` and call `invalidate()` on camera/state change to save GPU and battery.
