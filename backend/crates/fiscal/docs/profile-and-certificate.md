# fiscal: profile and certificate

## FiscalProfile

The company as the issuer of notes. One per company.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | the primary key; the issuer's document comes from `party` (`CompanyDirectory`): a CNPJ, or a CPF (a farm whose company is a rural producer issuing with his CPF) |
| legal_name | `String` | required (razão social, or the producer's name) |
| trade_name | `Option<String>` | nome fantasia |
| state_registration | `String` | required (IE) |
| tax_regime | `TaxRegime` | required |
| address | `Address` (shared_kernel) | required |
| environment | `NfeEnvironment` | starts as `Homologation` |
| series | `Option<i32>` | **starts empty**, set only by the owner; typed **0 to 889** (890 to 899, NF-e avulsa, and 900 to 999, the old SCAN contingency, are reserved by SEFAZ and never used by the company's system; user, 2026-12-17, Q-26 (nfe)); a stored value of 0 to 999 is kept as stored (the database's `CHECK` is 0 to 999); see Series and last number start empty |
| next_number | `Option<i64>` | the **homologation** counter: the next homologation note's number in the series, 1 to 999,999,999, or 1,000,000,000 once 999,999,999 was issued (the series is exhausted, `series_exhausted`) (ADR 0050 D3.1: the counter every note issued before N1 used); **starts empty**: the owner types the last number issued (0 to 999,999,998) and the system stores it plus 1 |
| next_production_number | `Option<i64>` | the **production** counter (ADR 0050 D3.1, N1), set the same way; starts empty on every profile |
| payment_means | `Option<PaymentMeans>` | the payment means of every note's installments (`tPag`), by its NF-e code: `01` dinheiro, `02` cheque, `15` boleto, `16` depósito, `17` PIX dinâmico, `18` transferência, `20` PIX estático, `90` sem pagamento. The codes that need more data on the note (cards, `99` outros) are not offered. **Starts empty**; set, it can be changed but not cleared. Empty, no note is issued (`nfe_data_pending`) |
| certificate | `Option<Certificate>` | the A1 certificate, once uploaded: the `.pfx` file and its password, encrypted, the `owner` (the name in it), `expires_at`, and `last_warned_days` (see Certificate and Certificate expiry warning) |
| updated_at | `DateTime<Utc>` | |

## Homologation first

- A new profile starts in `Homologation`: its notes go to SEFAZ's test environment and have no fiscal value. Only the owner switches to `Production`, and only with a complete profile and a valid certificate.
- The switch to `Production` is also refused while the production counter is empty (`production_number_missing`, see Errors), after the checks above; the environment stays `Homologation` (user, 2026-12-17, Q-27 (nfe) (b); `docs/product/features/nfe-number-voiding.md` AC-21, AC-31 at the repository root). With it filled, the dialog (not built yet) shows "A próxima nota em produção será a nº {n}." before confirming. Whether an empty series refuses the switch too is open (Q-29 (nfe)).
- In `Homologation`, the recipient's name goes as `NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL`, as SEFAZ requires.

## Numbering per environment

> User, 2026-12-16, Q-5 (nfe); backlog #17 slice 0, a prerequisite of production issuing; `docs/product/features/nfe-number-voiding.md` AC-18 to AC-23 at the repository root. Built by ADR 0050 N1 and N2.

- Homologation and production number independently at SEFAZ: the profile keeps one next number per environment of its series, and an issue takes the number of the environment the note is built for. Nothing is voided for the numbers used by tests.
- An issued note's number is unique per company, environment, series, and number.
- Each counter is set by the owner until the first note of its environment on the current series; then `next_number_locked` applies to that counter. A series change empties both counters and unlocks them (see Changing the series). The switch to production shows the production next number before confirming.
- The schema change (a counter per environment; the issued notes' unique number per environment, replacing the current unique index) goes to the Architect and the DBA; replacing the index needs the user's explicit approval (`backend/docs/production-data.md`).

## Series and last number start empty

> User, 2026-12-17, Q-25 (nfe) (b), Q-26 (nfe) (a) with the series limited to 0 to 889, Q-27 (nfe) (b); `docs/product/features/nfe-number-voiding.md` AC-24 to AC-33 at the repository root. Texts approved 2026-12-17 unless marked proposed. Built in the backend (the API takes `series`, `last_homologation_number` and `last_production_number`, and answers `series`, `next_number` and `next_production_number`, each `null` when empty); the profile screen's fields and hints come with a frontend task. Q-28 (`series_reserved`) and Q-29 (an empty series on the switch) are open and not built.

| Rule | |
|---|---|
| Empty start | a new profile has no series and no counter in either environment: no default 1, nothing suggested or copied from another company. The profile saves without them |
| The input | the owner types the series (0 to 889) and, per environment, the number of the last note issued in this series (label proposed: "Número da última nota emitida nesta série"); the system stores the counter as that number plus 1, so the previous system's sequence goes on without repeating or skipping a number. 0 means no note issued yet; so the input is 0 to 999,999,998 and the counter 1 to 999,999,999. Under the field: "A próxima nota será a nº {n}."; once locked, "Próximo número: {n}" |
| Input errors | 422 `invalid` on the field, nothing saved: `series` not a whole number or outside 0 to 889, "Informe uma série de 0 a 889." (replaces "Informe a série, um número inteiro de 1 a 999."); a last number not a whole number or outside 0 to 999,999,998, "Informe um número de 0 a 999.999.998." The limit is checked on the value sent at save, never on a note already numbered |
| Reserved series | 890 to 899 (NF-e avulsa) and 900 to 999 (the old SCAN contingency) are reserved by SEFAZ: the company's system never issues on them, in any mode, contingency included. The database's `CHECK` on `series` (1 to 999 before this rule) is widened to 0 to 999 and never narrowed to 889, so no stored value is refused. A stored series of 890 to 999 is open (Q-28 (nfe), `docs/pending.md` item 7): proposal, kept as stored; the issue, its preview, and the switch to production refused with `series_reserved`; the owner's next save needs 0 to 889 |
| Production switch | refused while the production counter is empty (see Homologation first) |
| Who | the owner only (Q-21 (nfe) (a)); each counter until the first note of its environment on the current series, then `next_number_locked`; a series change unlocks both (see Changing the series). The lock is checked again in the save's own transaction, after the profile's row is locked, so a note committed between the check and the save still refuses the change. The profile's answer (get, update, set certificate, set environment) carries `next_number_locked` and `next_production_number_locked`, true once a note of that environment was issued on the current series, so the screen shows the field read-only without trying a save (designer request, 2026-12-17) |
| Refusal | an issue, or its preview, whose profile has no series, or no counter for the environment the note is built for, is refused with `nfe_data_pending`, one sentence per missing item (see Errors in `docs/issuing.md`); no number is taken. A counter of the other environment left empty doesn't block. A retry keeps its note's own series and number and is not refused for this |
| Existing profiles | a release never blanks, recomputes, or changes a stored series or counter (`backend/docs/production-data.md`): profiles saved before this rule keep their series and `next_number` as stored, even the 1 filled by default. The production counter added by Numbering per environment is a new value: it starts empty on every profile, since no production note exists yet (AC-22's check) |
| Audit and export | an empty series or counter is `null` in the audit's before and after (`fiscal.profile.update`) and an empty cell in `perfil_fiscal.csv` |

## Changing the series

> User, 2026-12-18, C2 (a); `docs/product/features/nfe-number-voiding.md` AC-34 to AC-42 at the repository root. A counter belongs to its series: a new series never keeps the old one's counters (rejected: keeping the counter). Texts marked proposed are not approved. Built in the backend without a migration: the lock is computed from the issued notes of the profile's current series (`fiscal.invoices.series`), and an empty counter is never locked; the screen's texts come with a frontend task. Q-30 is open and not built.

| Rule | |
|---|---|
| Clearing | a profile save whose `series` differs from the stored one empties the counters of **both** environments in the same transaction, locked or not; a last number sent in that save for an environment sets its counter (plus 1, as The input above). A save without `series`, or with the stored one, clears nothing; nor does a series filled for the first time (none stored), which keeps the counters typed before. Applies to any series change, an exhausted series included. The other writes of the profile (set certificate, set environment) never write the series or the counters |
| Lock | each counter is editable again after a series change, until the first note of its environment on the new series; then `next_number_locked` again. The profile's answer carries `next_number_locked` and `next_production_number_locked` accordingly. Without a series change, a last number sent for a locked counter still answers `next_number_locked` |
| Empty after a change | the issue and its preview of that environment are refused with `nfe_data_pending` (see Refusal above); the switch to production with `production_number_missing` while the production counter is empty |
| Notes already numbered | keep their own series and number: a retry, the processing check, and a cancellation never take a number of the new series. An issue never combines the new series with a number of the old series' counter: the numbering `UPDATE` also matches the note's series, so a series change committed between the issue's read of the profile and its numbering makes the numbering fail; the issue reads the profile again and, finding another series, stops with 409 `invoice_preview_changed` ("A nota mudou depois da prévia. Gere uma nova prévia."), no number taken |
| Exhausted | a counter at 1,000,000,000 (999,999,999 issued) refuses its environment's issue with `series_exhausted` (see Errors in `docs/issuing.md`); the profile screen shows, for that environment, "A série chegou ao último número. Mude a série para continuar emitindo." (proposed) in place of the next number |
| In production (open, Q-30 (nfe)) | proposal: a series change of a profile in `Production` must carry the production last number, otherwise 422 `invalid` on `last_production_number`, "Ao mudar a série, informe o número da última nota emitida nesta série em produção." (proposed); in `Homologation` nothing is required. Not built until the user answers |
| Below a number used (Q-31 (nfe) (a), user, 2026-12-24) | a last number below an issued note this system holds in that environment and series (any status) is refused, 422 `invalid` on the field, nothing saved: "Este sistema já tem a nota nº {n} nesta série em {produção / homologação}. Informe um número igual ou maior." ({n} the highest). A last number whose next one is in a voiding `Sending` or `Registered` is refused too, on the current series as on an old one: "O número {n} desta série já foi inutilizado ou está sendo inutilizado em {produção / homologação}. O último número usado precisa ser {fim} ou maior." ({n} the number that would come next, {fim} the last of the range, neighboring ranges counted as one). A lower one whose next number is free is accepted, because an issue leaves the voided ranges by itself. The highest itself is accepted, and so is going back to a series used before. Compared again in the save's own transaction, under the profile row's lock, which an issue and a voiding also take. The next number, wherever it is read and when an issue takes it, is the first from the counter on that is in no such voiding. A save that sets no counter does not compare, unless the stored series, read under that lock, is no longer the one it writes: then a counter not above the highest number, or in a voided range, answers 409 `conflict`, nothing saved. An exhausted series can't be used again in that environment: no last number typed is as high as its 999,999,999 |
| Screen | typing a series different from the stored one turns both counters into empty, editable last-number fields and shows "Ao mudar a série, informe o número da última nota emitida na nova série em cada ambiente. O contador da série {antiga} não passa para a nova." (approved by the Maestro under the user's delegation of 2026-12-19); typing the stored series back restores them |
| Production data | no release clears a stored counter: only the owner's save does. Series and counters are already nullable (ADR 0050 N1), so this needs no migration that drops or narrows anything; a stored mark for the lock's restart, if the Architect needs one, is an additive column filled so every profile keeps today's lock state |

## Value objects

- `NfeEnvironment`: `Homologation` or `Production`. Stored as `homologation` / `production`.
- `TaxRegime`: `Simples`, `SimplesExcess`, `Normal`, or `Mei`, the CRT codes 1 to 4. Stored as `simples` / `simples_excess` / `normal` / `mei`.

## Certificate

- Uploaded as a `.pfx` file with its password (`multipart/form-data`, axum's `Multipart`). It must open with the password, belong to the root of the company's document (the kernel's `Document::root()`: the whole CPF, or the first 8 characters of the CNPJ), and not be expired (`DomainError::Invalid` otherwise).
- The password has at most 256 characters: a longer one is refused before the file is opened (`invalid` on `password`, "A senha do certificado pode ter no máximo 256 caracteres."), since every key derivation hashes the whole password.
- The file and the password are stored encrypted with AES-256-GCM, with the key in `CERTIFICATE_KEY` (see `app/CLAUDE.md`): the only credential kept in the database. They are decrypted only to call the gateway, and never go to a response, a log, an audit record, an event, or the company's data export (which carries only the certificate's owner and expiry).
- Each sealed value is a format version byte (2), a key id byte (1, the current `CERTIFICATE_KEY`; it lets a later key rotation tell the keys apart), the 12-byte nonce, and the ciphertext. Its associated data binds it to the company's id and to its field (`pfx` or `password`), so a value moved to another company or swapped with the other field doesn't open.
- The upload's `file` part is read only up to 64 KB plus one byte, and the route takes a body of at most 128 KB, so a large upload is never buffered.
- Every opening of a `.pfx` (the upload, signing a note or an event, and the SEFAZ client's identity) first reads its PKCS#12 iteration counts, before deriving any key, following the path fiscal-crypto's parser takes through the file: the MAC's (`MacData`), each encrypted section's (PBE with SHA-1 and RC2-40 or 3DES, or PBES2 with PBKDF2), and each shrouded key bag's. A count above 1,000,000, a count wider than four bytes, or counts adding up to more than 3,000,000 refuse the file (`invalid` on `file`, "O arquivo não traz um certificado digital válido."; a gateway failure when signing or calling SEFAZ). The limits also hold for a certificate already stored: one over them stops signing until a new certificate is uploaded; none is expected. Real A1 certificates use about 2,048 to 10,000, sometimes up to 600,000.
- What a derivation costs is its count times the blocks of output it makes, so every output length is bounded too. The MAC derives as many bytes as its digest has, so its algorithm must be SHA-1 with a 20-byte digest or SHA-256 with a 32-byte one; any other algorithm or length refuses the file the same way (`invalid` on `file`). The other lengths are fixed by the scheme, never read from the file: PBE's key (5 bytes for RC2-40, 24 for 3DES) and 8-byte IV, and PBES2's key (32 bytes for AES-256-CBC, 16 otherwise; the `keyLength` in the file is ignored, as fiscal-crypto does).
- A key bag inside an encrypted section is reached only by decrypting that section, whose count was checked first, with the algorithms and crates fiscal-crypto uses (`pkcs12`'s KDF, and `pbkdf2` with SHA-1 or SHA-256). Certificate bags are read along the same path fiscal-crypto takes. A structure this reading doesn't follow is refused as a file that doesn't open (`invalid` on `password`, "Não foi possível abrir o certificado. Confira o arquivo (.pfx) e a senha."), never handed to fiscal-crypto unchecked. So is a MAC count the `pkcs12` parser can't hold (2^31 or more, or wider than four bytes): the file doesn't parse, like any malformed file, and nothing is derived.
- fiscal-crypto's parser can panic on some malformed files (e.g., a length of nine bytes, which overflows). Opening catches the panic and answers as for a file that doesn't open (`invalid` on `password` at upload; a gateway failure when signing or calling SEFAZ), logging only that fiscal-crypto panicked.
- Uploads and the other openings take their turns from separate pools, so uploads never hold up signing or SEFAZ: in the whole process, at most 1 upload opens at a time, and at most 2 other openings (signing a note or an event, and the SEFAZ client's identity) run at once, each off the runtime. An upload that finds another upload opening doesn't wait: it is refused at once, never opens, and doesn't blame the file (`invalid` on `file`, "O sistema está ocupado agora. Tente enviar o certificado de novo em alguns instantes."). An upload that gets its turn opens within a 10-second limit; an opening that passes it refuses the upload (`invalid` on `file`, "O certificado demorou demais para abrir. Exporte o arquivo (.pfx) de novo e envie-o.") and finishes on its own, keeping the upload turn until then. Signing a note or an event and the SEFAZ client wait, without holding a blocking thread, at most 30 seconds for one of their 2 turns, which uploads never take; past it, the call is a gateway failure (502 `gateway_error`), logged as the certificate openings being busy, never blamed on the certificate, and the opening doesn't run.
- In memory, the uploaded or decrypted file and password and the private key's PEM are held in `zeroize::Zeroizing`, so they are wiped when dropped: the upload's file and password in the handler (the file read into a buffer allocated once at 64 KB plus one byte, so it never moves and leaves no copy behind; both wiped on every early error), in `SetCertificateUseCase`, and in the reader; `CertificateSecret`; the plaintext the cipher seals; the sections and keys the iteration check decrypts; the opened key; and the PEM given to the SEFAZ client's identity. The copies the libraries make can't be wiped from this module: fiscal-crypto's while opening (the decrypted PKCS#8 key and its base64 text) and inside `sign_xml` and `sign_event_xml` (the PEM decoded again; the `rsa` key itself wipes on drop), reqwest's `Identity` and rustls's client configuration (for the client's lifetime), and, of the upload, only axum's, hyper's, and multer's (axum's multipart parser) own buffers of the request body.
- `rsa` 0.9 (through fiscal-crypto) has the advisory RUSTSEC-2023-0071 (Marvin: the timing of private-key operations can leak the key), with no fixed release. Accepted as known: the key only signs XML inside the process, and measuring that timing remotely is impractical behind SEFAZ's latency and the `invoice:create` permission.
- The profile's `get` shows only the certificate's `owner` and `expires_at`.
- The owners are warned before it expires (see Certificate expiry warning).

## Certificate expiry warning

- Every day, `app` runs `AlertExpiringCertificatesUseCase` (`System`). It reads the certificates of every company, the only read in this module not filtered by one company, and computes each one's `days_left`: the date of `expires_at` minus today, both in Brasília time. It reads only what it needs (the company, its name, `expires_at`, and `last_warned_days`), never the sealed file or password.
- The thresholds are 30, 15, 7, and 1 day before, and the day itself (0). A certificate whose `days_left` is at or below a threshold it wasn't warned about yet gets one warning, with its real `days_left`, and `last_warned_days` becomes the smallest threshold at or above `days_left`. So each run sends at most one warning per certificate, a day the job didn't run is made up on the next run, and a certificate uploaded with 10 days left is warned at once, then at 7, 1, and 0.
- A warning publishes `CertificateExpiryDetected` (`company_id`, `company_name`: the profile's `trade_name`, or else its `legal_name`, `expires_at`, `days_left`) and sets `last_warned_days`, in one transaction per certificate, with one `ActionPerformed` (`fiscal.certificate.warn_expiry`, actor `System`, the company's `company_id`).
- `notification` sends it to the company's owners, by e-mail and by WhatsApp.
- After the day it expires, there are no more warnings: notes can't be issued (`fiscal_profile_incomplete`) until a new certificate is uploaded. A new certificate starts with `last_warned_days` empty.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| profile get / update | owner only (`get` also `fiscal_profile:read`: decided, not built, #142) | `update` changes everything but `environment`, each counter after the first issued note of its own environment on the current series (`next_number_locked`), and the certificate; a series change empties both counters (Changing the series). The series and counters start empty and each counter is set from the last number issued (Series and last number start empty). No permission lets anyone else change the profile, the accountant included: he sees it and asks the owner (user, 2026-12-17, Q-21 (nfe) (a)). The installments' payment means starts empty too (Q-23 (nfe) (a)) |
| profile set certificate | owner only | see Certificate |
| profile set environment | owner only | see Homologation first |
| alert_expiring_certificates | `System` only | `AlertExpiringCertificatesUseCase`, run daily by `app`; see Certificate expiry warning |

## Routes

- Profile (owner only): `GET /fiscal-profile` (404 until the first save), `PATCH /fiscal-profile` (the first save creates it with every required field), `POST /fiscal-profile/certificate` (`multipart/form-data`: `file`, the `.pfx` up to 64 KB, and `password`), `POST /fiscal-profile/environment` `{ environment }`. The profile carries the company's `document` and `document_kind` (`cnpj` or `cpf`), and of the certificate only `owner` and `expires_at`.
- `app` limits `POST /fiscal-profile/certificate` to 5 per user in 10 minutes, since opening each file costs CPU: above that, 429 `too_many_requests` ("Muitas tentativas. Tente novamente mais tarde.").

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `fiscal_profile_incomplete` | 422 | Para emitir notas, complete o perfil fiscal e envie um certificado digital válido. | issue, retry, or cancel without a profile or a valid certificate; production without a valid certificate |
| `next_number_locked` | 422 | O próximo número é controlado pelo sistema depois da primeira nota emitida. | profile `update` changing an environment's counter after that environment's first issued note on the current series, without changing the series |
| `voiding_pending` | 422 | Há uma inutilização de números esperando a resposta da SEFAZ. O estado do endereço só pode mudar depois dela. | profile `update` changing the address's state while a voiding of the company, in any environment, is `Sending`; checked again in the save's own transaction (proposed text) |
| `production_number_missing` | 422 | Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal antes de passar para produção. (approved by the user, 2026-12-18, C1) | set environment to `Production` while the production counter is empty, after `fiscal_profile_incomplete`; the text lives in one constant, `PRODUCTION_NUMBER_MISSING` (Q-27 (nfe) (b)) |
| `series_reserved` (name for the Architect) | 422 | A série {série} é reservada pela SEFAZ e não pode ser usada por este sistema. Mude a série no Perfil fiscal. (proposed, not approved) | proposal, pending Q-28 (nfe): issue, its preview, or the switch to production with a stored series of 890 to 999 |

## Tables

| Table | Description |
|---|---|
| `fiscal.profiles` | one row per company, with the address in its columns; `trade_name`, the address's `complement`, `series`, `next_number`, `next_production_number` and `payment_means` (two digits) are its nullable columns (no default for the series, the counters, and the payment means) |
| `fiscal.certificates` | the certificate of each profile that has one, 1:1 (primary key `company_id`): the encrypted file and password, the owner, the expiry, and `last_warned_days` (`SMALLINT`, its only nullable column) |
