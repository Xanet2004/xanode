# ADR-024 — Prefer egui desktop subject to product-quality acceptance

Status: accepted for the v0.0.1 desktop direction following the owner-approved F00-08 migration, verified Windows UI smoke and [successful hosted Windows/Linux CI](https://github.com/Xanet2004/xanode/actions/runs/50492663793). Supersedes ADR-022 for desktop selection. Tauri remains the fallback while native Linux GUI/Wayland and full accessibility acceptance remain outstanding.

Context: equivalent Windows release prototypes show approximately 70–79% lower egui private memory across selected workloads. The owner accepts extra development effort for a lightweight UI. egui native platform and accessibility capabilities are documented but product-level screen reader, Linux/Wayland, Android and visual parity remain unverified.

Decision: use egui for desktop, retain React browser and evaluate React/Tauri Android in the mobile phase. Share public API/event contracts, fixtures, i18n and design assets; keep business authority in Core. Retain the Tauri desktop fallback. Complete platform-specific accessibility and Linux native GUI checks before relying on those capabilities; Android remains a future platform acceptance task. Do not select Hermes Electron desktop as a replacement without comparative evidence.

Consequences: additional native widget and release/quality maintenance with substantially lower measured private memory. F00-08 authorizes the health client migration, while chat and Android remain future work. See [product review](ui-product-quality-review.md).
