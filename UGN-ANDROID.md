# UGN Worlds Android

Strategic goal: a native Android ARM64 Rust game client, not a Java emulator or streamed desktop game. Windows Preview 1 remains an independent baseline.

## Port gates
1. Audit platform dependencies, winit lifecycle, wgpu Vulkan support, native libraries and Android NDK compatibility; establish cargo Android cross-check.
2. Implement Android activity, surface recreation, suspend/resume, scoped storage, isolated saves and crash logs.
3. Design touch HUD, customizable controls, controller support and mobile graphics presets; benchmark memory, thermals and frame pacing on real hardware.
4. Audit Microsoft authentication and entitlement flow; design lawful local preparation of owned Minecraft Java Edition resources, including JDK-dependent exporters. Never bundle proprietary assets or bypass ownership checks.
5. Validate single-player survival/creative, save/reload, multiplayer and Universal SMP compatibility. Preserve upstream license and notices.
6. Produce signed ARM64 APK, checksums and source revision; test installation and gameplay on real devices before public release. Website must distinguish Android development from verified downloads.

Status: branch and roadmap only; Android compilation and gameplay not yet verified.
