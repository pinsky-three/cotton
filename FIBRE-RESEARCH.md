# Ink moving through cotton paper

This document covers the CPU reference model. See [the GPU model](GPU.md) for the current 32-layer solver and studio.

Research and implementation review · 25 December 2026

[Bevy microscope](proofs/microscope/desktop.png) · [Model equations](MODEL.md) · [Drop measurements](proofs/microscope/microdrop.csv) · [Per-link flow](proofs/microscope/flow.csv)

## What the microscope should show

Follow the same strand in **Film**, **Wall** and **Fixed**. Film shows where the liquid can still carry colour. Wall shows water taken up by cellulose. Fixed shows colour retained after mobile liquid moves on. A branch can darken before the neighbouring gap fills, and a wet strand can extend farther than the visible pigment.

The best visual reference I found is [section 4.4, figures 15 and 16 of the confocal study of regenerated-fibre sheets](https://doi.org/10.1515/npprj-2022-0077). A fluorescent liquid follows individual surfaces. Some gaps fill later and others remain partially empty. The authors used Lyocell. For a closer material match, [Mikolei et al. (2022)](https://doi.org/10.1002/admi.202200064) used cotton-linter sheets with controlled silica treatments. Their confocal observations connect wetting, fibre swelling and the spatial distribution of the coating. A silica treatment and the sizing in a drawing paper may behave very differently.

[Ahvenainen et al. (2025)](https://pubmed.ncbi.nlm.nih.gov/41116517/) inferred two water fronts from time-resolved X-ray scattering. In their samples the faster component was associated with water within fibres. Ordering and time constants need measurement on the intended stock. Cotton currently feeds the wall from the surface film and permits slower diffusion along that wall. It cannot reproduce every ordering of the fronts. [Pore–fiber experiments with aqueous cosolvents](https://doi.org/10.1021/acs.langmuir.4c01965) give a further reason to fit uptake separately for each formulation.

## How the leading approaches compare

The useful benchmark depends on the question. These sources cover different physical scales. I found no public validation of the exact 300 g/m² cotton, technical pen, fountain ink and alcohol marker combination.

| Approach and evidence | What it can establish | Implication for this app |
| --- | --- | --- |
| [MoXi, SIGGRAPH 2005](https://researchportal.hkust.edu.hk/en/publications/moxi-real-time-ink-dispersion-in-absorbent-paper/) and [Animated Ink Bleeding, SIGGRAPH 2024 poster](https://digitalcommons.njit.edu/fac_pubs/277/) | Lattice Boltzmann flow in heterogeneous paper models, with ink transport. Useful for visually plausible spreading across a sheet. | A GPU grid is a candidate for larger areas. Local permeability alone cannot identify which of two overlapping strands touches. |
| [Herson, Paris and Michel, Eurographics 2026](https://eliemichel.github.io/dripping-thin-films/) · [publication](https://doi.org/10.1111/cgf.70416) | Real-time height-field flow with pigment advection, mixing and diffusion. Focuses on dripping and moving liquid edges. The authors provide a fluid demo. | Most relevant to an overloaded marker tip, pooling and tilted washes. The exposed liquid layer and the fibre network need separate equations. |
| [Direct pore-scale inkjet modelling, Aslannejad et al.](https://research-portal.uu.nl/files/93113559/1_s2.0_S0300944020312650_main.pdf) | Two-phase simulations on measured 3D coating geometry compared with observed penetration. | A strong route for small offline reference volumes. The granular coating in the paper differs from a cotton felt. A comparable study would need volumetric images of our sheet. |
| [OpenPNM](https://openpnm.org/) | An open research framework for transport on explicit pore and throat networks. | A useful independent check on conductances and effective transport once a network can be extracted from measured geometry. Cotton uses exposed strand samples in place of segmented pores and throats. |
| [Chromatographic Effects in Inkjet Printing](https://pmc.ncbi.nlm.nih.gov/articles/PMC8515847/) and [surfactant-enhanced imbibition](https://pubmed.ncbi.nlm.nih.gov/43211452/) | Binding chemistry, pore scale and surfactant retention can separate the transport of solvent and solutes. | Track each colour separately. Test concentration-dependent binding and dynamic wetting before assuming a single diffusion coefficient explains feathering. |
| [Wet Edge source and headless probes](https://github.com/lambentLogic/wet-edge) and [Rebelle](https://www.escapemotions.com/products/Rebelle/) | Wet Edge documents WebGPU painting, spectral data and automated probes. Rebelle gives a commercial benchmark for granulation, drying and interacting media. These are implementation and product references. | Compare swatches and repeatable experiments. Public product descriptions alone do not establish a fibre-resolved solver or physical accuracy. |

## The experiment implemented here

[The Rust network](src/network.rs) retains the exposed paths from the paper generator. A stroke enters the free film once. The [coupling equations](MODEL.md#shared-inventory) send liquid onto the surface network and allow transfer between the network and near-surface pores. The [microscope](src/microscope.rs) follows this same evolving state. Zoom and pan only change the projection. The numerical tests check water, alcohol and all six colour inventories through drying.

A reproducible example crosses a carbon hairline with indigo. Times below are relative to the indigo deposit. Both images in each row use the same tick.

| Elapsed | Sheet | 84× around (9, 6) mm |
| --- | --- | --- |
| 42 ms | [Sheet](proofs/microscope/stroke-30-paper.png) | [Fibres](proofs/microscope/stroke-30-fibres.png) |
| 250 ms | [Sheet](proofs/microscope/stroke-55-paper.png) | [Fibres](proofs/microscope/stroke-55-fibres.png) |
| 1 s | [Sheet](proofs/microscope/stroke-145-paper.png) | [Fibres](proofs/microscope/stroke-145-fibres.png) |

The [tilted view](proofs/microscope/stroke-3d.png) and [cut view](proofs/microscope/stroke-section.png) show the same sample at 250 ms. The microscope lacks a 3D lumen, backside, resolved meniscus and changing fibre geometry. Only water enters the wall reservoir. The absence of alcohol uptake is a modelling choice that requires data, and the simulated colours are approximate.

### One 32 pL pulse on the same strand

At 84× the field is about 429 × 286 µm. These are generated frames at 8.3, 100 and 500 ms.

| First step | 100 ms | 500 ms |
| --- | --- | --- |
| ![First step](proofs/microscope/indigo-001-Ink.png) | ![100 ms](proofs/microscope/indigo-012-Ink.png) | ![500 ms](proofs/microscope/indigo-060-Ink.png) |

At 500 ms the four liquid columns sum to the 32 pL input within rounding. Grid liquid includes absorbed grid water. The final column counts all colour retained in the grid, both mobile and immobilized. The remainder is on resolved fibres.

| Formulation | Strands reached | Fibre film | Fibre wall | Grid liquid | Total evaporated | Grid share of colour |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Carbon](proofs/microscope/carbon-060-Ink.png) | 4 | 1.18 pL | 4.65 pL | 9.63 pL | 16.54 pL | 6.5% |
| [Indigo](proofs/microscope/indigo-060-Ink.png) | 4 | 1.18 pL | 4.65 pL | 9.63 pL | 16.54 pL | 68.6% |
| [Vermilion](proofs/microscope/vermilion-060-Ink.png) | 4 | 0 pL | 0 pL | 0 pL | 32.00 pL | 75.9% |

Carbon and indigo share a water carrier, so their fluid paths match exactly here. The pigment lags because of its smaller transport fraction and faster fixation. At 100 ms the alcohol model had already wetted 31 sites versus 24 for water. It also lost solvent sooner. These values are predictions under assumed parameters. The number of wetted sites depends on the detection threshold and the network seed.

## What to measure before increasing resolution

1. **Geometry and connectivity.** Register a dry microscope image and a short focus stack to a scale. Choose isolated fibres, true contacts and apparent crossings. Record the fraction of visible crossings that transmit liquid. A single overhead image cannot resolve all contacts.
2. **Transport.** Capture the same field at high speed with a calibrated small dispenser or a repeatable pen contact. Measure distance along a strand, time to the first branch, delay across the junction and the distance between the liquid and colour fronts. Use an independent moisture signal where available. A dye image alone cannot measure wall water.
3. **Formulation and optics.** Repeat on both faces of the same lot. Measure actual pen output, carrier composition, surface tension, viscosity, contact angle over time and reflectance after drying. Compare equal-volume drops before varying nib shape. Include a colourless rewetting pass.
4. **Validation.** Fit the mobile front before tuning binding and RGB response. Reserve other fields and another sheet for validation. Report error in first-arrival time, contact transmission, width and dry optical density. Test convergence when halving both node spacing and time step.
5. **Next engineering step.** Measure the pore exchange rate and the fraction of exposed samples in contact with a moving nib. Validate against the small measured fields before moving active edges to Bevy compute shaders. A higher display zoom cannot supply these measurements.
