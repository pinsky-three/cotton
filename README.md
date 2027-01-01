# Cotton · Pinsky Studio

[MIT for software](LICENSE) · [Artwork and logos © Bregy Malpartida, all rights reserved](LICENSES.md)

An interactive Bevy 0.18.1 experiment in what happens between a plotting pen and a sheet of 300 g/m² cotton paper. The window looks at a **36 × 24 mm patch**. All ink and paper coefficients are provisional. Use the studies to form hypotheses and plan measurements.

## Browser studio

The [web app](web/) runs locally in your browser. Use **Bands** or **Contours**
to replay a drawing, **Conformal** to change six maps and combine their layers,
or **Tinta libre** to draw with three pens on a 14.4 × 9.6 mm patch. Export
the current frame with **PNG**. Artwork rights are [reserved](LICENSES.md).

The Rust WebAssembly build shares the desktop path parser, conformal equations,
stroke timing and tile lists. WebGPU runs the original dry print shaders.
Canvas 2D approximates the grain and marker passes when WebGPU is unavailable.
Freehand drawing uses the CPU surface solver with 30 µm cells and 1/120 s
steps. The 3D volume, microscope, full print resolution and vector exports
remain in the desktop app.

### Run the web app

From this repository alone, build the Railway image and open
[localhost:8080](http://localhost:8080).

```sh
docker build -t cotton-studio .
docker run --rm -p 127.0.0.1:8080:8080 cotton-studio
```

The root Dockerfile builds the pinned Rust dependencies and serves the static
files with Caddy on `PORT` (default 8080). The health endpoint is `/healthz`.
No GPU or user storage is required on the server. To test the WASM API separately,
install Rust and Node.js and run the following commands.

```sh
rustup target add wasm32-unknown-unknown
cargo build --manifest-path web/Cargo.toml --target wasm32-unknown-unknown --release --locked
node web/test.mjs
```

## Fresh checkout

Use Git and a current stable Rust toolchain. Clone the three public repositories into the same parent directory. Cotton embeds a plot from [Axioms](https://github.com/pinsky-three/axioms) at compile time and uses the Rust geometry library from [Pinsky Type](https://github.com/pinsky-three/pinsky-type).

```sh
git clone https://github.com/pinsky-three/cotton.git
git clone https://github.com/pinsky-three/axioms.git
git clone https://github.com/pinsky-three/pinsky-type.git
cd cotton
cargo run --locked
```

The tested companion revisions are [Axioms c6b2598](https://github.com/pinsky-three/axioms/tree/c6b2598a3082f4edbb240c0d1292c843bb551c5a) and [Pinsky Type 2fab70e](https://github.com/pinsky-three/pinsky-type/tree/2fab70ee7bce66cad0a892c791588d2a61669589). For a CPU-only test run, use `cargo test --locked --no-default-features`.

## Instagram drawings

Open [Bands and Contours](ART.md#still-frames-for-a-carousel) for the painting sequences or [Conformal](ART.md#conformal-views-on-natural-paper) for 19 views of the completed drawing. The [frame schedules and parameter track](examples/carousels/) reproduce the underlying renders without the original scans. These exports use the dry optical model. Wet ink transport runs on a selected patch.

## Full-sheet artwork

Open **Marea** with `cargo run --locked -- --conformal` or **Contracorriente** with `cargo run --locked -- --contracorriente`. In **03 Conformal**, switch between six families, adjust eight sliders, toggle individual layers and choose a second map as an underlay. Try **New variation** or enter precise values. **Save drawing** exports the full PNG, layered SVG, plot paths and settings. Use **Open saved drawing** to continue editing. [Conformal studies and equations](ART.md#conformal-studies)

Run `cargo run --locked -- --art-studio` to inspect all eight sheets or replay a selected area on the wet volume. Press **Space** to animate a print or scrub the timeline to inspect a stroke. Export the five new presets with `cargo run --locked -- --conformal exports/studies` or all eight MP4s with `cargo run --locked -- --art-animation exports/works` (requires FFmpeg with libx264). See [rendering and comparison instructions](ART.md).

## Inspect the scan studies

Run `cargo run --locked -- --scan-study` or choose **Scan study** in the toolbar. **Plot study → Peach return** and **Scan swatches** offer two more comparisons. [Reference measurements and limits](SCANS.md)

## Draw on the GPU sheet

Run `cargo run --locked` from this directory to open a blank sheet on the walnut desk. Drag on the paper and watch the section below. Press **M** over the mark or click **Fibres**. Click anywhere in the section to inspect that depth, or choose **Back face** in the microscope. Press **M** again to return to the desk.

Press **O** to [orbit the desk](proofs/gpu/orbit.png) with a drag or a two-finger swipe. Press **O** again to draw. You can also hold **Option** and drag for temporary orbit. **Esc** restores the centered overhead view. **C** hides the live section for more drawing space.

**Marker soak** clears the sheet and applies a large vermilion dose at the centre. Look for the first colour near the back after about four simulated seconds at the default settings. **Plot study → Contours** draws three marker sweeps and twelve carbon lines. Try **Raking** or **Golden** as they dry.

![Contour study on the 3D desk](proofs/gpu/contours.png)

[GPU controls, performance and model](GPU.md) · [Microscope](proofs/gpu/microscope.png) · [Back face after 10 s](proofs/gpu/marker-lens-1200.png) · [Depth measurements](proofs/gpu/depth.csv)

The GPU version uses about 3.3 GB of device buffers and needs a large storage binding limit. Use `cargo run --locked -- --cpu` for the previous surface model, including particle tracers and flow arrows. The remainder of this page documents that version.

## CPU reference model

[Desktop view](proofs/desktop.png) · [Wet crossings](proofs/crossings.png) · [Speed measurements](proofs/speed.csv) · [Model and calibration](MODEL.md)

## Follow a stroke

Run `cargo run --locked -- --cpu` in this folder. Select **Fountain**, draw a short line, then press **M** over its edge. This brings the same wet mark to 84×. The **3D fibres** button instead targets the last place you drew. Drag on the small sheet map to change the field or scroll up to 360×. Press **M** again to fit the sheet.

Press **Tab** to hide the controls and use the whole window. Press it again to restore them. In the microscope, hold **Shift** and right-drag to orbit, or adjust **Tilt** and **Rotate**. **T** toggles between overhead and oblique views. Lower **Section** to clip the upper mesh and see liquid on deeper strands. The actual wetting continues above the cut.

Enable **Particles** to see sampled solvent paths. Each cyan dot follows a connected 3D path, with gold on a transfer between strands. The samples are passive and disappear as liquid evaporates, enters a wall or drains into the sheet. [Marker with tracers](proofs/microscope/marker-particles.png) · [3D crossing](proofs/microscope/stroke-3d.png) · [Same tick at 32 µm](proofs/microscope/stroke-section.png)

Turn on **Flow** for liquid transfers. The cyan arrows follow a strand and gold arrows cross between strands. To catch a fast front, press **Space** as you lift the pen, zoom in, select **0.05×**, then resume or use **+8 ms**. Return to 1× for normal freehand deposition. Neither zoom nor pan resets the clock.

| 8 mm fountain stroke | Edge of the stroke at 84× in a separate run |
| --- | --- |
| [![Sheet view](proofs/desktop.png)](proofs/desktop.png) | [![Tilted microscope](proofs/microscope/desktop.png)](proofs/microscope/desktop.png) |

**Overprint** runs a study inspired by Grid Deformations. Watch cyan cross ochre and crimson, then watch the carbon nib follow the paper relief. The [sample comparisons](MODEL.md#studio-colour-and-line-references) explain the colour choices and remaining differences.

![Marker passes with fine carbon contours](proofs/overprint.png)

## Fibre microscope

[Research and implementation review](FIBRE-RESEARCH.md) · [Tilted microscope](proofs/microscope/desktop.png) · [Drop measurements](proofs/microscope/microdrop.csv) · [Flow data](proofs/microscope/flow.csv)

From this directory, start the repeating indigo experiment with

```sh
cargo run --locked -- --cpu-microscope
```

The microscope opens at 84× with one 32 pL pulse at 1× time. **Replay drop** clears the sheet and repeats the dose using the selected ink. Change Carbon, Indigo or Vermilion to compare the same source. **Loop** starts each trial on a clear sheet every 2.5 simulated seconds. A manual deposit ends the loop. Choose 0.05× for the first few junctions, or press Space and use **+8 ms** for a single 1/120 s step.

- In the regular app press **M** or click **3D fibres**. Scroll over the area of interest to zoom up to 360×. Crossing 24× switches the view from the continuum grid to individual simulated strands. Right-drag to pan and use **Fit** to return to the whole sheet.
- In **Microdrop**, click a visible fibre to add a pulse. A click in a gap snaps to a nearby sample. **Draw** uses the chosen nib. Set load to zero for a clear pass. A 0.30 mm nib fills most of the 84× field.
- **Ink** shows the colour. **Film** shows mobile liquid. **Wall** shows absorbed water. **Fixed** shows immobilized colour. **Arrival** maps when each site first crossed the wetting threshold, measured from the start of the sheet. Hover for numbers. **Flow** overlays the last step's liquid transfers. Cyan follows a strand and gold crosses a contact.
- **Export PNG** in microscope mode captures the selected layer and field without the cursor, arrows or scale bar. Ordinary PNG export still captures the whole sheet. Generate the microscope experiment without opening a window with `cargo run --locked --no-default-features -- --micro-proof proofs/microscope`.

The grid and surface fibres share a single solvent and colour budget. Free ink reaches the exposed strands, liquid drains to the pores, and wet pores can feed the strands again. The microscope follows a synthetic surface network. The wall display measures modelled water uptake, without resolving internal cell-wall geometry or the motion of individual molecules. The GPU presents the image. The fixed-step solver and microscope projection run on the CPU. Dense full-sheet strokes can slow playback.

## Run the full sheet

From the pinsky-three directory, with the adjacent Axioms and Pinsky Vertical projects in place, run

```sh
cd cotton
cargo run --locked -- --cpu
```

The window opens with a blank, stationary sheet in Draw mode. Pause with Space, hover to probe the layers, scroll to magnify and right-drag to pan. **Fit** returns to the full sample. **Export PNG** writes the current view at 2400 × 1600 in paper mode or 1440 × 960 in the microscope to this project's exports folder, without the interface or zoom crop.

- **Clear sheet** keeps the paper settings and the same fibre pattern. Left-drag to draw. Holding still deposits ink. Drawing interrupts a running plot. Pausing stops deposition too.
- Select a pen to restore its tip, flow, ink, angle and load. Then choose another ink to isolate chemistry from contact geometry. Set **Load** to zero for clear carrier. Carbon and indigo use water. Vermilion, cyan, ochre and crimson use the alcohol model. Angle rotates the elliptical and chisel footprints.
- Set caliper while the sheet is clear or dry. Sizing resists wetting, tooth controls effective roughness and humidity slows water loss. Replay the same study after changing one variable. A study button clears the sample before running.
- Plot time uses fixed 1/120 s steps. The time multiplier changes playback and freehand exposure per wall second. Freehand events are sampled per frame. Use plot studies for reproducible speeds.

## Performance

The CPU scene has 6,476,584 sites and 1,789,436 inter-strand contacts across the full 36 × 24 mm sheet. Only wet sites take transport steps. A dry stain retains its colour and can rewet. The [solver and rendering notes](MODEL.md#performance-and-tracers) explain the active set, parallel geometry cache and partial texture uploads.

Short live trials on the development Mac used a maximized Bevy window and an 8 mm horizontal dose delivered over the footprint in one call with 0.3333 s exposure. Both cameras ran separately. Times exclude startup. These are examples, not a sustained frame-rate guarantee.

| Trial | Paper | Tilted microscope at 84× | Active sites at end of microscope trial |
| --- | ---: | ---: | ---: |
| Fountain, 60 frames | 120 fps | 107 fps | 22,655 |
| Marker with tracers, 30 frames | 86 fps | 64 fps | 58,173 |

The headless `--micro-proof` timing uses a moving 8 mm fountain stroke, particle tracking, 120 simulation ticks and 60 renders. It excludes window presentation. The live fps counter measures display frames. Compare the simulated seconds in the header with wall time to detect slowdown on dense drawings.

## Studies

The studies keep their original 18 × 12 mm physical window, centred on the new sheet at 2×. Choose **Fit** to use the surrounding paper.

| Study | What to compare |
| --- | --- |
| [Overprint](proofs/overprint.png) | Cyan painted across two bands, then an outer contour and three hairlines. |
| [Crossings](proofs/crossings.png) | A broad alcohol stroke, seven fine carbon curves and one aqueous dye loop, laid down in that order. |
| [Speed test](proofs/speed-test.png) | Three 3.6 mm strokes per pen at 10, 25 and 50 mm/s. Compare the [60 s result](proofs/speed-60s.png) with the [core](proofs/speed-core.png) and [fibres](proofs/speed-fibres.png) just after plotting. |
| [Corner dwell](proofs/corner-dwell.png) | Compare the diameter and darkness at each turn. Watch the film during a pause at 0.25×. |
| [Rewet](proofs/rewet.png) | Five seconds after laying down the last line, sweep clear water down the centre column and clear alcohol down the right. The left stays untouched. Check the [result five seconds later](proofs/rewet-5s.png). |
| [Axioms](proofs/axioms.png) | A 1:1 crop of the existing plotter program, X 113–131 mm and Y 124–136 mm. The file uses 2000 mm/min. Adjust pen and feed, then click Axioms again. |
| [Pinsky](proofs/pinsky.png) | The 15 stroke axes from Pinsky Vertical, mapped by the exponential function. The three accent strokes use vermilion with increased flow. Replot to apply a new pen or feed. |

The first four studies prescribe their pens. Overprint also uses preset pens. All seven studies use the current paper. Each false-colour view uses the same square-root scale with white at 12 µm equivalent depth or more. The numerical probe remains unclipped. **Film** combines the surface film and liquid on resolved fibres, **Pores** is near-surface mobile liquid, **Fibres** is absorbed water, **Core** is deeper pore liquid and **Fixed** is immobilized colour at both depths.

## Reproduce the results

```sh
cargo run --locked --no-default-features -- --proof proofs
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

The first command runs the same Rust solver and renderer without the window. It refreshes the named proof images and speed.csv. The desktop screenshot is a separate capture of the Bevy window. On the test Mac, Bevy Egui automatically used its Metal fallback. Cargo also reports a future compatibility warning for the transitive block 0.1.6 dependency.

## How this connects to the archive

The [Axioms generator](https://github.com/pinsky-three/axioms/blob/c6b2598a3082f4edbb240c0d1292c843bb551c5a/crates/engine/src/generators.rs) makes a single series, including the links between columns. This experiment compiles the [archived G-code](https://github.com/pinsky-three/axioms/blob/c6b2598a3082f4edbb240c0d1292c843bb551c5a/plot_example.gcode) into a path and preserves those links. It reads the XY moves of this specific single-polyline file, skips time outside the crop and assumes instant pen lifts. It never controls hardware.

The [Pinsky Vertical library](https://github.com/pinsky-three/pinsky-type/blob/2fab70ee7bce66cad0a892c791588d2a61669589/surfaces/rust/src/lib.rs) is a local Cargo dependency. The studio print viewer supplied the starting idea for thread relief. Here, that relief participates in contact and flow. Natural and Eye provided Bevy precedents. This app has its own manifest and lockfile so the older projects keep their existing engine versions.

The archived technical record describes 290 g/m² pigment drawings. The studio notes about plotter turns motivated the dwell study. Neither source supplies calibration data for the new stock.
