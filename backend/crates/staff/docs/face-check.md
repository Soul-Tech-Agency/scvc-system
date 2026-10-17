# staff: face check (second slice)

**In Pending** (see `CLAUDE.md`): decided, not built until file storage is shared (backlog #33) and the user chooses the provider.

Decided by the user: a photo at each punch, checked by AI that it is really the person, "only to check it's the person and then discard it". The reference photo is kept while the person works there and deleted when he leaves. Each punch photo is deleted right after the check, keeping only the result. When the check fails, the photo stays until a manager reviews it, then is deleted.

A face photo used to recognize a person is biometric data, sensitive under the LGPD (art. 5 II, art. 11). The legal basis is the employee's written consent (art. 11 I), specific and revocable. An employee who refuses or revokes it punches without a photo. Basis and term to confirm with the lawyer.

## Entities

### FaceConsent

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| employee_id | `Uuid` | one consent not revoked per employee |
| given_on | `NaiveDate` | the date of the term the employee signed (the paper stays with the company) |
| recorded_by | `Uuid` | the user |
| revoked_on | `Option<NaiveDate>` | set by `revoke`, with `revoked_by`; deletes the reference photo at once |
| created_at | `DateTime<Utc>` | set in `new` |

### ReferencePhoto

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| employee_id | `Uuid` | one per employee; a new one replaces and deletes the old |
| file_id | `Uuid` | its object in the shared storage, key `staff/<company_id>/<file_id>` (see Keys in `crates/shared_kernel/docs/file-storage.md`) |
| taken_by | `Uuid` | the manager, in person, after the consent (a photo taken by the employee alone would defeat the check) |
| taken_at | `DateTime<Utc>` | |

- Needs a consent not revoked (`DomainError::Rule` with code `consent_missing`, "Registre o consentimento do funcionário antes da foto.").
- Deleted when the termination takes effect (the day after `terminated_on`), when the consent is revoked, and when the partner or the company is purged.

### The check on a punch

`TimePunch` gains `face_check` (`FaceCheckStatus`), `face_checked_at`, `face_check_cause` (`no_match`, `liveness`, or `unavailable`), `face_photo_id` (while a photo waits for its review), and, after a review, `reviewed_by` and `reviewed_at`.

- `FaceCheckStatus`: `Matched` ("Conferido"), `PendingReview` ("Conferência pendente"), `Confirmed` ("É o funcionário"), `Rejected` ("Não é o funcionário"), `Unreviewed` ("Não revisada"), or `NoPhoto` ("Sem foto": no consent or no reference photo). Stored as `matched` / `pending_review` / `confirmed` / `rejected` / `unreviewed` / `no_photo`.

## How a punch is checked

1. For an employee with a consent and a reference photo, the punch screen takes a live photo with the phone's front camera and sends it with the punch (`POST /time-punches`), reduced on the phone as every photo is (see Users' files in `crates/shared_kernel/docs/file-storage.md`).
2. The punch is always saved, at the server's time, whatever the check says.
3. In the same request, the `FaceVerification` gateway compares the photo with the reference photo, with a liveness check (a photo of a photo fails), within 10 seconds.
4. **Match:** `Matched`. The photo is never written to storage; only the result, date, and time stay.
5. **No match, a liveness failure, or the service down or slow:** `PendingReview`, with its cause. The photo is written to storage (`staff/<company_id>/<file_id>`, the id kept on the punch) for the review. The punch is never lost because of the check.
6. **Review:** a member with `face_check:update` sees the photo beside the reference photo and marks `Confirmed` or `Rejected`. The photo is deleted; the punch keeps who reviewed and when. A rejected punch stays a punch: the manager disregards it with a reason when it shouldn't count (`docs/time-clock.md`).
7. **Never reviewed:** after 30 days, or when its month is closed, whichever comes first, the photo is deleted and the punch becomes `Unreviewed`.

- Managers with `face_check:read` see how many checks are pending (a counter on their screen); no message is sent.
- An employee without consent or reference photo punches as in the first slice, `NoPhoto`.

## Photos are kept to the minimum

- The shared rules for users' files hold (`crates/shared_kernel/docs/file-storage.md`), with three exceptions, because these photos are biometric data. They never go to the company's data export. They are served with `Cache-Control: no-store`, not cached. The company purge deletes them like any file (`delete_prefix("staff/<company_id>/")`).
- A photo never goes into an audit record, an event, or a log. A photo is read only through the API, by a member with `face_check:read`.
- Deleting a photo from storage happens after the database change commits. A deletion that fails is retried by the daily job, which also deletes any photo whose record says it should be gone.
- The provider is a data processor. Under contract it keeps no copy, preferably with the data kept in Brazil (otherwise an international transfer, LGPD art. 33). General-purpose AI assistants don't do face recognition: it is a dedicated face-verification service or model.
- The frontend's `Permissions-Policy` must allow `camera=(self)` for the punch and the reference photo screens.

## Gateway

| Gateway | Service | Configuration |
|---|---|---|
| `FaceVerification` | `compare(reference, probe)` → `{ matched: bool, live: bool }`; a timeout or error is `UseCaseError::Gateway`, which the punch turns into `PendingReview` with cause `unavailable` | the provider is in Pending; its settings are environment variables read by `app` |

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| consent register / revoke | owner or `face_check:update` | see FaceConsent |
| reference photo register | owner or `face_check:update` | see ReferencePhoto |
| reference photo get | owner or `face_check:read` | the image, through the API |
| review | owner or `face_check:update` | `ReviewFaceCheckUseCase`: a `PendingReview` punch to `Confirmed` or `Rejected`; deletes its photo |
| pending photo get | owner or `face_check:read` | the image of a `PendingReview` punch |

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `consent_missing` | 422 | Registre o consentimento do funcionário antes da foto. | a reference photo without a consent not revoked |
| `face_check_not_pending` | 422 | Esta conferência já foi revisada. | `review` of a punch not `PendingReview` |

## Audit

`staff.face_consent.register` and `.revoke`, `staff.reference_photo.register` and `.remove`, and `staff.time_punch.review`, never with an image, only ids, dates, and results. The job's deletions record one `ActionPerformed` per run, with counts.

## Tables

| Table | Description |
|---|---|
| `staff.face_consents` | consents; a partial unique index on `employee_id` among those not revoked |
| `staff.reference_photos` | one per employee (unique `employee_id`); the image is in storage, never in the database |
| `staff.time_punches` | gains the check's columns (nullable, so the first slice's punches stay as they are) |
