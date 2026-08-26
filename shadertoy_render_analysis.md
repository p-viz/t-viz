# ShaderToy 5-Second Offscreen Render Analysis Report

- **Total Shaders Evaluated:** 322
- **Test Duration:** 157.21s
- **Solid Black Shaders:** 6
- **Static Shaders (No Animation):** 3
- **Flat Single Color Shaders:** 0
- **Initially Black then Animated:** 25
- **Animated / Fully Passing:** 286
- **Load/Init Errors:** 2

## 🔴 Solid Black Shaders

| # | Shader Name | Behavior |
|---|---|---|
| 1 | `DigitalShadow - Reaction Diffusion Visualizer.zip` | Became black |
| 2 | `DigitalShadow - ReactionDiffusion2.zip` | Became black |
| 3 | `mrange - Attempt at VDJ effects.zip` | Solid black throughout 5s |
| 4 | `mrange - Mind flowers.zip` | Solid black throughout 5s |
| 5 | `mvinaround - Audio Bars.zip` | Solid black throughout 5s |
| 6 | `ttoinou - Rave Sickness - Oropendola VIZU.zip` | Solid black throughout 5s |

## 🟡 Static Shaders (Renders image but does not animate)

| # | Shader Name | Avg Brightness | Max Brightness (0-255) | Pixel Delta (3s vs 5s) |
|---|---|---|---|---|
| 1 | `Dave_Hoskins - [2TC 15] Mystery Mountains.zip` | 0.921 | 255 | 0 |
| 2 | `nialred - SDFSphere.zip` | 0.769 | 255 | 0 |
| 3 | `ompuco - FFT Clock System.zip` | 0.312 | 187 | 0 |

## 🟢 Shaders Black Initially but Successfully Render & Animate

| # | Shader Name | Initial Black Duration | Pixel Delta (3s vs 5s) |
|---|---|---|---|
| 1 | `BigWIngs - Heartfelt.zip` | ~0.5s | 378873 |
| 2 | `BigWIngs - The Universe Within.zip` | ~0.5s | 334281 |
| 3 | `FlavioMoreir4 - ♫ Neuron Proximitors.zip` | ~1.0s | 479058 |
| 4 | `KarmaDeezy - Geometric Illusion Engine V2.zip` | ~0.5s | 178712 |
| 5 | `Manwe - HAL 4000.zip` | ~0.5s | 26874 |
| 6 | `PVM - One Way Trip.zip` | ~0.5s | 478057 |
| 7 | `ShadeWhizz - Buffer A Thing.zip` | ~0.5s | 479788 |
| 8 | `Virgill - Rhodium Fractalscape.zip` | ~0.5s | 479983 |
| 9 | `elloskelling - ElloFractunnel.zip` | ~0.5s | 479991 |
| 10 | `elloskelling - ElloFractunnelBmove.zip` | ~0.5s | 479991 |
| 11 | `evesira - mic ripples.zip` | ~0.5s | 437376 |
| 12 | `lsdlive - Mist by Ohno! - part2.zip` | ~0.5s | 267031 |
| 13 | `mrange - MountainBytes PPPP 4KiB Windows.zip` | ~0.5s | 451650 |
| 14 | `mrange - Neonwave sunrise.zip` | ~0.5s | 480000 |
| 15 | `mrange - Oversaturated web.zip` | ~0.5s | 479929 |
| 16 | `mrange - Travelling to Neon-Giza.zip` | ~0.5s | 418876 |
| 17 | `patu - ♫ Low Frequency Flow.zip` | ~0.5s | 473303 |
| 18 | `patu - ♫ Neuron proximitors.zip` | ~1.0s | 479058 |
| 19 | `serega09 - serg4.zip` | ~1.0s | 479058 |
| 20 | `sleeplessmonk - Fork Heartwing  sleeplessm 737.zip` | ~1.0s | 479836 |
| 21 | `stubbe - [SH16B] WIP Warp Tunnel.zip` | ~0.5s | 478122 |
| 22 | `technowizard - starfield visualizer.zip` | ~0.5s | 78153 |
| 23 | `z0rg - Juno's position.zip` | ~1.0s | 96127 |
| 24 | `z0rg - chillwave planet.zip` | ~1.0s | 455001 |
| 25 | `z0rg - tHe gRiD.zip` | ~1.0s | 453687 |

