# ADR-024 — Prefer egui desktop subject to product-quality acceptance

Status: conditionally accepted by the project owner in F00-08. Adopt egui desktop and retain Tauri until visual, product and platform acceptance. Supersede ADR-022 after the egui acceptance criteria pass.

Context: equivalent Windows release prototypes show approximately 70–79% lower egui private memory across selected workloads. The owner accepts extra development effort for a lightweight UI. egui native platform and accessibility capabilities are documented but product-level screen reader, Linux/Wayland, Android and visual parity remain unverified.

Decision proposal: retain React browser and evaluate React/Tauri Android in the mobile phase; prefer egui for desktop if the owner approves and representative visual, accessibility and interaction gates pass. Share public API/event contracts, fixtures, i18n and design assets; keep business authority in Core. Keep Tauri desktop as fallback if the quality gate fails. Do not select Hermes Electron desktop as a replacement without comparative evidence.

Consequences: additional native widget and release/quality maintenance with substantially lower measured private memory. F00-08 authorizes the health client migration, while chat and Android remain future work. See [product review](ui-product-quality-review.md).
