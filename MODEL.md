# Model and experimental protocol

This document covers the CPU reference model. See [the GPU model](GPU.md) for the current 32-layer solver and studio.

## What is established

A pen supplies liquid to a moving contact. Wicking competes with viscous resistance, and speed changes the time available to deposit liquid. [Hydrodynamics of Writing with Ink](https://journals.aps.org/prl/abstract/10.1103/PhysRevLett.107.264501) studied a capillary writing on a model substrate. That experiment motivates the moving source.

Water can fill interfibre pores before entering cellulose fibres. [Pore-Fiber Transport Dynamics of Aqueous Cosolvent Solutions in Paper](https://doi.org/10.1021/acs.langmuir.4c01965) studies swelling and the influence of formulation. [Chromatographic Effects in Inkjet Printing](https://pmc.ncbi.nlm.nih.gov/articles/PMC8515847/) examines unsaturated flow, fixation and how dyes lag a solvent front. These studies motivate separate inventories. Their substrates and fluids differ from the present target.

Grammage gives dry mass per area. It leaves surface treatment, texture and thickness undetermined. For example, [Arches Aquarelle](https://arches-papers.com/arches-range-of-papers/watercolor-and-wet-techniques/arches-aquarelle/) has gelatin sizing through the sheet, while [Hahnemühle Expression](https://www.hahnemuehle.com/en/artist-papers/natural-line/p/Product/show/22/933.html) specifies surface sizing. The app uses a generic sized cotton sheet. No preset has been fitted to a brand.

## Implemented approximation

The [solver](src/model.rs) uses finite volumes, two mobile solvents, six colour inventories and a fibre-water reservoir. The grid is 1200 × 800 with 30 µm spacing. Simulated time advances by 1/120 s. Equivalent liquid thickness in µm times cell area in mm² gives nL. Colour is tracked in equivalent volume of stock ink at unit load. Absolute pigment mass would require measured concentration.

1. **Structure.** With assumed solid density 1.50 g/cm³ and caliper H in µm, the mean-field void fraction is φ = 1 − 300/(1.50 H). At H = 500 µm this gives 0.60. Local openness modulates capacity. The upper compartment gets 10% and the core 90%. [Paper generation](src/paper.rs) uses seed 137, multiscale formation and curved thread segments. Subcell relief affects contact, lighting and surface head. A local orientation tensor directs wicking. The exposed paths also determine fibre transport at 15 µm intervals.
2. **Supply.** Integrate Q dt over a normalized moving disk, ellipse or rounded chisel. Contact height perturbs the footprint. Rigid tips below 0.22 mm can partially lose contact over hollows after footprint normalization. The local dose is divided by 1 + h/65, where h is free film thickness in µm. This empirical backpressure limits a stationary blot. A footprint clipped by the patch loses its outside fraction. Subsequent transport uses sealed edges.
3. **Film.** Conservative face transfers follow differences in liquid height plus relief. A 1.15 µm pinning threshold and bounded cubic mobility approximate thin-film spreading. The model omits a resolved contact angle, the meniscus inside the nib and surface tension gradients.
4. **Pores.** A sizing-dependent kinetic rate feeds the upper pores. Their lateral flux uses a reduced Richards equation with saturation S = pore volume / capacity. The effective diffusivity is D = k |dPc/dS| (0.12 + 0.88 S) / (φ μ). The code converts m²/s to mm²/s. Intrinsic permeability starts at 4 × 10⁻¹⁵ m², effective pressure slope at 16 kPa before sizing, and viscosity interpolates between 2.4 and 1.4 mPa·s with alcohol volume fraction. The eight-neighbour stencil weights axial faces by 2/3 and diagonals by 1/6. The dimensionless transfer coefficient is limited to 0.24 before weighting, which caps total outgoing volume at 80% per step. This limiter reduces effective diffusivity at high mobility.
5. **Depth and drying.** Positive saturation contrast drives drainage into the core. There is no upward return or lateral core flow. Water partitions into a 42 µm equivalent fibre reservoir. Surface loss coefficients start at 3.2(1 − RH) µm/s for water and 11 µm/s for alcohol, multiplied by their liquid fractions. Deeper loss is reduced. This ignores solvent activity corrections, heat transfer and ambient airflow. Fibre uptake is a proxy for swelling. The grid does not deform or buckle.
6. **Colour.** A fraction of each mobile colour follows a pore transfer. The rest stays with the donor. Kinetic binding immobilizes colour and a matching carrier can release dye. Carbon stays fixed once bound. Drying fixes any remaining colour. These are simplifying chemistry assumptions, especially for mixed solvents, proprietary binders and alcohol markers.
7. **Optics.** [Rendering](src/render.rs) adds RGB optical depths, attenuates the contribution of buried ink and applies exponential absorption over warm paper. Moisture darkens the substrate, surface liquid adds reflected light and relief modulates illumination. Absolute reflectance, metamerism, individual pigment particles and backside visibility remain uncalibrated.

| Default | Contact | Flow | Pore mobility fraction | Binding rate |
| --- | --- | ---: | ---: | ---: |
| Carbon pigment in water | 0.30 mm disk | 68 nL/s | 0.19 | 9.5 s⁻¹ |
| Hairline carbon | 0.10 mm disk | 11 nL/s | 0.19 | 9.5 s⁻¹ |
| Indigo dye in water | 0.48 mm ellipse, minor axis 74% | 142 nL/s | 0.86 | 0.85 s⁻¹ |
| Vermilion dye in alcohol | 1.80 mm chisel, minor axis 33%, 32° | 680 nL/s | 0.98 | 0.28 s⁻¹ |

Cyan, ochre and crimson share the vermilion carrier and kinetics with separate optical responses. Choosing a swatch preserves nib shape and flow.

All values in the implementation above are starting assumptions or numerical choices. The tests cover inventory conservation, nonnegative state, pore capacities, drying, edge clipping, speed, sizing, humidity, thick-film stability and selective rewetting. They check the implementation. Physical accuracy still needs experiments.

## A first comparison

[Speed CSV](proofs/speed.csv) samples nine windows 0, 1, 5, 15 and 60 s after the last stroke. The lines are sequential, so the earlier ones have had longer to dry. The measured simulation width counts cells containing at least 0.5 µm equivalent colour across the stroke, averaged over the central millimetre. Results rounded to 0.01 mm at 60 s follow.

| Ink | 10 mm/s | 25 mm/s | 50 mm/s |
| --- | ---: | ---: | ---: |
| Carbon | 0.35 | 0.32 | 0.32 |
| Indigo | 0.65 | 0.55 | 0.49 |
| Vermilion | 1.48 | 1.37 | 1.34 |

At the two faster speeds the carbon line has almost identical width even though the colour dose roughly halves. Check optical density alongside width. Differences below one grid cell on a single stroke are weak evidence. The three rows use different tips and flows, so this table cannot isolate solvent effects.

## Studio colour and line references

The hairline contact response is inspired by the fine interrupted and reinforced contours in [Conformal Topologies](../self/works/conformal-topologies/01.jpg) and [Interactive Topological Dimensions](../self/works/interactive-topological-dimensions/03.jpg). [Studio detail](../pinsky_studio_website/public/art/detail-1.webp) shows the contrast between dark contours and softer coloured edges. The [studio record](../PINSKY-CONTEXT.md) identifies archival pigment on 290 g paper for three 2025 works. This experiment retains the requested 300 g/m² stock. The previews do not identify the nib brands, solvent mixtures or actual wetting rates.

I used channel medians from [Grid Deformations 04](../self/works/grid-deformations/04.jpg) as visual targets for the RGB absorption coefficients. The table compares 12 × 12 pixel reference regions with 32 × 32 regions in the [Overprint proof](proofs/overprint.png). Positions are pixel centres from the upper left. The three single bands informed tuning. The two overlaps were left as checks.

| Patch | Reference position | Reference RGB | Proof position | Proof RGB |
| --- | --- | --- | --- | --- |
| Cyan | 884,470 | 86,182,230 | 950,538 | 82,179,229 |
| Ochre | 170,568 | 232,183,68 | 825,643 | 231,182,63 |
| Crimson | 450,535 | 226,33,74 | 835,960 | 226,29,66 |
| Green | 206,436 | 83,142,60 | 980,632 | 69,128,63 |
| Purple | 886,648 | 75,9,60 | 1490,968 | 94,33,81 |

The simulated green is darker and the purple is lighter. The drawing and proof differ in geometry, number of passes, exposure and unknown media. Pixel matches cannot validate the physical model. Direct comparison would require a colour target and known overlapping passes under the same light.

## Calibrate against the studio

1. Record the exact stock, face, sizing, caliper, paper orientation, pen and refill, nib angle, humidity and temperature. Photograph a blank area under diffuse light with a millimetre scale. Record a second view in raking light to estimate relief.
2. Plot long straight lines in both directions at 10, 25 and 50 mm/s. Use the constant-speed middle segment to avoid acceleration. Make at least five repeats at separated positions. Include 0, 60 and 240 ms pauses at right-angle turns. Record actual machine dwell and feed where available.
3. Estimate flow from pen mass loss over many strokes, corrected for idle evaporation and divided by measured liquid density and contact time. Measure the wet front versus time and the final colour edge separately. Scan both faces and include a dry blank in the same exposure.
4. With flow constrained, fit wet spread and through-thickness uptake first. Use the offset between wet and coloured fronts for retention. Fit dry RGB absorption last, from linearized reflectance relative to the blank. Compare simulated and photographed widths at the same optical-density threshold. The CSV mass threshold is internal to the solver.
5. Hold one speed, one turn length and a second sheet out of the fit. Report median width error in µm, dry optical-density error, spread radius versus time and variation across repeats. A single finished scan cannot distinguish increased supply from faster lateral transport.

## Fibre microscope

[Research comparison and measured outputs of the numerical experiment](FIBRE-RESEARCH.md)

The desktop window advances [a graph](src/network.rs) alongside the 30 µm grid. Seed 137 currently gives 6,476,584 samples and 1,789,436 inter-strand contacts. Every 15 µm of projected strand length there is a sample with up to two longitudinal neighbours and one contact to a different strand. A greedy proximity test accounts for projected distance and a synthetic height separation. Many visual crossings are disconnected. Diameters are assumed to vary over roughly 11–22 µm. The [3D renderer](src/volume.rs) sweeps a twisted, flattened 12-sided cross-section along each centreline and rasterizes the visible triangles into a 1440 × 960 depth buffer. Each point has a physical Z coordinate in mm. Strand elevation plus sinusoidal undulation spans roughly the first 65 µm of surface structure above the upper pore plane. The deeper sheet uses the two continuum compartments described above. The geometry has no mechanical contact resolution or deformation. A cut removes fragments above its height from the view only. Picking uses the depth of the foremost triangle. Zoom is relative to fitting the patch into the window.

### Shared inventory

A pen deposits once into the cell film. A pipette deposits once into a selected node. Both update the same input ledger. One micrometre of liquid on a 30 × 30 µm cell equals 0.9 pL. Every transfer removes a solvent mixture and colour from its donor before adding the converted quantities to the receiver. The sheet evaporation total includes the incremental graph loss. The graph counter is a diagnostic subset.

1. During each step the top three samples per cell share a fraction of its free film, weighted by diameter times squared elevation. The contact rate is 52 (1 − 0.6 p (1 − a)) s⁻¹ with sizing p and alcohol fraction a. Each accepts up to 2.4 C including its existing film. Empty cells retain their own film. Direct contact carries the full dye concentration.
2. Those samples can also draw liquid from wetter upper pores. With pore saturation S and normalized node film s, the reverse rate in pL/s is 6 times openness times C times max(S − s − 0.02, 0). The small dead band reduces oscillation. Graph transport, uptake, binding and evaporation follow.
3. Every wet sample can drain into local pores at 6 times openness times C times max(s − S, 0), limited by free pore capacity. In both directions the donor retains a colour fraction according to mobility. The grid then transports and reacts, including newly wetted cells. Small flux cutoffs leave the skipped volume with its donor.

The paper view, probes and width measurements sum the two inventories once per cell. The microscope interpolates the underlying grid colour and resolves the visible strand's surface deposit using its projected area. Between 24× and 48× the image blends from cell means to ribbon detail. The same RGB absorption law applies at both scales. Occluded sites continue to transport ink. The microscope diagnostics isolate the graph. The geometry is synthetic and conditional on the chosen seed.

For node i, Cᵢ = 0.085 dᵢ pL with diameter in µm. This is a nominal volume scale, so a fresh bolus can exceed it. Let sᵢ = Vᵢ/Cᵢ, a be the alcohol volume fraction, p the sizing control and Δl = 0.015 mm. The assumed longitudinal diffusivity in mm²/s is

    Dᵢ = (0.011 + 0.006 a) (1 − 0.65 p (1 − 0.86 a)) (0.39 + 0.61 min(sᵢ, 1))
    Qᵢⱼ = min(Dᵢ Δt / Δl², 0.36) min(Cᵢ, Cⱼ) max(sᵢ − sⱼ, 0) bᵢⱼ

Here Q is volume moved in one step. With 3D distance L between sample centres and g = (L / Δl)², the multiplier b is 1 / max(1, g) along a strand and 0.31 / (1 + g) across a contact. This reduces conductance on a steep span and across a longer bridge. The wall exchange uses the same longitudinal correction. At most 0.36 × 2.31 = 0.8316 of a donor's film can leave in one simultaneous update. Solvents ride this exchange in their local proportions. Colour transfers use the mobility fractions above. First arrival means film above 1.5% of C after transport and before uptake. The display interpolates between samples. The probe reads a single nearest visible sample.

Water enters a wall reservoir with rate 1.4 s⁻¹, reduced linearly as the reservoir approaches 0.52 C. Wall water redistributes only along the same strand, using a step coefficient of 0.026 applied to the normalized wall inventory difference. Water, alcohol and bound-water evaporation rates are 0.26, 0.55 and 0.047 times C per second respectively, with liquid fractions and water humidity corrections. The saturation law, rate coefficients, capacity and geometry are hypotheses. No resolved liquid–air interface, radial concentration within the wall or capillary pressure measurement enters this model.

Flow arrows use per-step transfers ≥0.00025 pL. The renderer hides very short vectors and arrows obscured by unrelated strands. Width grows with transfer magnitude up to 0.015 pL. The [flow data](proofs/microscope/flow.csv) includes all above-threshold transfers during the first 60 steps for each preset, including hidden ones. Each row is a directed volume moved during 1/120 s. It is possible for the same liquid to pass through many edges, so summing these rows does not yield the amount deposited.

## Performance and tracers

Spatial bins store a single packed array of node IDs with offsets for each cell. A slot table maps untouched sites to the same empty state. Liquid or retained pigment allocates a persistent slot on first use. Only the active list needs simultaneous change buffers. The 30 µm grid still covers the whole sheet. The [Bevy upload system](src/upload.rs) updates changed horizontal strips with a one-cell filtering margin. Moving the microscope rebuilds a parallel triangle visibility cache from intersecting bins. With the camera stationary the renderer reuses this cache while colour and wetness change.

Optional tracers sample the exposed solvent at a nominal two samples per pL, capped at 65,536. When enabled they seed from existing mobile liquid, then from incoming film and microdrops. Each step assigns probability Qᵢⱼ / Vᵢ to each outward edge and the remaining probability to staying in place. Survival follows the volume fraction remaining after uptake, evaporation and drainage. The cap, stochastic rounding and overlap make the dots unsuitable as a mass measurement. Tracers carry no additional fluid. A test compares the solvent and dye states with tracking enabled and disabled.

The numerical solver and parallel mesh rasterizer run on the CPU. The GPU displays the texture. Performance depends largely on how much paper is simultaneously wet. These counts describe transport samples on connected synthetic strands. They do not represent individual molecules or a fully resolved volumetric reconstruction of a particular paper stock.
