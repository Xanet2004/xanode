# ADR-024 — Prefer egui desktop subject to product-quality acceptance

Status: proposed; reassesses proposed ADR-022 without approving or replacing the current Tauri client.

Context: equivalent Windows release prototypes show approximately 70–79% lower egui private memory across selected workloads. The owner accepts extra development effort for a lightweight UI. egui native platform and accessibility capabilities are documented but product-level screen reader, Linux/Wayland, Android and visual parity remain unverified.

Decision proposal: retain React browser and evaluate React/Tauri Android in the mobile phase; prefer egui for desktop if the owner approves and representative visual, accessibility and interaction gates pass. Share public API/event contracts, fixtures, i18n and design assets; keep business authority in Core. Keep Tauri desktop as fallback if the quality gate fails. Do not select Hermes Electron desktop as a replacement without comparative evidence.

Consequences: additional native widget and release/quality maintenance with substantially lower measured private memory. No production migration is authorized in F00-07. See [product review](ui-product-quality-review.md).
