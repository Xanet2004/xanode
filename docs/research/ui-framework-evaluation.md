# F00-06: desktop UI and cross-platform strategy

Status: evaluation concluded with available Windows evidence; the proposed decision awaits owner approval. The production client remains Tauri 2 + React + TypeScript. This study is independent of the production workspace and does not implement chat, inference, memory or agent capabilities in Xanode. The Core remains the sole authority. The only real service operation is the existing loopback `GET /v1/health`; all conversations, messages, tokens and images in the study are synthetic.

## Evidence and screening

Primary sources were consulted in December 2026. Platform support below describes upstream capabilities unless marked as a local measurement. Runtime support on Linux (including native Wayland) and Android has not been validated with Xanode. A framework must support a rich, accessible text-heavy client, a practical mobile and browser strategy, and redistribution without mandatory payments. Desktop-only alternatives can remain viable through a separate web/mobile client, but must justify the additional maintenance and accessibility burden.

| Framework | Windows / Linux | Android / browser | Licensing and ecosystem | Screening |
|---|---|---|---|---|
| Tauri 2 + React/TS | Supported through system WebView2/WebKitGTK. GTK integration supports Wayland; test the actual distro and packaging separately. | Android system WebView supported by framework; browser builds use ordinary DOM/CSS and an independent API client. | Tauri MIT/Apache-2.0, React MIT, TypeScript Apache-2.0. Mature frontend ecosystem, documented Rust/plugin integration. | Retain and compare the existing health-only app and an equivalent rich UI study. |
| Slint | Supported desktop targets with Winit and alternate GPU/software renderers. Accessibility is supported by desktop backend facilities; validate actual screen reader results. | Documented Rust Android backend and canvas/WebGL WASM, whose documented browser accessibility is absent. Mobile input and rich editor parity require verification. | Stable 1.x declarative API, documented gettext translations. GPLv3 or royalty-free terms with attribution, or paid commercial license. The free desktop/mobile/web route is available for proprietary apps with required Slint disclosure; no embedded entitlement. | Defer prototype: native styled text has a documented partial Markdown API and rich editing remains a separate open feature. A production-quality chat/document/code experience would need extra custom rendering and editor integration, plus a separate accessible web client. Do not infer resource usage from this screening decision. |
| Iced | Documented Windows/Linux/web support, selectable graphics renderers. Wayland should be verified on actual distro. | The upstream mobile issue remains outside current supported roadmap; community forks do not establish official production support. | MIT, Elm-style messages/tasks/subscriptions, built-in Markdown/highlighter. Screen-reader accessibility remains an active upstream issue and milestone. | Defer: both mobile and accessible desktop support carry incremental ownership risk. A native desktop prototype alone cannot settle it. |
| egui/eframe | Supported native Windows/Linux, Winit Wayland/X11 features and OpenGL or wgpu renderer. | Android and WASM build targets documented. Upstream notes canvas web limitations for mobile editing, search, settings and accessibility. Separate React web/mobile is the credible production strategy. | MIT/Apache-2.0. Active pre-1.0 ecosystem, immediate-mode rendering, optional AccessKit, selectable text and clipboard. CommonMark and syntax highlighting are available through companion crates. | Compare as the lean native desktop candidate. |
| GPUI | Win32/DirectWrite and native Linux Wayland/X11, AccessKit adapters documented. Zed is evidence of a sophisticated desktop product. | Web WASM has single-threaded stable mode and default multi-threaded mode requiring nightly/secure context. Stable Android target documentation was not established in this review. | Standalone Apache-2.0 framework, pre-1.0 APIs and upstream breaking-change warning. Components copied from Zed can carry different licenses; review individually. | Defer: API churn, GPU-oriented rendering, and missing validated mobile/browser product parity increase integration cost before MVP. |

Sources:

- [Tauri architecture and platform overview](https://v2.tauri.app/start/), [Tauri repository and licenses](https://github.com/tauri-apps/tauri), [runtime WebView matrix](https://v2.tauri.app/reference/webview-versions/), [Wry platform considerations](https://github.com/tauri-apps/wry), [maintainer note on Wayland](https://github.com/tauri-apps/tauri/issues/9300), [React](https://github.com/facebook/react), [TypeScript](https://github.com/microsoft/TypeScript).
- [Slint desktop support](https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/), [Android](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/android/), [web limitations](https://docs.slint.dev/latest/docs/slint/guide/platforms/web/), [license options](https://github.com/slint-ui/slint/blob/master/LICENSE.md), [translations](https://docs.slint.dev/latest/docs/slint/guide/development/translations/), [rich text development](https://github.com/slint-ui/slint/issues/9560), [rich editor tracking](https://github.com/slint-ui/slint/issues/2723), [Rust Markdown API test](https://docs.rs/crate/slint/1.18.1/source/tests/styled_text.rs).
- [Iced repository](https://github.com/iced-rs/iced), [mobile status](https://github.com/iced-rs/iced/issues/302), [accessibility status](https://github.com/iced-rs/iced/issues/552), [0.15 milestone](https://github.com/iced-rs/iced/milestone/26), [Markdown and highlighting](https://docs.rs/iced/latest/iced/widget/markdown/index.html).
- [egui repository](https://github.com/emilk/egui), [eframe platform and browser limitations](https://github.com/emilk/egui/blob/main/crates/eframe/README.md), [renderer features](https://github.com/emilk/egui/blob/main/crates/eframe/Cargo.toml), [CommonMark viewer](https://docs.rs/egui_commonmark/0.26.0/egui_commonmark/), [virtualized scroll](https://docs.rs/egui/latest/egui/containers/scroll_area/struct.ScrollArea.html), [eframe App lifecycle](https://docs.rs/eframe/latest/eframe/trait.App.html).
- [GPUI repository and license](https://github.com/zed-industries/gpui), [platform features](https://gpui.rs/docs/installation/), [accessibility](https://gpui.rs/docs/app/accessibility/), [web runtime requirements](https://gpui.rs/docs/platforms/web/), [upstream maturity warning](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md).

The framework licenses permit commercial use subject to their respective conditions; the study includes only permissively licensed Tauri/React and egui/CommonMark dependencies. Before distributing an application, separately review the actual resolved dependency licenses, notices, fonts and other assets. No license for Xanode itself is selected by this research.

## Equivalent workload and methodology

The `experiments/ui-frameworks` workspace contains independent Tauri and egui applications. They use the same JSON fixture, fixed local API endpoint, message counts, unique message numbering, repeating synthetic token chunks at 20/50/100 tokens per second, preview image, 96-point/220-point nominal row heights, and 1000x720 nominal window size. Tauri uses React with `react-markdown` and `rehype-highlight`; egui uses `egui_commonmark`, syntax highlighting and an OpenGL renderer. Both render virtualized rows, support light/dark settings, input and conversation switching, and can clear conversations. The layout collapses to a compact navigation control on a narrow window. Neither prototype contains production data or changes production client/server source.

`benchmark.ps1` starts the genuine baseline Core for online scenarios and stops only the test process. It leaves the Core off for offline scenarios. All candidate runs execute sequentially, with per-run dedicated WebView2 profile association and a process-tree sampler. The original health-only production desktop is measured separately; it has a smaller feature workload and cannot be treated as an equivalent rich-chat result. The experimental Tauri and egui UIs are the paired comparison.

Private bytes are summed by unique process ID (private committed memory). The summed working sets are a separate measurement and can include shared physical pages multiple times; they must never be treated as unique physical RAM or added to private bytes. Shared and dedicated GPU allocations, VRAM and physical unique resident memory are unavailable in this sampler. No GPU claims are derived from private RAM. CPU is expressed as percent of one logical core using process CPU-time deltas; the sampler excludes the Core and monitoring process. Newly created/exited child processes between samples can undercount CPU. Browser brokers associated with the isolated profile are included with descendants. Readiness is an application marker (first egui UI pass, or React mount followed by two animation frames); it is a proxy for interactive availability, not externally measured click-to-paint latency. The original baseline has only an OS-window visibility proxy. Fresh profile versus repeated launch distinguishes application-profile cold/warm starts without flushing OS caches.

Frame interval statistics, when present, are UI-pass intervals for egui and animation-frame scheduling intervals for the webview. They are helpful responsiveness proxies but are not an equivalent end-to-end display or input latency measurement. The script resizes only its own client window and samples process-tree metrics independently of rendering. The minimized scenario measures a background window without introducing a second competing client. No installed-package size is measured because the prototypes deliberately have no installers; executable bytes and external system webview dependencies must be interpreted separately.

## Reproduction

From a checkout outside Synology Drive or the original source checkout, select a new temporary directory outside it. Run in PowerShell 7 on Windows with the pinned Rust toolchain, Node and pnpm available. The build helper uses the unchanged foundation revision `6ca3634` for both the production baseline and the Core. It builds the isolated study workspace in release mode. The experiment is not included in production CI or dependency resolution.

```powershell
$studyRoot = Join-Path $env:TEMP 'xanode-ui-study-reproduction'
pwsh -File experiments/ui-frameworks/build.ps1 -BuildRoot $studyRoot
pwsh -File experiments/ui-frameworks/benchmark.ps1 -BuildRoot $studyRoot `
  -Output (Join-Path $studyRoot 'results.json') -Repetitions 2 -Seconds 4 -ExtendedSeconds 30 `
  -OnlyScenarios startup,idle-online,idle-offline,messages-100,messages-1000,messages-10000,stream-20,stream-50,stream-100,markdown,minimized,switch,clear,resize-stream
pwsh -File experiments/ui-frameworks/benchmark.ps1 -BuildRoot $studyRoot `
  -Output (Join-Path $studyRoot 'supplement.json') -Repetitions 2 -Seconds 3 -ExtendedSeconds 10 `
  -OnlyScenarios startup,minimized,background-hidden
python -B experiments/ui-frameworks/summarize.py (Join-Path $studyRoot 'results.json') (Join-Path $studyRoot 'anonymized.json')
```

The output is written to the caller's local directory outside the repository. Use a newly created build directory for each reproducibility run; stop any existing Core listening on port 3210 before measurement. Choose longer sampling periods (e.g. 300 seconds) for a sustained endurance study; short runs cannot establish leak absence. Do not run external workloads, models or other study windows during isolated comparisons. Output profile folders and compiled binaries are disposable build artifacts and must not enter Git. The machine-readable checked-in results must be stripped of machine paths, account names, process IDs and other personal data.

## Product and integration considerations

| Capability | Tauri / DOM | Native alternatives |
|---|---|---|
| Visual systems, responsive layouts, animation and theming | CSS, browser typography, mature component libraries; broad responsive and touch patterns. WebView differences need per-platform tests. | Slint declarative layout/animation is attractive; Iced offers consistent declarative widgets; egui gives direct styling with bespoke app layouts; GPUI has retained views and GPU rendering. Cross-platform visual fidelity and fonts remain test requirements. |
| Rich Markdown, code, images and video | Established accessible DOM rendering, highlighters, editors, img/video and canvas; sanitize content and load only authorized resources. | Iced/egui have Markdown and highlighting options; Slint has partial styled text, GPUI offers rich primitives and Zed demonstrates editor capability. Video and advanced code-editor integration require separately licensed components and native decoding/rendering paths. |
| Text input, selection, clipboard, keyboard and accessibility | Standard HTML controls, semantic landmarks, focus and screen-reader interfaces; browser/mobile IME behavior and WebView-specific issues require tests. | Native toolkit behavior varies. egui provides text selection and AccessKit; tested Windows UI semantics are needed, and canvas web/mobile editing limitations remain. Iced accessibility is still tracked, GPUI has desktop AccessKit, Slint native accessibility is backend-dependent. |
| Unicode, i18n and high-DPI | CSS and platform browser Unicode shaping; use locale files as in current app. | Slint gettext is documented, while Iced/egui/GPUI require app-owned locale resources and font/IME verification for all target devices. Native renderer scaling and selection must be tested separately. |
| Touch and Android | One frontend concept, responsive layouts and Android WebView; native permissions and keyboard/camera/audio behavior require device tests. | Slint and eframe have Android backends, Iced's upstream support is incomplete, GPUI stable Android parity was not established. Separate Android React/Tauri is viable for a native desktop strategy. |
| Notifications, tray, file selection and drag/drop | Tauri has platform plugins and window APIs ([plugin directory](https://v2.tauri.app/plugin/)); platform-specific permission checks and portal behavior still required. | Native frameworks expose window/input primitives; file dialogs, OS notifications, tray, DnD and portal integration often need Rust companion libraries or native platform adapters, with per-platform behavior and permissions. |
| Voice calls, audio and microphone | Web audio/media interfaces and native integration can use scoped Tauri commands; actual mic/security/stream behavior must be validated on each platform. | Native Rust audio capture and playback libraries can be reused behind the same Core API. UI toolkit selection alone does not establish Android background audio or Wayland capture permissions. |
| Testing and developer experience | Playwright already exercises the browser/production Core; reuse semantic testing, TypeScript, familiar React tooling; desktop/native and Android require dedicated tests. | Rust type checks and toolkit test facilities are useful, but independent desktop views need a second app UI test suite. egui's AccessKit and toolkit test tools help; Iced/Slint/GPUI offer varying component/interaction support. |
| Future Xanode features | Chat, coding views, private workspace navigation and rich multimedia can reuse the same HTML component design and client-side API adapters. | A separate native UI duplicates presentation, local view state, media/editor integration and accessibility tests. Core logic, policy, permissions, model management, jobs and persistence remain in Core for every strategy. |

These are documented capabilities and design estimates, not successful product acceptance tests. No comparison assumes production-ready Android, Wayland, audio, video, notification, drag-and-drop or assistive technology behavior without device/runtime verification.

## Cross-platform strategies and lifecycle

| Strategy | Source reuse | Estimated implementation and maintenance |
|---|---|---|
| A. Shared Tauri/React for desktop and Android plus browser | One presentation component library and API client; platform shell adapters differ. | Lowest rewrite and duplicated UI test burden. WebView memory is a real recurring cost, reduced when the UI is closed. Core remains standalone. |
| B. Native Rust desktop and Android with separate React web | Shared Rust state/view library where mobile components support it, separate browser UI. | High initial rewrite and two presentation stacks, plus mobile platform work and parity testing. Slint/egui Android capability alone is insufficient to guarantee accessible chat and media parity. |
| C. Native Rust desktop, React/Tauri Android and web | Native desktop UI plus shared web/mobile React components, same API schemas. | High desktop rewrite and two view stacks; realistic fallback if measured desktop resource savings justify ongoing cost. |
| D. Hybrid where native components prove useful | Mostly shared DOM frontend, native Rust adapters for measured bottlenecks. | Moderate targeted integration and more boundary tests; avoid general desktop native duplication. Useful only for profiled media/editor/native tasks. |

The Core is already an independent process. Closing any client releases its graphical process resources without stopping the server. Reopening discovers the same Core through HTTP. The production UI currently polls on its five-second schedule; explicit visibility-aware polling and render suspension are research/follow-up improvements, not shipped behavior. The study React client skips health polling while document-hidden, and egui skips while the OS reports minimized. Both preserve the same Core contract. A minimized window need not release cached graphics resources; closing/destroying the UI is the reliable resource-release boundary, with GPU effects requiring future measurements. Lazy-loading feature modules, bounding response rendering frequency and virtualizing histories are framework-independent mitigations. The product should support headless Core operation by default, close UI independently, reconnect on reopen, and load expensive views only on demand.

## Measured Windows results

Hardware and environment: Windows 11 x64 (kernel 10.0.26300), Intel Core 7 240H (10 physical / 16 logical cores), 15.6 GiB visible RAM, NVIDIA GeForce RTX 5050 Laptop GPU and integrated Intel Graphics, WebView2 159.0.4402.55, Rust/Cargo 1.100.1, release profile (optimized), Tauri 2.13.1 with React 19.3.1/TypeScript 5.9.3/Vite 8.4.4, egui/eframe 0.37.0 with Glow/OpenGL and egui_commonmark 0.26.0. No inference workload was started. Background system activity and OS file caches were not controlled. Free disk was monitored (approximately 15–17 GiB during the study); no experimental target directory or source dependencies were placed in the synchronized checkout.

The [principal anonymized results](ui-framework-results.json) contain **64 successful runs**, two repetitions per measured candidate/scenario, four-second nominal resource sampling for regular workloads and 30 seconds for minimized, switch and clear workloads. The baseline uses only the applicable health-only scenarios. Values below are medians of the two per-run median private-memory observations; parentheses show the range of those per-run medians in MiB. The CPU metric is a median of per-run mean core-equivalent percentages, with raw samples and intervals in the JSON.

| Workload | Production baseline private MiB | Tauri study private MiB | egui study private MiB |
|---|---:|---:|---:|
| Startup (0 synthetic messages) | 151.88 (151.44–152.33) | 152.62 (152.23–153.00) | 45.16 (45.05–45.27) |
| Idle, online | 148.74 (148.54–148.94) | 160.88 (160.38–161.39) | 46.37 (46.31–46.42) |
| Idle, offline | 147.87 (147.23–148.50) | 159.89 (159.56–160.23) | 46.30 (46.03–46.57) |
| Scroll 100 messages | — | 171.59 (170.12–173.05) | 51.53 (51.02–52.03) |
| Scroll 1,000 messages | — | 170.30 (169.86–170.74) | 51.49 (51.27–51.71) |
| Scroll 10,000 messages | — | 178.45 (177.65–179.25) | 52.93 (52.77–53.09) |
| Stream 20 tokens/s | — | 172.94 (171.69–174.19) | 50.84 (50.49–51.20) |
| Stream 50 tokens/s | — | 182.87 (181.99–183.75) | 51.22 (51.16–51.28) |
| Stream 100 tokens/s | — | 183.91 (183.82–184.01) | 51.89 (51.87–51.92) |
| Rich Markdown/code/image scrolling | — | 278.42 (277.30–279.54) | 59.70 (59.67–59.73) |
| Minimized, 30 s | 146.60 (145.33–147.88) | 155.80 (153.64–157.97) | 45.93 (45.75–46.11) |
| Switch 10,000-message conversations, 30 s | — | 180.20 (178.17–182.23) | 52.55 (52.38–52.71) |
| Clear 10,000-message conversation, 30 s | — | 207.53 (158.93–256.14) | 49.64 (49.44–49.85) |
| Resize and stream 100 tokens/s with rich content | — | 335.38 (331.12–339.63) | 71.09 (71.00–71.19) |

Selected process-tree and responsiveness observations:

| Workload | Tauri study summed working set MiB | egui study summed working set MiB | Tauri CPU % of one core | egui CPU % of one core | Tauri frame p95 ms | egui UI-pass p95 ms |
|---|---:|---:|---:|---:|---:|---:|
| Idle online | 370.88 | 99.98 | 0.00 | 0.00 | — | — |
| Scroll 10,000 | 385.82 | 106.33 | 19.20 | 0.00 | 7.10 | 17.21 |
| Stream 20 | 392.43 | 104.42 | 0.00 | 0.00 | 7.10 | 17.02 |
| Stream 50 | 397.30 | 104.81 | 0.00 | 0.00 | 7.10 | 17.05 |
| Stream 100 | 392.83 | 105.50 | 17.17 | 0.00 | 7.10 | 17.03 |
| Rich Markdown scrolling | 486.79 | 115.26 | 97.56 | 9.45 | 7.10 | 17.24 |
| Resize and stream rich content | 548.23 | 127.46 | 156.19 | 39.59 | 7.10 | 17.01 |

The webview group included seven processes in the sampled baseline and study runs; egui used one application process. Zero CPU samples are observations at the sampler's precision, not proof of no CPU activity. The web and native frame intervals measure distinct scheduling mechanisms and must not be interpreted as matched input latency. The rich scenario showed a substantially higher webview resource cost with the tested Markdown implementation. Fixed-height virtualization handles the synthetic datasets but does not establish variable-height production chat behavior.

The original executable was 8.02 MiB, the Tauri rich study 8.15 MiB, and egui 11.01 MiB. The system WebView2 engine is not included in the Tauri executable byte count. The final incremental optimized study workspace build took 90.76 seconds (shared dependency cache and both clients); individual clean compile times and package-installed sizes were not captured. The web build reported a roughly 507.5 kB minified JavaScript chunk and a Vite size warning; Markdown/highlighting can be lazy-loaded in a future approved improvement. No installer or VRAM claims are made.

The [supplemental anonymized results](ui-framework-supplement.json) contain another 18 successful runs, for **82 successful measured runs total**. The supplemental batch used three-second startup sampling and ten-second minimized/hidden resource sampling. The OS-verified window-state check passed in all 12 minimized/hidden runs. Its separately sampled medians of private bytes were:

| Workload | Production baseline (MiB) | Tauri study (MiB) | egui study (MiB) |
|---|---:|---:|---:|
| Minimized (10 s) | 153.21 | 159.03 | 45.79 |
| Hidden/background (10 s) | 148.68 | 158.72 | 46.11 |

| Launch | Production baseline window (ms) | Tauri window / ready marker (ms) | egui window / ready marker (ms) |
|---|---:|---:|---:|
| Principal first | 113 | 590 / 1041 | 768 / 895 |
| Principal repeat | 89 | 151 / 555 | 46 / 209 |
| Supplemental first | 56 | 59 / 454 | 58 / 188 |
| Supplemental repeat | 47 | 62 / 449 | 59 / 190 |

The supplemental profile is new, but the OS caches had warmed during the preceding suites. The two native first/repeat pairs have no persistent egui app profile. These are observed application launches, not controlled system-cold boot tests. A short controlled busy-loop validation of the CPU sampler measured 1.5 CPU seconds over a 1.5-second interval, supporting the counter's basic sensitivity; short workload observations can still undercount activity between samples.

Quality checks performed: optimized Rust workspace builds; the one shared Rust fixture/rate/frame-stat test; Rust formatting; TypeScript typecheck and Vite production build; two Python aggregation/anonymization tests; PowerShell AST syntax checks; Prettier formatting. The running rich clients produced readiness markers and scenario frame telemetry. Separate screenshot/accessibility inspection was attempted for the Tauri study, but the computer-use permission was unavailable. The owner requested concluding with the existing measurements, so independent visual/assistive-interaction verification, extended endurance testing and further Clippy analysis were not undertaken. Existing F00-03 Windows health-only desktop verification remains valid evidence for the production baseline, not rich-client accessibility certification.

First and final private-memory samples for repeated clearing were Tauri 202.62/205.88 MiB and egui 47.68/49.74 MiB (medians across runs). The wide Tauri clearing range suggests allocator/cache and workload variability. Neither result establishes immediate memory recovery or the absence of an endurance leak. The 30-second switch/clear tests provide short-duration observations only.

## Proposed decision matrix

Scale: 1 = poor fit, 3 = adequate with material work, 5 = strongest observed/documented fit. Scores are advisory estimates informed by the measured Windows data and upstream documentation. Resource efficiency is scored comparatively for these builds, not a claim about unmeasured VRAM or future inference coexistence. Cross-platform scores reflect documented platform potential and the required architecture, not runtime certification. Unmeasured frameworks are screened separately; assigning a numeric resource score would invent evidence.

| Criterion | Weight | Tauri/React (A) | egui desktop + React web/mobile (C) | Justification |
|---|---:|---:|---:|---|
| Resource efficiency | 30% | 2 | 5 | egui's measured median private bytes are about 71% lower at idle and 79% lower in the rich workload. Tauri remains close to idle CPU measurement but has multiple web processes and greater active CPU in the tested stress cases. GPU allocations remain unknown. |
| Cross-platform compatibility | 25% | 4 | 3 | Tauri supplies documented desktop/mobile routes and an ordinary DOM browser build. egui desktop is documented; web/mobile capabilities exist but canvas/IME/accessibility limits make a separate React client a practical requirement. Neither Linux nor Android was runtime tested. |
| Product quality and usability | 20% | 4.5 | 3.5 | Both demonstrate rich chat rendering and basic interaction. React can reuse semantic HTML, proven rich components, editor/media libraries and responsive layouts. egui has a viable rich reader and native UI but needs more advanced editing, mobile and assistive integration work. |
| Maintainability and reuse | 15% | 5 | 2 | One React presentation layer and existing Playwright suite benefit desktop, browser and mobile. Native desktop introduces a second presentation/widget/testing surface and parity work while preserving common Core contracts. |
| Ecosystem and licensing | 10% | 5 | 4 | Both are permissively licensed and have active documentation/communities. Tauri/React have broad mature web/native plugin ecosystems; egui/CommonMark is active pre-1.0 with narrower rich-client integration alternatives. |
| Weighted result (out of 5) | 100% | **3.75** | **3.65** | Close advisory result; there is no measured Linux/Android/VRAM evidence to justify a compelling production migration now. |

Slint, Iced and GPUI receive no aggregate score because the resource weight is unmeasured, and screening gaps are described above. For sensitivity, shifting ten percentage points from cross-platform compatibility and product quality (five each) to resources gives Tauri 3.53 and egui 3.83. The choice would shift if measured resource savings and inference coexistence become more important than a shared accessible frontend; the owner may choose that trade-off.

## Recommendation and migration requirements

Recommend strategy A now, with strategy D available for a proven bottleneck. Retain the current Tauri/React frontend as the shared product UI and Core as an independent process. The native egui result is a meaningful resource-saving alternative: about 115 MiB less private memory idle, about 126 MiB less with 10,000 messages and about 219 MiB less on rich Markdown scrolling, on this host. However, the application also targets an accessible browser and Android, and the likely maintenance burden of a second full UI is significant. The native candidate does not become unsuitable because of this recommendation.

For a retained frontend, the approved follow-up should focus on visibility-aware polling, avoiding unnecessary renderer processes, closing the UI independently from Core, virtualization and bounded stream updates, and lazy-loaded rich components. These are engineering requirements to verify incrementally, not changes made by this study. Measure actual VRAM and RAM coexistence with a model only after the inference milestone permits it.

If the owner instead chooses a native desktop path, preserve the current web and Android strategy and the existing API. Prototype variable-height virtualized rich histories, accessible text selection, editor/IME/DPI behavior and native dialogs/media/notifications on Windows/Linux/Wayland before adopting the renderer. Reuse typed API/event schemas and common design tokens; keep only client-specific presentation and ephemeral state local. Maintain two separate UI test suites and shared API contract tests, package only after license and platform checks, and keep the browser fallback. Repeat v0.0.1 regression verification before changing the release baseline. Additional feature modules remain assigned to their original phases.

The [proposed ADR-022](adr-022-ui-strategy-proposal.md) requires owner approval. Do not merge the research workspace into production or implement migration changes in F00-06.
