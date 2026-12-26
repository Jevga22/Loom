# Glyph looks in 3D (ASCII and glyph materials)

Two ways to draw a `Scene3D` in characters: `.ascii(…)` on the scene turns every frame into a grid of character cells; glyph materials and `GlyphGrass` put glyphs on the surfaces in world space, lit, shadowed and fogged like any mesh, with no screen grid. Read [scene3d](scene3d.md) first.

```loom
Scene3D(camera: .perspective(fov: 35, position: [6, 7, 9], target: [0, 0.5, 0]), background: "#05070b", fog: [8, 30], vignette: 0.45) {
    Light(.ambient, intensity: 0.25)
    Light(.directional, intensity: 0.9, direction: [-0.5, -1, -0.3])
    Mesh(.plane).size([30, 1, 30]).material(.glyphs("#3a3428", alphabet: "soil", scale: 1.4))
    Mesh(.box).size([3, 2, 1]).position([0, 1, -3]).material(.glyphs("#8c8070", alphabet: "stone"))
    Mesh(.cylinder).size([6, 0.02, 4]).position([0, 0.03, 1]).material(.water("#06121c", ripples: ["hero"]))
    Mesh(.box).size([0.4, 1, 0.4]).position([1.5, 0.5, 2]).material(.glyphs("#c0b0a0", alphabet: "cloth")).id("hero")
    GlyphGrass(area: [24, 24], density: 10, colors: ["#4a8a5f", "#6fa36a"], holes: [[0, 0, 3]], paths: [[-12, 4, 12, 6, 1.6]])
}.frame(height: 420)
```

### Glyph materials

- `.material(.glyphs(color, alphabet: "stone", scale: 1, fill:, ink: 1.35, grain: 0.3, weight: "regular"))` on a `Mesh`, `Model`, `Terrain` or `Voxels` draws the surface as glyphs from a monospaced atlas, one per cell of about 0.105 × 0.15 units times `scale`.
  Each cell takes a glyph by hash; the albedo is `color × grain × mix(fill, ink, glyph)`, so a small continuous `fill` keeps the silhouette and `ink` lifts strokes on dark colours, and the light, shadows and fog shade it like any surface.
- Alphabets: `"stone"` `# o + :`, `"foliage"` `/ \ Y` (larger cells, some left empty), `"cloth"` `= +` and `"metal"` `= #` (smaller cells), `"soil"` `. , : ' ~`, `"wood"` `= - |`, `"skin"` (sparse dots, brighter fill), or up to 16 glyphs of your own (ASCII or the Unicode symbols below); repeat one to weight it, and a space leaves the cell dark.
  `inkFloor: 0…1` keeps strokes at least that share of their own colour in shade and at night (no glow; the fill stays lit normally).
  `weight: "bold"` or `"heavy"` draws thicker strokes that cover more of the surface; the fill between them is lit like the strokes, so it is darker in shade.
- `alphabets: ["skin": "skin", "hair": "/\\|", "trousers": ["alphabet": "=+", "scale": 0.5]]` picks the alphabet (and optionally `scale`, `fill`, `ink`, `grain`, `weight`) per glTF material of a `Model`, matched by name without case or a Blender `.001` suffix; other materials use `alphabet:`. It works for skinned models and `.part`.
- A map holds at most 32 materials (more is a compile error), and a scene draws up to 128 distinct glyph materials.
- The colour of each glTF material comes from `.materialColors([...])` on the `Model` (below), so one model can draw a black hood and a white coat with the same or per-material alphabets:

```loom
Scene3D(camera: .perspective(fov: 35, position: [0, 2, 5], target: [0, 0.6, 0]), background: "#05070b") {
    Light(.ambient, intensity: 0.5)
    Model("dog.glb")
        .material(.glyphs("#ffffff", alphabet: "cloth", alphabets: ["hood": ["alphabet": "▓▒", "ink": 2], "coat": "skin"]))
        .materialColors(["hood": "#111111", "coat": "#f4f1ea"])
}.frame(height: 300)
```
- `live: true` (or `["rate": 0.15, "motion": 1, "wind": 1, "light": 0]`) lets cells re-roll their glyph: `rate` times a second at rest (each cell at its own moment, so it sparkles), plus `motion` per unit the node travels or animates, `wind` per gust and `light` as the cell's own lighting changes (a moving sun or moon, cloud shadows, a sweeping shadow edge, dusk and dawn),
  with a short crossfade.
  Every driver is integrated in the shader from the scene clock, so a steady scene never flickers however long it runs. Off by default; only a resting `rate` keeps the clock running. `.water(live:)` re-rolls its marks the same way; `GlyphGrass(live:)` keeps each blade's glyph and lets its height and brightness breathe instead.
- `cutout: 0…1` drops the pixels whose glyph coverage is below it, in the scene and in the shadow map, so leaves, fences and lace draw and cast shadows as their glyph shapes.
- Glyphs are fixed to the object: the cell grid is in the node's own coordinates (scaled to world units), on the plane of the surface's dominant axis, upright on walls. A skinned `Model` projects them in its bind pose, so they move with the body.
- The atlas is sampled with mipmaps and sharpened when magnified, so glyphs stay crisp close up and fade to their average far away. Up to 64 distinct glyph materials a scene; more draw as `.lambert`. Under `.ascii(…)` they shade as `.lambert`.

### Per-material colour

- `.materialColors(["hood": "#111111", "trim": ["color": "#f4f1ea", "texture": false], "*": ["color": "#c08040", "tint": true]])` on a `Model` colours its glTF materials by name (without case or a Blender `.001` suffix), `"prefix.*"` or `"*"`. An exact name wins over the longest prefix, which wins over `"*"`; at most 32 entries.
- The colour replaces the material's own base colour and keeps the lower of the two alphas. A texture still multiplies it unless `texture: false`; the node's `.color` tint stays off it unless `tint: true`.
- It applies in the lit, `.glyphs`, `.water` and `.ascii` looks and to `.part` models; shadows keep their shapes. Plugins need engine 1.9.0. A skin is then one record:

```loom
state skin = "yinyang"
Scene3D(camera: .perspective(fov: 35, position: [0, 2, 5], target: [0, 0.6, 0]), background: "#202830") {
    Light(.ambient, intensity: 0.5)
    Light(.directional, intensity: 0.9, direction: [-0.4, -1, -0.3])
    Model("dog.glb").materialColors(skin == "yinyang" ? ["hood": "#111111", "coat": "#f4f1ea"] : ["hood": "#c0392b"])
}.frame(height: 300)
```

### Unicode glyphs

Glyph strings (`alphabet:`, `alphabets:`, `.water(alphabet:)`, `GlyphGrass(glyphs:)`, `Particles3D(glyphs:)` and `splash:`) take ASCII and these Unicode blocks:

- Latin-1 symbols and letters (`¡`…`ÿ`, such as `° · £ ¥ © ±`), general punctuation (`– — • … ‰ ※ ‼`), currency (`€ ₽ ₹ ₿`), letterlike symbols (`™ № ℃`), arrows (`← ↑ ⇡ ↻`), math operators (`≈ ≠ ∞ √ ∴`);
- box drawing (`─ │ ┼ ╬ ╭`), block elements (`█ ▓ ▒ ░ ▀ ▄`), geometric shapes (`■ □ ▲ ● ◆ ◦`), miscellaneous symbols (`☀ ☁ ★ ♥ ♣ ♪`), dingbats (`✦ ✿ ❄ ➜`) and braille (`⠁ ⡇ ⣿`, good for dot densities).

```loom
Scene3D(camera: .perspective(fov: 40, position: [0, 3, 7], target: [0, 1, 0]), background: "#05070b") {
    Light(.ambient, intensity: 0.4)
    Light(.directional, intensity: 0.8, direction: [-0.4, -1, -0.3])
    Particles3D(count: 40, at: [0, 2.5, 0], area: [3, 1, 3], velocity: [0, 0.6, 0], life: 2, size: 0.3, color: "#f7931a", glyphs: "₿$", lit: false)
    Mesh(.box).size([2, 2, 2]).position([0, 1, 0]).material(.glyphs("#ffd040", alphabet: "█▓▒░", scale: 3))
    GlyphGrass(area: [8, 8], glyphs: "↑⇡|", colors: ["#4a8a5f"])
}.frame(height: 320)
```

- Each string holds at most 16 glyphs. Emoji, emoji variation selectors (`❤️`), joiners and any other character are a compile error that names the code point; a string computed at run time drops them.
- They are drawn in the system's monospaced font, falling back to another text font for symbols it lacks (never a colour emoji font), centred in the same cell as ASCII and shrunk if wider. A symbol only an emoji font has draws as an empty cell.
- A scene uses at most 64 distinct non-ASCII glyphs over its life, shared by all its nodes; later new ones are left out. They live in a second atlas holding only those glyphs in three weights (about 10 KB a glyph, at most 0.7 MB a scene), built off the main thread the first time a set appears (a frame or two of empty cells for new glyphs) and cached for the last four sets.
- In plugins, Unicode glyphs need plugin engine 1.9.0.

### Water and vignette

- `.material(.water(color, alphabet: "-", scale: 1, ink: 1, ripples: ["id"]))` on a flat `Mesh`, `Terrain` or `Model` is dark water that reflects the directional and point lights as streaks of `-` and `=` strokes along the view (quantised per glyph cell, no halo), shaded by the shadow map,
  with a fresnel tint of the fog colour, sparse drifting glyph marks, glints and expanding rings around up to four nodes named in `ripples`. It keeps the scene clock running while visible.
- `Scene3D(…, vignette: 0…1)` darkens the corners of a scene drawn without `.ascii` (one full-screen multiply after the scene; `.ascii(vignette:)` does the same for ASCII frames).
- `Scene3D(…, tiltShift: [focus, band, blur])` blurs the top and bottom of the view like a miniature photo, for glyph materials and `.ascii` frames alike ([scene3d](scene3d.md)).

### GlyphGrass

- `GlyphGrass(area: [w, d], density: 8, glyphs: "/\\|", colors: [...], height: 0.35, sway: 1, patches: 0.35, seed: 1, holes: [[x, z, r]], paths: [[x0, z0, x1, z1, width]], weight: "regular")` scatters glyph cards over a `w × d` area centred on the node (cards per square unit).
  Each card is rooted on the node's plane, faces the camera, takes a glyph and a colour by hash and sways in the vertex shader; `push: ["farmer"]` (up to four ids per scene, `pushRadius: 1`) bends cards away from those nodes as they walk through. `patches` clears that share of the area in soft noise patches; `holes` and `paths` keep circles and strips clear.
- The node's transform places and scales the field, `.color()` tints it, `.visible(false)` hides it and `.receiveShadow(false)` ignores shadows (cards in shade darken); cards cast no shadows and aren't picked. A swaying field keeps the scene clock running while it is visible.
- Limits: up to 20 000, 80 000 or 250 000 cards a scene (untrusted, user, app documents); cards past it are dropped. Each card is two triangles drawn from one instanced call per field.

### Particles3D

- `Particles3D(count:, follow: "camera" | "node", at: [x, y, z], area: [w, h, d], velocity: [[min], [max]], gravity:, wind: 0…4, drag:, wander:, life: [min, max], cycle: [min, max], size: [start, end], stretch: seconds, color: [start, end], glyphs:, spin: [min, max], collide:, bounce:, splash:, rings:, farFade:, lit:, seed:)` draws glyph cards on the GPU with no work per particle on the CPU.
  LoomDesktop on Linux and Windows places and draws the same cards on the CPU.
  Each particle spawns in the box `area` around `at` (relative to the node, or to the camera target with `follow: "camera"`, where the box wraps around the target so a field of rain stays put in the world), moves in closed form (velocity, gravity, `wind` times the scene wind and `gust`, `drag`, `wander`) and lives for `life` seconds of each `cycle`.
- `stretch` draws streaks along the velocity; `spin` turns square cards; `farFade` dims distant particles; `lit: false` keeps them at full colour (fireflies, meteors).
- `collide: true` ends particles on the ground, the tops of meshes and models and terrain (a 48 × 48 height grid around the camera target), with `splash: ".,'"` or `["glyphs":, "count": 1…3, "size":, "life":]` bursts or a `bounce:` hop; `rings: 0…1` adds raindrop rings to `.water` materials.
- Budgets: 3000, 8000 or 20000 particles a scene and frame (untrusted, user, app), shared by up to 48 systems drawn a frame (one draw call each; collisions add at most 3 splash cards per particle).
- Up to 256 `Particles3D` nodes a scene are candidates. Each frame the systems that follow the camera come first, then those whose box (grown by the distance their particles can travel) is in view, nearest first; each takes its `count` or what is left of the budget, and systems out of view take none.
- Apps before plugin engine 1.9.0 drew the first 16 systems only. A visible system keeps the scene clock running.
- `import weather from "loom:weather"` has presets written in Loom on top of it: `weather.Rain(intensity:)`, `HeavyRain`, `Hail`, `Snow`, `Debris`, `Meteors`, `Fireflies(at:, area:)`, `FallingLeaves`, `Petals` and `Dust`, plus `weather.wetness(i)` and `weather.mist(i)` for the scene. Copy one into your module to make a new effect.

### Scene weather terms

- `Scene3D(wetness: 0…1)` darkens glyph materials and adds a wet sheen on upward faces; `mist: 0…1` thickens the fog near the ground; `frost: 0…1` whitens the strokes of upward faces; `gust: 1` scales the wind for `.sway`, grass, live glyphs and particles.
- `cloudShadows: ["coverage": 0.5, "scale": 12, "softness": 0.5, "darkness": 0.6, "speed": [x, z]]` (or `true`) shades the sun or moon light with drifting noise, so cloud shadows sweep over every surface and darken water; without `speed` they move with the scene wind.

### ASCII rendering

`.ascii(…)` on a `Scene3D` redraws every frame as SF Mono glyphs on the GPU. The scene is drawn into an offscreen colour, depth and material buffer at about one sample per point, then each character cell (6 × 10 points by default) takes one glyph from a CoreText atlas built at runtime, so the glyphs match the app font.

The cell's average colour picks a glyph from `ramp` by OKLab lightness; difference-of-Gaussians, depth and normal edges (Sobel direction, a vote over the cell's 48 samples) pick `| / - \\` instead. The glyph takes the scene colour; the background is the same colour darkened by `shade` and blended smoothly between cells.

For a readable world, calm the ground and lift the subjects: `.ascii(quiet: 0.7, outline: 0.8, groundDim: 0.5, aerial: 0.6)` with `.ascii(.hero)` on characters and buildings.

```loom
state night = 0.0
Scene3D(camera: .perspective(fov: 40, position: [8, 7, 10], target: [0, 0.5, 0]), background: "#2a2440") {
    Light(.ambient, color: "#9a88d0", intensity: 0.4)
    Light(.directional, color: "#ffbe70", intensity: 1.4, direction: [-0.8, -0.5, -0.3])
    Terrain(size: [48, 48], cell: 0.5, height: .noise(seed: 3, amplitude: 1.2, scale: 9), colors: [[0, "#3f8466"], [1, "#86b06e"]]).ascii(.grass)
    Mesh(.cylinder).size([5, 0.05, 3.5]).position([-3, 0.3, 2]).material(.pbr("#1c6070", roughness: 0.1)).ascii(.water)
    Mesh(.box).size([0.4, 0.4, 0.4]).position([2, 1.2, 0]).material(.unlit("#ffc46b")).ascii(.glow)
    Light(.point, color: "#ff9d52", intensity: 2, range: 5).position([2, 1.2, 0])
}.ascii(cell: [6, 10], hueShift: 0.4, fog: [20, 50], fogColor: "#5a4a70", horizon: "#f0bc9c", stars: night * 0.06)
.frame(height: 400)
```

| Option | Meaning |
|---|---|
| first value | On or off; any state, so `.ascii(asciiMode)` switches live. |
| `cell: [w, h]` | Cell size in points, 4…32 wide and 6…48 tall. Default `[6, 10]`. |
| `ramp:` | Fill glyphs from dark to bright, 1…24. Default `" .:-=+*#%@"`. Glyphs SF Mono doesn't have are dropped, never drawn from a fallback font. |
| `edges:`, `edgeGlyphs:`, `edgeThreshold:` | Edge glyphs on or off; the four glyphs for vertical, rising, horizontal and falling edges (default <code>"&#124;/-\\"</code>); the share of the cell's samples that must agree (0.15). |
| `water:`, `grass:` | Glyph ramps for `.ascii(.water)` and `.ascii(.grass)` nodes (`" .-~=≈"`, `" .,;!&#124;"`). |
| `palette:` | Up to 16 colours; glyph colours snap to the nearest one in OKLab, keeping some of the cell's lightness. |
| `hueShift:` | 0…1: shadows turn towards blue-violet and highlights towards warm yellow in OKLCH. |
| `fog: [near, far]`, `fogColor:` | Depth fog in world units towards a colour (default the scene's fog colour, else its background). |
| `background:`, `horizon:` | Sky colour; with `horizon:` the sky is a gradient down to that colour and water reflects it. |
| `stars:` | 0…0.25: the share of sky cells with a twinkling `·` `+` `*`. |
| `shade:`, `exposure:`, `glow:`, `vignette:` | Background darkness (0.12), brightness before the ramp (1), strength of the halo around `.glow` nodes (1, 0…4), corner darkening (0…1). |
| `animate:`, `bold:` | Water, grass and stars move with the scene clock (true); a heavier SF Mono weight (false). |
| `crisp:`, `levels:` | Flat cell backgrounds with hard edges instead of blended ones (false); colours snapped to that many levels per channel (2…64, off). |
| `quiet:` | 0…1 (0): cells of `.ascii(.grass)` nodes (mark the ground and a `Terrain` with it) that have little contrast and no edges draw their background tint with a sparse `.` or `,` instead of a ramp glyph, so flat ground goes calm and objects stand out; objects keep their fill. |
| `outline:` | A colour, a strength 0…1, or `["#hex", strength]` (off): silhouette edges, where depth jumps between an object and what's behind it, take the edge glyph in that colour; a strength alone uses a bright version of the object's colour. Works with `edges: false` too. |
| `focus:` | 0…1 (0.5): how much brighter, denser and more saturated the cells of `.ascii(.hero)` nodes draw. |
| `groundDim:` | 0…1 (0): dims and desaturates the cells of `.ascii(.grass)` nodes (a `Terrain` marked `.ascii(.grass)` counts), and calm cells by part of it. |
| `aerial:`, `aerialRange: [near, far]` | 0…1 (0): far cells lose saturation and contrast and take sparser glyphs between `near` and `far` world units (default the `fog:` range, else 12…60). |

- `.ascii(.water | .grass | .glow | .plain | .hero | .standard)` on a `Mesh`, `Terrain`, `Voxels`, `Model` or `Panel3D` sets how its cells are drawn: hero cells (a quarter of the cell's samples is enough, so thin characters keep them) are brighter, denser and more saturated by `focus:` and never go quiet; water uses the `water` ramp, shimmers, sparkles and reflects the sky;
  grass uses the `grass` ramp, sways in wind gusts and only takes depth and normal edges; glow is the densest glyph in a saturated colour with a soft halo (pair it with a `Light(.point)`); plain keeps the 3D pixels.
  After the style: `exposure: 0.25…2` (glyph brightness), `fill: 0…1` (background in its colour), `edges: false` (silhouette only), `tint:`, `tintMix:` (glyphs towards a colour), and `detail: 2…4`: a small `.hero` or `.standard` node (up to 28 cells tall) in cells split 2–4 ways with bright silhouettes.
  Up to 7 distinct sets a frame; a `Group` doesn't pass these on.
- `Panel3D(.layers)` panels are layers over the Metal view, so they stay sharp over an ASCII scene; `Panel3D(.texture)` panels are turned into glyphs like any mesh unless they carry `.ascii(.plain)`.
- Cost: one sample per point without multisampling, then small edge, cell and composition passes. At 1100 × 680 points on Apple silicon: about 2.5 ms of GPU against 1.2 ms normally, 14 bytes per sample (8.6 MB) inside the drawable budget (24 / 96 / 256 MB).
  `.water`, `.grass` or `stars:` keep the clock running while visible; otherwise it draws on change. Without Metal nothing is drawn.

