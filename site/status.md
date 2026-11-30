---
title: Status
description: Version, platforms, and what works before each upstream change lands.
---

# Status

This site describes icedwright as it is on `main`. No version has been published to crates.io yet; once releases start, `main` is the latest 0.0.x release or a few commits ahead of it. The API will change before 1.0, and any release on the 0.0 line may break it.

## Platforms

The harness renders on the CPU with tiny-skia and bundled fonts, so most of icedwright never opens a window and should behave the same everywhere. What CI proves is narrower.

| Platform | Headless tests | Display tests | Remote endpoint |
|---|---|---|---|
| Linux x86_64 | every change | under weston and Xvfb, not yet gating releases | Unix socket |
| Windows x86_64 | weekly and on `main`, not gating releases | not run | not available yet; named pipes are planned |
| macOS | untested, no runner | not run | untested |

The probe builds on Windows with every feature except `remote`, and that build is checked on each run of the Windows job. `icedwright-remote`, `icedwright-mcp` and studio build there too and run their unit tests against the mocked transport, but launching or attaching to an app fails with `RemoteError::Unsupported`, and studio's headed mode says it has no socket to listen on, until named pipes arrive.

## Before each upstream change lands

icedwright works on unmodified iced 0.14 from crates.io. Where it needs something iced or iced-cube does not yet offer, it either works around the gap in a way that gives the same result on every run, or refuses with an error that names the change below.

<!-- generated:status:start -->
| Change | In | State | Until it lands | Once it lands |
|---|---|---|---|---|
| [The icedwright feature and clock injection](https://github.com/sam-ruff/iced-cube/pull/18) (`cube-feature`) | iced-cube | released | iced-cube components are inferred like plain iced widgets, and their real-clock reads are warned about. | iced-cube components report roles and states, and read the virtual clock. |
| [A click counter fed by the app clock](https://github.com/sam-ruff/iced-cube/pull/18) (`cube-click-clock`) | iced-cube | released | Double and triple clicks on iced-cube tabs, rows, column grips and the rich text editor are refused. | They work on the virtual clock. |
| A replaceable clock behind iced_core::time::now() (`clock`) | iced | proposed | Separate clicks are moved apart, double clicks on iced widgets and delayed tooltips are refused, and the caret is hidden in snapshots. | All iced timing follows the virtual clock. |
| #[track_caller] on Task constructors (`track-caller`) | iced | proposed | Unnamed tasks are identified by the message that started them. | Every task shows the file and line that created it. |
| widget::Id::as_str (`widget-id-as-str`) | iced | proposed | Widget ids are read from their Debug text. | Widget ids are read directly. |
| Overlay::operate for iced's overlays (`overlay-operate`) | iced | proposed | Pick list options, tooltips and floated content are not in the tree. | They are in the tree. |
| Transformations in Operation::container (`operation-transform`) | iced | proposed | Click nudges inside scaled floats assume max_widget_scale. | Click nudges use each widget's real scale. |
| Role, state and value reports in built-in operate (`role-reports`) | iced | proposed | Plain buttons, checkboxes, togglers, radios and sliders need annotations for their role and state. | Their role and state are inferred. |
| window::simulate (`window-simulate`) | iced | proposed | Remote sessions cannot send keys that only a subscription handles, except to apps that merge the probe's synthetic_keys() or through the OS keyboard on X11. | Remote sessions send any key. |
| [Keys bridge for remote sessions](https://github.com/sam-ruff/iced-cube/pull/20) (`cube-keys`) | iced-cube | released | iced-cube shortcuts hear remote keys only through the OS keyboard on X11, or when the app merges the probe's synthetic_keys() itself. | iced-cube shortcuts work in remote sessions. |
| [timeline and image_compare components](https://github.com/sam-ruff/iced-cube/pull/18) (`cube-timeline`) | iced-cube | released | The studio draws its own timeline, time ruler and image compare with iced-cube's tokens. | The studio uses iced-cube's timeline, placed by virtual time with a ruler and hover previews, and its image compare. |
| Keyboard focus for buttons, checkboxes and togglers (`button-focus`) | iced | proposed | Plain iced buttons, checkboxes and togglers cannot be reached with Tab. | They take keyboard focus. |
| AccessKit (`accesskit`) | iced | proposed | The tree comes from annotations and inference. | AccessKit nodes are a further source. |
<!-- generated:status:end -->
