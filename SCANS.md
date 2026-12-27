# Cotton scan studies

Open **Scan study** in the desk toolbar, or run `cargo run --locked -- --scan-study`. The study lays down the peach and olive passes, then traces the dark contours. Allow about 22 simulated seconds for the paths to finish. **Plot study → Frame both bands** fits the full reference crop without resetting the simulation or moving the section probe. Use **Plot study → Peach return** for the second curve or **Plot study → Scan swatches** for controlled strokes. Starting a new plot clears the sheet. The camera can move while the plot runs.

**Scan light** gives a neutral inspection view with the window shade disabled. The three additional swatches load a marker tip, angle, flow and dye mix. Their measured colours are targets under those settings. Drawing speed, overlapping passes, paper settings and lighting affect the actual result.

## What the two scans support

Scan 2 is 6,488 × 10,104 pixels at 1,200 dpi. Scan 3 is 12,976 × 20,208 pixels at 2,400 dpi. Both describe the same finished sheet, about 137.3 × 213.9 mm according to the scanner metadata. They provide two sampling pitches, about 21.2 and 10.6 µm. Those numbers describe pixel spacing. The actual optical resolution is unknown.

Seven landmarks showed a small offset. For the paired captures the second field centre uses twice the X coordinate and twice the Y coordinate after subtracting 1.85 Scan 2 pixels. A few features can still differ by a pixel. Measurements use sRGB values from the scans themselves to avoid display and screenshot colour conversions.

## Check the fit

Run `cargo run --locked -- --scan-proof exports/scan-check` to render six square fields and one rectangular comparison using the GPU solver. The square fields are 2,048 pixels across. The rectangular view covers approximately 18.87 × 13.96 mm, centred 2.00 mm right and 0.95 mm above the 8 mm field centre. This matches the supplied crop by image registration to Scan 2. The swatches run at 32 mm/s. The headless check applies each plot step separately and runs five simulated seconds after the last stroke. The interactive window may batch several steps per frame. The junction and return are approximations in millimetres with independent fill and contour paths. They preserve selected overshoots, a variable line width and an open corner. There is no embedded scan texture.

| Patch | Scan 2 median RGB | Scan 3 median RGB | Simulated swatch median RGB |
| --- | --- | --- | --- |
| Bare paper | 245, 241, 235 | 245, 241, 235 | 244, 241, 234 |
| Olive | 136, 152, 46 | 136, 152, 49 | 135, 152, 48 |
| Peach | 243, 150, 100 | 242, 151, 102 | 242, 151, 102 |
| Orange | 236, 75, 36 | 236, 78, 38 | 236, 76, 39 |

These are small calibration patches from the same work. The two-band drawing uses a lighter olive pass than the swatch. In the right band, a patch centred at (2090, 825) in the supplied 2284 × 1690 crop spans 160 × 350 crop pixels. At the corresponding location in Scan 3, the standard deviation of the arithmetic mean of the sRGB channels is 12.9, compared with 12.6 in the GPU proof. The desktop capture uses Display P3, so the colour measurements above use the original sRGB scans. This comparison checks local contrast only.

The paper shader combines a broad surface relief with short, tapered fibre highlights and shadows. It samples the same paper coordinates at every zoom. Small variations in reflected light simulate partial pigment coverage. The fibre highlights are procedural. They do not resolve individual transport paths below the 30 µm grid spacing. A centre-weighted filter samples the four neighbouring positions one grid pitch away to approximate lateral light scattering.

For the edge check, take a short near-horizontal contour on bare paper. In each column count pixels below 210 and below 142 on the arithmetic mean of the three 8-bit RGB channels. Half the difference in widths estimates the transition on one side. Median transitions across five sampled contours were 0.069–0.085 mm in the two scans. The simulated technical stroke measures about 0.041 mm, down from 0.070 mm in the previous render. This gives a crisper appearance than the measured scan transition. The simulated contours still vary less in width and coverage than the drawing. The threshold measure includes scanner blur, granulation and local gaps. It cannot isolate the physical spread of the liquid.

The finished work does not establish ink brand, solvent chemistry, nib pressure, drawing order, transport rate or penetration depth. The added recipes use the existing alcohol dye channels as a modelling choice. Through-thickness transport, the section and the microscope remain experimental. The scans and desktop screenshots stay outside the repository.
