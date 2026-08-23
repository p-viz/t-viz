# ShaderToy 5-Second Offscreen Render Analysis Report

- **Total Shaders Evaluated:** 263
- **Test Duration:** 110.75s
- **Solid Black Shaders:** 6
- **Static Shaders (No Animation):** 2
- **Flat Single Color Shaders:** 0
- **Initially Black then Animated:** 11
- **Animated / Fully Passing:** 239
- **Load/Init Errors:** 5

## 🔴 Solid Black Shaders

| # | Shader Name | Behavior |
|---|---|---|
| 1 | `DigitalShadow - Reaction Diffusion Visualizer.zip` | Became black |
| 2 | `DigitalShadow - ReactionDiffusion2.zip` | Became black |
| 3 | `mvinaround - Audio Bars.zip` | Solid black throughout 5s |
| 4 | `sgoelzer - Kalida test 002.zip` | Solid black throughout 5s |
| 5 | `sleeplessmonk - Fork OZORA FEST sleeplessm 101.zip` | Became black |
| 6 | `sleeplessmonk - Fork OZORA FEST sleeplessm 377.zip` | Became black |

## 🟡 Static Shaders (Renders image but does not animate)

| # | Shader Name | Avg Brightness | Max Brightness (0-255) | Pixel Delta (3s vs 5s) |
|---|---|---|---|---|
| 1 | `nialred - SDFSphere.zip` | 0.769 | 255 | 0 |
| 2 | `ompuco - FFT Clock System.zip` | 0.312 | 187 | 0 |

## 🟢 Shaders Black Initially but Successfully Render & Animate

| # | Shader Name | Initial Black Duration | Pixel Delta (3s vs 5s) |
|---|---|---|---|
| 1 | `FlavioMoreir4 - ♫ Neuron Proximitors.zip` | ~1.0s | 479058 |
| 2 | `KarmaDeezy - Geometric Illusion Engine V2.zip` | ~0.5s | 178712 |
| 3 | `ShadeWhizz - Buffer A Thing.zip` | ~0.5s | 479788 |
| 4 | `elloskelling - ElloFractunnel.zip` | ~0.5s | 479991 |
| 5 | `elloskelling - ElloFractunnelBmove.zip` | ~0.5s | 479991 |
| 6 | `evesira - mic ripples.zip` | ~0.5s | 437376 |
| 7 | `serega09 - serg4.zip` | ~1.0s | 479058 |
| 8 | `sleeplessmonk - Fork Heartwing  sleeplessm 737.zip` | ~1.0s | 479836 |
| 9 | `technowizard - starfield visualizer.zip` | ~0.5s | 78153 |
| 10 | `z0rg - Juno's position.zip` | ~1.0s | 85093 |
| 11 | `z0rg - chillwave planet.zip` | ~1.0s | 454994 |

