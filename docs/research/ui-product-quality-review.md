# Desktop, browser and mobile product quality reassessment

F00-06 measured release versions of equivalent rich prototypes on Windows. The source and raw data remain available in [the previous study](ui-framework-evaluation.md), including 82 runs across the study and supplement. The owner's revised priority explicitly favors substantial resource savings even at extra UI development cost.

| Private memory median (MiB) | Tauri + React | egui | Reduction |
|---|---:|---:|---:|
| Idle | 160.88 | 46.37 | 71% |
| 10,000 messages | 178.45 | 52.93 | 70% |
| 100 tokens/s | 183.91 | 51.89 | 72% |
| Rich Markdown/code/images | 278.42 | 59.70 | 79% |
| Resize during rich streaming | 335.38 | 71.09 | 79% |

The benchmark pairs equivalent fixture data and virtualized message rows; private memory is not unique physical RAM, GPU consumption or a guarantee of inference speed. Prior scores were 3.75 Tauri and 3.65 egui; increasing resource weight to 40% favors egui. The documented capabilities and prior source are the evidence for the product comparison; no new visual runtime inspection or screenshot was obtained for F00-07. The existing preview image in experiments is fixture artwork, not a screenshot. Visual comparison remains incomplete.

| Quality | egui desktop | React/Tauri and React browser |
|---|---|---|
| Style and layout | Custom theme, reusable widgets, spacing and typography, responsive panels, animated transitions possible; design system must be built and maintained | CSS typography, layout, reusable components and animation ecosystem; faster expected polish |
| Chat | Existing prototype supports rich Markdown, syntax, previews, scrolling and streaming; custom text/selection behavior and virtual row sizing need refinement | Existing prototype supports DOM rich Markdown, highlighting, selection, clipboard, virtual list |
| Text input and localization | Unicode, clipboard, DPI and IME facilities documented; actual multilingual input, composition, mixed direction and selection need hands-on tests | Browser-native editing, IME, multilingual text; actual embedded WebViews still require tests |
| Accessibility | Optional AccessKit support documented; verify nodes, labels, focus order, keyboard, screen reader and high contrast in real application. Custom widgets add cost | Semantic DOM, ARIA and established accessibility tools; still requires a11y acceptance and platform testing |
| Desktop integration | Native dialogs, tray, notifications, files/DnD, media and microphone available through separate Rust/OS crates; integrate only as needed | Tauri plugins and web UI facilities cover many integration points; permission and media behavior depend on OS |
| Future complex product | Custom chat, editor, graphs, workspace panels, voice/timeline and ComfyUI views feasible; extra component, media and accessibility implementation | Larger rich-content, editor, waveform and accessibility ecosystem; desktop/web/mobile reuse reduces ownership |
| Android | Documented eframe/winit Android target does not establish polished mobile keyboard, touch, accessibility or lifecycle | React in Tauri 2 Android system WebView is a candidate; native audio/notifications/background and lifecycle need actual Android tests |
| Browser | WASM/canvas supported with documented platform accessibility/editor limitations | Ordinary React DOM and CSS, standard browser API, established product fit |

Hermes desktop at the audited commit packages Electron with React/TypeScript. Its source is useful for interaction and layout reference; importing it wholesale would introduce desktop Chromium packaging and runtime overhead without a measured advantage. Neither its desktop nor browser UI implements Xanode's privacy and permission model.

Recommendation: make egui the preferred desktop candidate, conditional on a separate owner-approved quality gate before replacing Tauri. Preserve React for browsers and initially use the same React UI in Tauri Android; keep web fallback independent. Reuse shared OpenAPI/event schema, generated bindings where justified, translation keys/assets, fixture tests and design tokens, with client-specific widgets. No business rules belong in clients. Estimate 8–15 developer-days for a representative accessible native desktop chat/design foundation and 3–7 for parity verification; a shared React implementation likely requires 4–8 plus 2–4 respectively. These are estimates, not measured productivity.

Desktop acceptance must include actual comparable screenshots, manual text selection/clipboard, keyboard and screen-reader walkthrough, Unicode/IME, per-monitor DPI, narrow layout, smooth scroll while streaming, rich image/code, theme contrast, file/dialog capabilities and release process-tree measurement. Verify Windows and Linux including Wayland before asserting platform readiness. Android must be tested on a device for touch, lifecycle, notifications and audio. If egui cannot meet the mandatory accessibility/product acceptance criteria at reasonable cost, retain Tauri. The Core continues headless; clients close independently, minimize polling/repaints, reconnect and lazily load optional features. Full desktop exit should release its GPU context; device-specific GPU tests remain required.
