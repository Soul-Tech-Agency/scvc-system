# 2026-10-27 — The product name "SCVC Sistemas" on the screens and in Claude's connector

- Scope: user decision of 2026-10-27: frontend APP_NAME (page titles, brand mark "S", favicon, assistant consent and connections, purge and export texts) and the MCP resource_name shown in Claude's connector. Developer-facing names stay (OpenAPI title, package names). The backend notification texts read APP_NAME from the environment: the deploy sets APP_NAME="SCVC Sistemas".
- Revision: build/brand-name 659c013, d448b3e, 04bcf96.
- Gates: QA [Frontend] changes required (e2e brand mark still 'M', favicon 'M'), fixed and approved 04bcf96; Code Reviewer same finding, approved 04bcf96. No security review (text only).
- Not verified: Playwright e2e (release checkpoint).
- Notes: the tasks media message already read 'Envie em JPG, PNG ou WEBP.'; the screen spec attachments.md is on the designer's list.
