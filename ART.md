# Full-sheet artworks

Run `cargo run --locked -- --art-studio` or choose **Art proofs** above the studio canvas. Choose **Bands**, **Contours** or **03 Conformal**. Drag to pan, scroll or pinch over the paper to zoom and double-click to fit.

To see liquid move, enable **Select 36 × 24 mm patch**, drag the sheet under the red rectangle, then choose **Clear sheet & replay patch**. This replaces the current studio drawing. The camera returns to the desk at physical scale. The section follows the nib and the microscope reads the same volume. **Studio** returns without starting a new plot.

## Conformal studies

Open **Marea** with `cargo run --locked -- --conformal`. Use the arrows or the name above **New variation** to switch families. Each has its own slider labels, starting values and four ink layers. Switch layers on or off to isolate a structure. At least one stays on. **Underlay** adds the fine field of a preset beneath the drawing. Its rotation follows the main phase at a slower rate. Try switching off **Field** in Marea to see the waves over Órbita alone.

| Drawing | Construction | Layers |
| --- | --- | --- |
| Contracorriente | Shifted reciprocal with two Joukowski terms | Field, Mesh, Rims, Arcs |
| Vórtice | Complex exponential of a tilted strip followed by a Möbius bend | Field, Coil, Ribs, Eyes |
| Marea | $z + a\sin(kz+c) + b\sin(1.13z+\phi)$ | Field, Waves, Ribs, Loops |
| Órbita | Tangent circles under $z/(1+cz)$ | Field, Discs, Ticks, Hubs |
| Falla | Elliptical contours under $\log z + az$ | Field, Banks, Ribs, Isles |
| Roseta | $z+cz^2+az^5$ | Field, Petals, Veins, Seeds |

The [five new generators](src/gpu/works/contracorriente/families.rs) compute motifs in parameter space and map each stroke before the nib moves. The table omits final placement and scale. The complex functions preserve angles on regular branches with nonzero derivative. The source grid, projection and nib drift can also change the angles you see. The pen lifts across discontinuities.

Run `cargo run --locked -- --conformal exports/studies` to write the five new presets into separate folders named vortice, marea, orbita, falla and roseta. Each contains a full dry PNG, preview, SVG with named layers and carbon plot paths.

### Explore a new drawing

Drag a slider or click its number to enter an exact value. The drawing updates during the gesture. **New variation** changes the eight values while keeping the chosen family, layers and paper. **Undo** and **Redo** step through changes, one step per drag. **Reset** restores the current family's preset on indigo paper. **Hide controls** makes room for the drawing.

Press **Space** to animate the current geometry. The pen order and the selected wet patch follow the latest parameters. The live display uses the dry shader. Switching to a wet patch runs the carbon solver for that region.

**Save drawing** records the 7,086 × 7,086 dry print, layered SVG, carbon plot paths and exact settings under `exports/contracorriente/0001/`, incrementing the folder number for later saves. You can keep editing during export. Wait for confirmation before closing Cotton. **Open saved drawing** restores the family, sliders, layers, underlay and paper across sessions. Older saves open as Contracorriente. Command-line exports use presets.

## Contracorriente

Open the square print with `cargo run --locked -- --contracorriente`. **Use carbon** and **Use ivory** switch the dry preview between natural and indigo paper. Wet patch replay always uses carbon on natural stock.

| Control | Effect on the sheet |
| --- | --- |
| Real and Imaginary | Set the two components of $c$ in $f(z)=1/(z+c)$. The pole is at $-c$. |
| Surface twist | Sets the associate angle $\theta$ in radians before projection. |
| Inner opening | Changes the coefficient of $1/w$ before inversion. |
| Outer opening and Outer angle | Change the magnitude and phase of the coefficient of $1/q$ after inversion. |
| Rotation and Scale | Turn or resize the drawing inside the square. Pan and zoom only change the inspection view. |

### Original equations

The [generator](src/gpu/works/contracorriente.rs) draws a grid on the catenoid–helicoid associate surface from Pinsky Type. It uses 24 meridians and 14 radial intervals. Each of the 15 panels occupies a rectangle in this grid. Some windows interrupt the grid, others carry a finer mesh. Their borders follow the same equations as the thin lines.

For chart coordinates $(a,b)$, take $u=2\pi a/24$, $v=0.24+2.33 b/14$ and $\theta=-0.82$. The axial projection $w=Z+iX$ is $e^{iu}(\cos\theta\cosh v-i\sin\theta\sinh v)$. With $s=1.58e^{1.25i}$, the planar map is

$$
f(t)=\frac{1}{t+0.01+0.01i},\qquad
q=f(w+0.443/w+s),\qquad
h=q+\frac{0.0171e^{1.94i}}{q}-\frac{0.5}{s}.
$$

The shifted reciprocal comes from *Conformal Twist Mapping* (2). Two Joukowski terms shape the openings. The complex functions preserve angles where regular with nonzero derivative. The initial projection and the final pen drift can change angles. The generator rotates and fits $h$ to paper, lifts the nib at gaps and resamples by distance. Four sine waves give the nib a small lateral drift. The dry shader varies pressure, coverage and fibre relief.

```sh
cargo run --locked -- --contracorriente exports/works
cargo run --locked -- --art-animation exports/works contracorriente
```

The first command writes the ivory PNG and preview, a 7,040 × 7,040 carbon PNG, an editable ivory SVG and a carbon `.plot` file. Both vector files store sampled trajectories without the paper shading. The Rust equations are the source. All exports run without the references.

For the [carbon print](src/gpu/works/edition.rs), 40 independent, overlapping 36 × 24 mm patches cover a nominal 150 mm square. Each patch receives its entire dose before 120 transport steps through 32 layers. The centre of each patch contributes to the print with a shared paper texture coordinate system. The result shows one second of transport at equal ink age. To see the effect of stroke order and timing, use live wet replay.

## Animate the drawings

Choose **Animate** or press **Space** in Art proofs. Pause with **Space**, drag the timeline to inspect a particular stroke, or choose **Finish** to see the dry print. Pan, zoom and fit work during playback. Selecting a wet patch returns to the finished composition.

To export all eight silent MP4s, install FFmpeg with the libx264 encoder on your PATH and run

```sh
cargo run --locked -- --art-animation exports/works
```

Each 32-second video runs at 60 fps and holds the completed print for the last two seconds. **bands.mp4** is 2160 × 3080 and **contours.mp4** is 2160 × 3090. The six conformal films are 2160 × 2160. Append the lowercase artwork name without accents to export just that film, for example `--art-animation exports/works orbita`. The export streams frames to FFmpeg, replacing each destination file only after successful encoding.

The studio and the encoder share one procedural timeline. Lines follow cumulative path length through the tile boundaries. Overlapping marker passes alternate direction and reserve the paper under later colour shapes. The sequence follows recipe order with extra time for heavier outlines. It approximates how the pieces could have been drawn. To study wet transport, use the patch replay described above.

### Still frames for a carousel

Use `--art-frames DIR NAME MARK...` to sample the same painting timeline at specific marks. The command writes numbered 2,656-pixel-wide PNGs in argument order, using one fixed view. Zero gives blank stock. For example, 32.6 shows 32 finished marks and 60% of the next pass. The last mark gives the complete dry preview.

The [Bands](examples/carousels/bands.txt) and [Contours](examples/carousels/contours.txt) schedules start with blank paper for a separate instruction cover. Frames 02 through 20 show the painting. The commands below produce the uncropped source images.

```sh
cargo run --locked -- --art-frames exports/bands-stills bands $(cat examples/carousels/bands.txt)
cargo run --locked -- --art-frames exports/contours-stills contours $(cat examples/carousels/contours.txt)
```

### Conformal views on natural paper

`--art-views DIR TRACK.csv` recomputes the complete Contracorriente drawing for each row of a parameter track. It uses the studio's carbon mode and the dry optical shader. All four drawing layers stay on, the paper coordinates stay fixed and each numbered output is a 2,656 px square. A change of the pole or opening can send part of a panel outside that square.

```csv
real,imaginary,twist,inner,outer,phase,rotation,scale
0.01,0.01,-0.82,0.443,0.0171,1.94,1.67,1.57
0.14,-0.08,-0.70,0.51,0.022,1.68,1.81,1.65
```

Each row uses the eight slider values in studio order. Angles are in radians. The export checks every row against the slider limits before rendering. The [track](examples/carousels/views.csv) samples 19 positions along a closed path. To render it from the repository root, run

```sh
cargo run --locked -- --art-views exports/views examples/carousels/views.csv
```

The optional [path generator](examples/carousels/path.mjs) shows how the eight parameters vary with time. Run `(cd examples/carousels && node path.mjs)` to regenerate the CSV.

The carousel uses the central 1,992 × 2,656 area of each square. The first image is a separate gesture guide. Its detail comes from the first view in the track.

## Reproduce the renders

```sh
cargo run --locked -- --art-preview exports/works
cargo run --locked -- --art-proof exports/works
```

| Artwork | Marks | Full PNG | Nominal sampling |
| --- | ---: | ---: | ---: |
| [Bands](src/gpu/works/bands.plot) | 147 | 13,792 × 19,672 | 2,400 dpi |
| [Contours](src/gpu/works/contours.plot) | 247 | 6,908 × 9,884 | 1,200 dpi |
| [Contracorriente](src/gpu/works/contracorriente.rs) | 293 | 7,086 × 7,086 | 1,200 dpi |
| Vórtice | 240 | 7,086 × 7,086 | 1,200 dpi |
| Marea | 280 | 7,086 × 7,086 | 1,200 dpi |
| Órbita | 826 | 7,086 × 7,086 | 1,200 dpi |
| Falla | 386 | 7,086 × 7,086 | 1,200 dpi |
| Roseta | 231 | 7,086 × 7,086 | 1,200 dpi |

The first command writes 2,656-pixel-wide previews. The second writes the full sheets in 512-row strips, with sRGB and physical pitch metadata. Both modes use the same [GPU shader](src/gpu/works/print.wgsl) and [cotton functions](src/gpu/cotton.wgsl). The interactive view recomputes the visible area at each zoom. Neither command needs the JPEGs.

Each recipe line gives a six-digit sRGB ink target, a width, then points in a 2,656-unit-wide coordinate system with Y increasing downwards. A zero width closes a wash. Slashes separate knots and a leading tilde requests a smooth curve. Spaces connect chains with straight segments. Line order controls overlap. For Bands and Contours, geometry was drawn from reference landmarks and some curve centres were refined by measuring dark ridges in the second scan. Hatching uses line segments clipped to the faces. The scans informed colours and path positions. No image samples, texture maps or raster masks are included in the recipes.

**Art proof PNGs** use a dry appearance model. The renderer evaluates stroke footprints, pressure variation, marker streaks, overprints, small coverage gaps and paper relief. Broad colour areas are bounded washes. The display does not integrate the wet history of the entire page.

**Wet replay** clips the paths to the selected patch, splits visible washes into parallel passes 0.4 mm apart, then deposits outlines. The six solver channels approximate the ink colours. The nib sizes, carrier, dose and drawing sequence are modelling choices. The resulting wet image will differ from the dry print. A scan alone cannot identify the original transport rate or penetration depth.

## Measure the fit of Bands and Contours

The optional scorer requires NumPy, OpenCV and the two supplied JPEGs in order. It reads the preview files and reports metrics only.

```sh
python3 tools/compare_art.py exports/works path/to/bands.jpg path/to/contours.jpg
```

| Preview | Mean absolute channel error at 2,656 px | Edge precision / recall at 0.15 mm | Edge precision / recall at 0.50 mm |
| --- | ---: | ---: | ---: |
| Bands | 12.47 / 255 | 61.5% / 60.9% | 89.4% / 92.0% |
| Contours | 13.68 / 255 | 59.2% / 62.9% | 83.6% / 88.9% |

Precision counts the fraction of synthetic edge pixels within the stated distance of a scan edge. Recall checks the reverse direction. The scorer uses blurred luminance and Canny edges to reduce sensitivity to individual fibres. Faint lines can fall below the threshold. The margin contributes to the colour average. These are fits to the two calibration works. They do not validate unrelated drawings or the physics of wet ink. Individual fibre positions, marker streaks, faint lines and small gaps still differ.
