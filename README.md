# BeamBurin

**BeamBurin is a vector drawing and laser job preparation application built in Rust with a single commitment: to be open, free and accessible to everyone.**

Desktop application for drawing, editing and preparing laser engraving and cutting jobs: an editable canvas, layers and operations, and a job file you load into the sender of your choice. BeamBurin **never controls a machine**.

## Why BeamBurin

- **Free and open.** MIT OR Apache-2.0 licensed, no account, no subscription and no telemetry.
- **Offline by design.** Every operation runs on your machine; the program never calls the network.
- **Portable.** One executable, no installer and no administrator rights. Builds from source for Windows x86_64 and Linux x86_64/aarch64; CI publishes Windows x86_64 and Linux aarch64.
- **Transparent.** Imports report unsupported elements, exports warn about limits, and the job preview/estimate shows what will be sent.
- **Familiar.** A drawing canvas, layers, operations, classic menus and tool panels, the way vector laser preparation has always been done.

## What is inside

### Drawing and document
- Editable vector canvas with shapes, paths, text, images, groups and layers; select, move, transform, align, duplicate, undo and redo.
- Multiple drawing tools and shape editing, including node editing, booleans, offset, array, mirror and corner tools.
- Import SVG, DXF, HPGL, PDF and raster images; export SVG, DXF, HPGL, EPS, PDF, PNG and G-code.
- Save native `.bwp` projects, keep recovery backups, and print reports.

### Laser job preparation
- Assign operations to layers or selections with speed, power, passes, kerf, tabs, leads, fill patterns, offset and order.
- Prepare raster work with dithering, tone curves, adjustments, vectorisation and centreline tracing.
- Preview the job, estimate duration and G-code size, and check the project before exporting.
- Reusable material, machine, operation, image and art libraries/profiles.

### Libraries and samples
- Built-in material/operation profiles and reusable art library items that can be added from selection, renamed, deleted and placed/dragged into the project.
- Reference recipes bind operation settings to material, machine and head as starting points, not promises.

## What it does not do

- No serial/USB connection, streaming, homing, `$` settings, work-coordinate systems, start/stop or connection profiles.
- No installer, service, registry entry or administrator requirement.
- macOS is out of scope.

The deliverable is a file. The sender and the machine remain your responsibility.

## Get started

### Builds

Status: pre-1.0. CI builds and tests every push; there is no release channel or tagged version yet. CI covers **Windows x86_64** and **Linux aarch64**, and publishes portable executables for those two targets. Linux x86_64 is supported by the source build but has no CI job or published artifact. Each build is a single executable with no installer, no registry and no administrator requirement.

### Build from source

Rust 1.95 or newer:

```bash
cargo build --release --locked
./target/release/BeamBurin
```

The desktop UI uses eframe/egui. The engine, CLI, import/export and tests build as part of the normal workspace build.

### First steps

1. Open a project/SVG (`File > Open...`) or start drawing with the canvas tools.
2. Assign operations in the Cuts/Layers workflow and pick material/machine profiles as needed.
3. Check the preview and estimate, then export G-code or a vector/raster format.
4. Use Help for shortcuts, licenses and local agent setup.

## Command line

Every core workflow is also available without the window, which makes BeamBurin usable in scripts and CI:

```bash
BeamBurin info drawing.bwp
BeamBurin import input.svg output.bwp
BeamBurin export-svg input.bwp output.svg
BeamBurin export-gcode input.bwp output.nc
BeamBurin estimate input.bwp
BeamBurin check input.bwp
BeamBurin inspect input.bwp --json
BeamBurin measure input.bwp --json
BeamBurin apply input.bwp --batch plan.json --output result.bwp
```

Run `BeamBurin --help` to see the full command list, or use the GUI for the same engine.

## Automation

- `BeamBurin mcp --live` exposes the running editor to local agents over MCP stdio.
- `BeamBurin mcp-http --listen 127.0.0.1:8766 --token ...` exposes MCP over HTTP with Bearer authentication for remote agents.
- `BeamBurin live-request '<json-rpc>'` sends one JSON-RPC request to the running editor bridge.
- Help > Assistant for agents... shows ready-to-copy client configuration.

## Settings and data

Application settings, profiles and libraries are stored in the BeamBurin data/config directories used by the application (portable next to the executable or the user data directory, depending on the environment). Nothing is sent anywhere.

## Quality

The public sources include a self-contained test suite for the engine and the interface:

- unit and integration tests for document, geometry, import/export, G-code, raster, profiles and workflows;
- deterministic boundary/error cases (invalid inputs, corrupt files, hostile inputs, missing files);
- golden/reference fixtures produced by BeamBurin itself;
- CLI end-to-end tests;
- headless UI tests and an Xvfb smoke test in CI.

GitHub Actions runs formatting, clippy, tests, cargo-deny and platform builds on every change.

## Contributing

Bug reports, files that break an import/export, translations and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a change. Contributions are accepted under the Developer Certificate of Origin; sign your commits with `git commit -s`.

## License and third-party notices

BeamBurin is licensed under the **MIT License or the Apache License 2.0**, at your option. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).

It is an independent project, not affiliated with, endorsed by, sponsored by or approved by any other software vendor. Names and marks of other products belong to their owners. File-format names are used only to describe interoperability.

- [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md): complete notices for bundled fonts and locked dependencies.
- Help → Licenses shows the same notices inside the application.
- `BeamBurin --licenses` prints the embedded notices.

The inventory is generated, not hand-maintained:

```bash
python3 scripts/third_party_notices.py
python3 scripts/third_party_notices.py --check
```

`deny.toml` and CI checks keep dependency licences and sources under control.
