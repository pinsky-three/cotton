# Two full-sheet benchmarks

Run `cargo run --locked -- --art-studio` or choose **Art proofs** above the studio canvas. Select **Bands** or **Contours**. Drag to pan, scroll or pinch over the paper to zoom and double-click to fit.

To see liquid move, enable **Select 36 × 24 mm patch**, drag the sheet under the red rectangle, then choose **Clear sheet & replay patch**. This replaces the current studio drawing. The camera returns to the desk at physical scale. The section follows the nib and the microscope reads the same volume. **Studio** returns without starting a new plot.

## Animate the drawings

Choose **Animate** or press **Space** in Art proofs. Pause with **Space**, drag the timeline to inspect a particular stroke, or choose **Finish** to see the dry print. Pan, zoom and fit work during playback. Selecting a wet patch returns to the finished composition.

To export both silent MP4s, install FFmpeg with the libx264 encoder on your PATH and run

```sh
cargo run --locked -- --art-animation exports/works
```

Each 32-second video runs at 60 fps and holds the completed print for the last two seconds. **bands.mp4** is 2160 × 3080 and **contours.mp4** is 2160 × 3090. The export streams frames to FFmpeg, replacing each destination file only after successful encoding.

The studio and the encoder share one procedural timeline. Lines follow cumulative path length through the tile boundaries. Overlapping marker passes alternate direction and reserve the paper under later colour shapes. The sequence follows recipe order with extra time for heavier outlines. It approximates how the pieces could have been drawn. To study wet transport, use the patch replay described above.

## Reproduce the renders

```sh
cargo run --locked -- --art-preview exports/works
cargo run --locked -- --art-proof exports/works
```

| Recipe | Marks | Full PNG | Nominal sampling |
| --- | ---: | ---: | ---: |
| [Bands](src/gpu/works/bands.plot) | 147 | 13,792 × 19,672 | 2,400 dpi |
| [Contours](src/gpu/works/contours.plot) | 247 | 6,908 × 9,884 | 1,200 dpi |

The first command writes 2,656-pixel-wide previews. The second writes the full sheets in 512-row strips, with sRGB and physical pitch metadata. Both modes use the same [GPU shader](src/gpu/works/print.wgsl) and [cotton functions](src/gpu/cotton.wgsl). The interactive view recomputes the visible area at each zoom. Neither command needs the JPEGs.

Each recipe line gives a six-digit sRGB ink target, a width, then points in a 2,656-unit-wide coordinate system with Y increasing downwards. A zero width closes a wash. Slashes separate knots and a leading tilde requests a smooth curve. Spaces connect chains with straight segments. Line order controls overlap. Geometry was drawn from reference landmarks and some curve centres were refined by measuring dark ridges in the second scan. Hatching uses line segments clipped to the faces. The scans informed colours and path positions. No image samples, texture maps or raster masks are included in the recipes.

**Full sheets** use a dry appearance model. The renderer evaluates stroke footprints, pressure variation, marker streaks, overprints, small coverage gaps and paper relief. Broad colour areas are bounded washes. The display does not integrate the wet history of the entire page.

**Wet replay** clips the paths to the selected patch, splits visible washes into parallel passes 0.4 mm apart, then deposits outlines. The six solver channels approximate the ink colours. The nib sizes, carrier, dose and drawing sequence are modelling choices. The resulting wet image will differ from the dry print. A scan alone cannot identify the original transport rate or penetration depth.

## Measure the fit

The optional scorer requires NumPy, OpenCV and the two supplied JPEGs in order. It reads the preview files and reports metrics only.

```sh
python3 tools/compare_art.py exports/works path/to/bands.jpg path/to/contours.jpg
```

| Preview | Mean absolute channel error at 2,656 px | Edge precision / recall at 0.15 mm | Edge precision / recall at 0.50 mm |
| --- | ---: | ---: | ---: |
| Bands | 12.47 / 255 | 61.5% / 60.9% | 89.4% / 92.0% |
| Contours | 13.68 / 255 | 59.2% / 62.9% | 83.6% / 88.9% |

Precision counts the fraction of synthetic edge pixels within the stated distance of a scan edge. Recall checks the reverse direction. The scorer uses blurred luminance and Canny edges to reduce sensitivity to individual fibres. Faint lines can fall below the threshold. The margin contributes to the colour average. These are fits to the two calibration works. They do not validate unrelated drawings or the physics of wet ink. Individual fibre positions, marker streaks, faint lines and small gaps still differ.
