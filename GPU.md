# Cotton on the GPU

The default Bevy window opens a 36 × 24 mm cotton sample on a walnut drafting desk. The sheet, microscope and X–Z section read the same GPU buffers. Moving the camera leaves the simulation running.

| [Draw on the sheet](proofs/gpu/desktop.png) | [Inspect the stroke](proofs/gpu/microscope.png) |
| --- | --- |
| ![Indigo stroke](proofs/gpu/desktop.png) | ![Indigo on fibres](proofs/gpu/microscope.png) |

[Scan studies, neutral light and measured swatches](SCANS.md)

## Try the studio

Run `cargo run --locked` from `cotton`. Run `cargo run --locked -- --microscope` for a 96 pL indigo pulse at quarter speed. The desktop build requires the adjacent Pinsky projects and a GPU able to bind a 983,040,000-byte storage buffer. The current implementation uses approximately 3.4 GB of device buffers plus the window and rendering overhead. Run `cargo run --locked -- --cpu` for the earlier CPU model.

| Action | Control |
| --- | --- |
| Draw or hold the nib still | Left-drag on the sheet. Select Hairline, Technical, Fountain or Marker and choose any swatch. Carbon and indigo use water. The four other base colours and the Olive, Peach and Orange marker blends use the alcohol model. Load zero gives clear carrier. |
| Deposit a known volume | Select Drop and click, or use Dose centre. A paused drop waits on the writing face until the next step. Freehand strokes require playback. |
| Inspect a stroke | M under the pointer, or Fibres at the section centre. Scroll or pinch to zoom up to 360× relative to Fit. Right-drag to pan. |
| [Orbit the scene](proofs/gpu/orbit.png) | Press **O** and drag or swipe with two fingers over the paper or wood. Drag sideways to rotate and vertically to tilt. Press **O** again to draw. In drawing mode, hold Option (Alt) and drag, middle-drag, or hold Shift and right-drag for a temporary orbit. A two-finger twist rotates the scene directly on macOS. |
| Reset the view | **Fit** or **Esc** centres and aligns the sheet. Fitted orbit keeps the corners visible until you pan or zoom. **T** switches between overhead and angled views. **Tab** hides the tools. **C** hides the section. |
| Inspect a layer | The lower view spans 3.75 mm at 500 µm thickness. It follows the last mark unless pinned. Click or drag inside it to position the cut. The depth slider, Front and Back face are available in the microscope. Uncheck Pin to follow new ink. |
| Watch transport | Space pauses playback. +8 ms advances one 1/120 s step. Choose 0.05× for slow motion. In the lens and section, Liquid shows mobile solvent, Wall shows absorbed water and Fixed shows retained colour. The cyan-to-gold diagnostic scale is logarithmic. |
| Move the light | Daylight, Raking and Golden set the azimuth, elevation, warmth, exposure and window shade. The Window slider sets the strength of the soft shadow cast across the desk. |
| Compare patterns | Plot study clears the current sheet and runs a selected path. Contours combines broad marker passes with carbon curves. Overprint follows the colour studies in [the reference notes](MODEL.md#studio-colour-and-line-references). |
| Save the view | Export PNG writes the current scene and visible section to `exports/` without UI overlays. |

The desk renders at 4,096 × 2,048 with an optional 4,096 × 864 section. The microscope keeps its 2,048 × 1,024 ray budget and 2,048 × 432 section. The window fits these buffers to the available view. The red section markers appear while the pointer is over the sheet.

The brass ruler is part of the desk. The pointer deposits on the writing face even while inspecting a cut or the underside. The back view looks into the sheet from the far face and preserves the X–Y orientation for comparison. Changing the caliper requires a clear sheet.

## Model and rendering

- [Transport kernels](src/gpu/transport.wgsl) generate 1,200 × 800 × 32 sites at 30 µm pitch. Each nominal layer is 15.625 µm at the default 500 µm caliper. Curved strands wander across and between nominal layers. Each sample connects to its two axial neighbours, two transverse neighbours and two neighbouring depths where they exist. Bond lengths and strand radii influence the conductance. The graph approximates contacts. It does not resolve every crossing or enforce excluded volume.
- The 300 g/m² stock uses an assumed solid density of 1.5 g/cm³, giving 200 µm of equivalent solid thickness. The remainder sets the average pore capacity. Water and alcohol move down saturation differences with symmetric conductances. Colour follows the donor liquid with species-dependent mobility. The model also tracks wall uptake, pigment attachment, dye release, evaporation and retained colour. The free surface can temporarily hold more liquid than the nominal pore capacity.
- [The Bevy studio](src/gpu/studio.rs) handles input and stroke footprints on the CPU. GPU compute applies the dose, advances active 8 × 8 columns with a neighbouring tile halo, and renders the result. Explicit steps run at 120 Hz of simulated time. Doses from the same display frame are combined before stepping. A frame can advance at most 12 ticks. Dense marks and high time multipliers can slow playback.
- [The scene shader](src/gpu/scene.wgsl) traces orthographic rays against a procedural paper slab, a brass scale and the wood surface. Noise, surface normals, edge roughness, directional highlights and approximate soft shadows give the materials their relief. The paper view integrates depth-weighted absorption. The microscope intersects individual strand segments. Cached geometric hits are shaded again from the current ink. Colour, shadow and gloss are visual approximations.
- The stock geometry and transport rates are synthetic. The 32 layers are numerical bins in one connected sheet. Penetration times depend on the assumptions and dose. Calibration against a particular sheet, solvent and nib would require measured samples. The CPU version retains the earlier particle and flow overlays and has a separate solver.

## Reproduce the checks

```sh
cargo test --locked
cargo run --locked -- --gpu-proof proofs/gpu
```

The headless run uses the same GPU kernels as the window. It saves [per-layer inventories](proofs/gpu/depth.csv) at 1, 24, 120, 480 and 1,200 ticks. Water includes wall water. Colour values combine mobile and attached amounts in equivalent nanolitres. Depth is the nominal centre of each bin. Totals include evaporated carrier. The checks require finite nonnegative column sums and a balance tolerance of 0.002% with a 1 nL reference floor. Nib tests use the first step as their reference. A separate 6 nL test uses known inputs at four corners and a tile junction.

| Default stock on Apple M5 Pro, Metal | Applied carrier after nib modulation | Layer 32 colour at 4 s | Layer 32 colour at 10 s |
| --- | ---: | ---: | ---: |
| [Indigo stroke](proofs/gpu/fountain-lens-120.png), 0.42 s exposure | 59.622 nL | 0 | 0 |
| [Vermilion soak](proofs/gpu/marker-lens-480.png), 0.60 s exposure | 409.446 nL | 0.0061 nL | [8.912 nL](proofs/gpu/marker-lens-1200.png) |

Both proof exposures are deposited in one batch. They differ in footprint, chemistry and volume. Use matching footprints and loads for comparisons that isolate ink choice.

Short 60-frame window tests after warm-up measured about 118 fps on the desk and 116 fps in the tilted microscope with a single 6.32 mm indigo stroke and the section visible. Another desk run with PNG export ran at 60 fps. These are display rates for this Mac. Larger wet areas require more work. Compare the simulated time in the header with wall time to check playback speed.
