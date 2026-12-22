# Three.js Ownership/Disposal, Rendering Performance & R3F Reference

Authority: official Three.js (`4ce9a101`, MIT) and `@react-three/fiber` (`d23a8b4b`, MIT). Installed `package.json` versions win on API differences. Load on demand from `../SKILL.md`.

## 1. GPU Resource Ownership & Disposal Matrix

| Resource / Source | Owner | Required Teardown | Hazard |
| --- | --- | --- | --- |
| Standalone `GLTFLoader` / procedural `BufferGeometry`, `Material`, `Texture` | Creating module | Dispose exclusively owned `geometry`, `material` (single/`Material[]`), texture slots + `ShaderMaterial.uniforms` textures (`imageBitmap.close()`), unshared `Skeleton`, controls, `renderer.dispose()` (remove `renderer.domElement` first) | `Material.dispose()` leaves textures; `Mesh.clone()` shares `geometry` & `material` |
| R3F `useLoader` / `useGLTF(url)` cached scene | Global URL cache | Render via `<primitive object={scene} />` (`useMemo`/`SkeletonUtils.clone` per copy) or `<group dispose={null}>`; **never** traverse-dispose on unmount unless evicting all consumers + `.clear(url)` | Unmount traverse-dispose corrupts cached VBOs/textures/`boneTexture` in live siblings |
| R3F JSX (`<boxGeometry />`, `<meshStandardMaterial />`) | R3F reconciler | Auto-disposed on unmount (`dispose={null}` opts out) | Manual `.dispose()` double-disposes JSX objects |
| Imperative allocs in R3F (`WebGLRenderTarget`, `CanvasTexture`, `DataTexture`, `InstancedMesh`, `BatchedMesh`) | Allocating hook/effect | Dispose in `useEffect` cleanup (`renderTarget.dispose()` frees attachments; don't call `renderTarget.texture.dispose()`) | `InstancedMesh.dispose()` frees instance buffers only (owned `geometry` and `material` still need disposal); `BatchedMesh.dispose()` leaves owned `material` |
| `<Canvas gl={...}>` renderer | R3F vs Caller | R3F disposes default/factory renderers; caller disposes only pre-built `gl={externalRenderer}` | Disposing a shared external renderer still mounted elsewhere |

## 2. Frame-Loop, Color & Resize Invariants

- **Frame-rate independence:** scale motion by `const dt = Math.min(delta, 0.1)` (prevents multi-second tab-resume jumps in R3F `useFrame` and `THREE.Clock`; prefer `THREE.Timer` in `r183+`).
- **Color (`r152+`):** keep `ColorManagement.enabled = true`. Vanilla `WebGLRenderer` defaults to `SRGBColorSpace` + `NoToneMapping`; R3F `<Canvas>` defaults to `SRGBColorSpace` + `ACESFilmicToneMapping` (avoid `<Canvas linear>` unless post-processing encodes sRGB). Tag color maps `SRGBColorSpace`; keep data maps (`normalMap`/`roughnessMap`/`metalnessMap`/`aoMap`) `NoColorSpace`.
- **Resize & DPR:** on `ResizeObserver`, update `camera.aspect`, `camera.updateProjectionMatrix()`, `renderer.setSize(w, h, false)`, and cap DPR (`<= 2`).

## 3. Measured Performance & R3F Boundaries

Capture baseline `renderer.info.render.{calls, triangles}` and CPU vs GPU time first (`autoReset = false` on multi-pass):
- **High `render.calls`:** `InstancedMesh` (`instanceMatrix.needsUpdate = true` + `computeBoundingSphere()`), `BatchedMesh`, or static merge — never on 3 healthy meshes at 60 FPS.
- **CPU spikes / raycasts:** hoist scratch `Vector3`/`Matrix4`/`Quaternion`; scope `Raycaster` to interactive meshes (`raycast={() => null}` on heavy decor; `e.stopPropagation()`).
- **VRAM / shadows / overdraw:** power-of-two textures (KTX2/DRACO if configured), tight shadow frustums, DPR `<= 2`, `LOD` only on measured large scenes.
- **R3F `useFrame`:** mutate refs/uniforms (never `setState`); any `renderPriority > 0` **disables auto `gl.render`** (use negative priorities to order). Wrap `useLoader`/`useGLTF` in `<Suspense>` + ErrorBoundary; use `frameloop="demand"` + `invalidate()` for static viewers.
- **Leak check (`N >= 3` cycles):** flush R3F idle callbacks across `>= 3` mount/unmount cycles and verify `renderer.info.memory.{geometries, textures}` and `programs.length` plateau (`cycle_3 - cycle_1 === 0`).
