# Three.js Ownership/Disposal, Rendering Performance & R3F Reference

Authority: official Three.js (`4ce9a101`, MIT) and `@react-three/fiber` (`d23a8b4b`, MIT) engine/reconciler contracts. Installed project `package.json` versions win on API differences. Load on demand from `../SKILL.md`.

## 1. GPU Resource Ownership & Disposal Matrix

JavaScript GC never frees WebGL buffers, textures, or shader programs, **but premature disposal of shared or cached assets corrupts live scenes**. Match disposal strictly to ownership:

| Resource / Source | Who Owns Lifecycle | Required Teardown | Hazard to Avoid |
| --- | --- | --- | --- |
| Vanilla standalone `GLTFLoader` / procedural `BufferGeometry`, `Material`, `Texture` | Creating viewer/module | Traverse & dispose exclusively owned `geometry`, `material` (single or `Material[]`), texture slots + `ShaderMaterial.uniforms` textures (`imageBitmap.close()` if `ImageBitmap`), unshared `Skeleton`, controls, and `renderer.dispose()` (remove `renderer.domElement` **before** dropping ref) | `Material.dispose()` does **not** dispose textures; `Mesh.clone()` shares `geometry` & `material` references |
| R3F `useLoader` / Drei `useGLTF(url)` cached scene | Global URL-keyed loader cache | Render via `<primitive object={scene} />` (clone via `useMemo` / `SkeletonUtils.clone` for multiple instances) or `<group dispose={null}>`. **Do NOT traverse-dispose on unmount** unless evicting all consumers **and** calling `useGLTF.clear(url)` / `useLoader.clear(Loader, url)` | Traversing & calling `.dispose()` on unmount deletes VBOs/textures/`boneTexture` still referenced by cache and sibling meshes |
| R3F declarative JSX (`<boxGeometry />`, `<meshStandardMaterial />`) | R3F reconciler (`disposeOnIdle`) | Automatic idle disposal on unmount (`dispose={null}` opts out a subtree) | Manual `.dispose()` double-disposes JSX-managed objects |
| Imperative allocations inside R3F (`new WebGLRenderTarget`, `CanvasTexture`, `DataTexture`, `InstancedMesh`, `BatchedMesh`) | Allocating `useEffect` / hook | Dispose in `useEffect` cleanup (`renderTarget.dispose()` already frees its attachment textures — do not call `renderTarget.texture.dispose()`) | `InstancedMesh.dispose()` frees instance buffers/textures only (owned `geometry` and `material` still need disposal); `BatchedMesh.dispose()` frees packed batch `geometry`/textures (owned `material` still needs disposal) |
| `<Canvas gl={...}>` renderer | R3F (default or `gl={(defaults) => ...}` factory) vs Caller (pre-built instance) | R3F auto-disposes default/factory renderers; caller must `renderer.dispose()` only if passing a pre-constructed `gl={externalRenderer}` | Disposing a shared external renderer while another view still mounts it |

## 2. Frame-Loop, `delta` Clamping & Color/Resize Invariants

- **Frame-rate independence & tab-resume clamping:**
  - Always scale continuous motion by `delta` seconds (e.g., `ref.current.rotation.y += speed * dt` or `THREE.MathUtils.damp(cur, target, lambda, dt)`).
  - R3F `useFrame((state, delta) => ...)` and `THREE.Clock` emit multi-second `delta` spikes after a background tab resumes — **clamp `const dt = Math.min(delta, 0.1)`** before physics/integration steps. In vanilla Three.js `r183+`, prefer `THREE.Timer` (`timer.connect(document); timer.update(timestamp)`), which pauses on hidden tabs (`Clock` is deprecated in `r183+`).
- **Color management (`r152+`):**
  - Keep `THREE.ColorManagement.enabled = true` and sRGB output (`WebGLRenderer` defaults to `outputColorSpace = SRGBColorSpace` with `NoToneMapping`, while R3F `<Canvas>` defaults to `outputColorSpace = SRGBColorSpace` plus `ACESFilmicToneMapping` unless `flat`; do **not** pass `<Canvas linear>` unless an external post-processing output pass encodes sRGB).
  - Tag color/albedo textures (`map`, `emissiveMap`, sRGB `background`) with `texture.colorSpace = THREE.SRGBColorSpace`; keep non-color data maps (`normalMap`, `roughnessMap`, `metalnessMap`, `aoMap`, `displacementMap`) at `THREE.NoColorSpace` (never removed `sRGBEncoding`).
- **Container resize & DPR:** on `ResizeObserver` / resize in vanilla setups, update `camera.aspect = width / height`, call `camera.updateProjectionMatrix()`, call `renderer.setSize(width, height, false)`, and cap DPR (`Math.min(window.devicePixelRatio, 2)`; R3F `<Canvas dpr={[1, 2]}>` is default).

## 3. Measured Rendering Performance Tuning

Capture baseline `renderer.info.render.calls`, `renderer.info.render.triangles`, and CPU vs GPU frame time first (when multi-pass post-processing runs, set `renderer.info.autoReset = false` and call `renderer.info.reset()` once per frame):

| Symptom | First check | Action when measured | Avoid |
| --- | --- | --- | --- |
| High `render.calls` (hundreds/thousands) | Repeated meshes or static props | `InstancedMesh` (same geo+mat; set `instanceMatrix.needsUpdate = true` + `computeBoundingSphere()`), `BatchedMesh` (distinct geos, shared mat), or static merge | Instancing 3 healthy meshes at 60 FPS |
| CPU frame spikes / GC stutter | Allocations or full-scene raycasts in `useFrame` / `pointermove` | Hoist module/ref scratch `Vector3`/`Matrix4`/`Quaternion`/`Euler`; scope `Raycaster` to interactive target list or `layers` | `new THREE.Vector3()`, `.map()`/`.filter()`, or recursive `raycaster.intersectObjects(scene.children, true)` per event |
| VRAM bloat / slow load | Texture dimensions & uncompressed assets | Power-of-two/bounded dimensions, KTX2/DRACO when pipeline exists, stagger heavy loads | Blanket 4k maps on small props |
| GPU fragment / shadow cost | Shadow-casting lights & uncapped HiDPI | Minimize shadow lights, tighten shadow camera frustums, bake static lighting, cap DPR `<= 2` | Unbounded shadow frustums or 3x–4x mobile DPR |
| Large open-world overdraw | Visible triangle count | `LOD` and frustum culling on measured large scenes | Premature LOD on small viewers |

## 4. React Three Fiber (R3F) Integration Boundaries

```text
React DOM performance  !=  Three.js GPU lifecycle  !=  R3F reconciler bridge
```

- **Render loop (`useFrame`):** mutate `ref.current` transforms/uniforms directly — never call React `setState` in `useFrame` or `onPointerMove`.
- **`useFrame` priority trap:** passing any positive `renderPriority > 0` (`useFrame(fn, 1)`) **disables R3F's automatic `gl.render(scene, camera)`**! Use negative priorities (`-2`, `-1`) when ordering `useFrame` callbacks without taking over rendering.
- **Pointer events & raycast bounds:** R3F raycasts objects with `onPointer*`/`onClick` handlers, **but** putting a handler on a `<group>` raycasts every descendant recursively. Bind handlers only to interactive/proxy meshes, set `raycast={() => null}` on heavy decorative children, and call `e.stopPropagation()` to prevent occlusion fall-through.
- **Suspense & demand rendering:** wrap `useLoader`/`useGLTF` consumers in `<Suspense>` with an error boundary; for mostly static viewers/configurators, use `<Canvas frameloop="demand">` and call `invalidate()` on camera/control changes.
- **Leak verification (`N >= 3` cycles):** do not assert `renderer.info.memory.geometries === 0` (internal PMREM/env and `useGLTF` caches stay resident). Flush R3F idle callbacks, repeat mount → unmount `>= 3` times, and assert `renderer.info.memory.{geometries, textures}` and `programs.length` plateau (`cycle_3 - cycle_1 === 0`).
