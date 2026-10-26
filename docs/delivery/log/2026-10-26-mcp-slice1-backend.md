# #57 MCP assistant, slice 1 backend (connection and reads)

- **Scope:** [mcp-assistant](../../product/features/mcp-assistant.md) slice 1; ADR [0001](../../adr/0001-mcp-server.md). S1 the assistant mark on the caller and the audit events; S2 the OAuth 2.1 authorization server in auth (CIMD, PKCE S256, consent, rotating refresh, revocation, introspection) and the owner's enablement in party; S3 the app wiring (assistant tokens only with the MCP secret, membership and enablement checked per request, member ∩ scope, never owner, no writes, limits per member and per company, every route classified open or closed to assistants, the internal employees endpoint); S4 the audit "via assistente"; S6 the `backend/mcp` server (read tools, deny-list, employees' data hidden everywhere, limits); deploy guide `docs/deploy/mcp.md`.
- **Revision:** merge 61d105e9 of `build/mcp-s3` (1b8b0cb6) into `build/first-round`; pushed.
- **Data in production:** additive migrations: party `add_company_assistant_enabled`, auth `create_assistant_tables`, audit `add_assistant_connection_id`.
- **New dependency:** rmcp 3.7.0 (official MCP Rust SDK); reqwest and serde_urlencoded in auth. cargo audit and deny clean.
- **Gates:** each piece passed backend QA and QA [Security], most after one to three rounds of fixes (highest: an employee-filter bypass by uuid formatting, fixed). Workspace 7195 tests.
- **Known limitations:** HR and time clock out until the legal basis is confirmed; no screens yet (S5); the user publishes manually.
