# Invoice import (importar notas por XML ou PDF)

**Status:** ready (business questions answered 2026-11-05; wording and ADR 0018 alignment 2026-11-06; non-blocking questions in "Open questions") · **Backlog:** to be numbered by the Maestro · **Modules:** `fiscal` (received notes, reuses the existing "keep a note issued elsewhere"), `finance` (links to purchases, input purchases, freights, sales; titles), `party` (partner lookup by CNPJ/CPF), `shared_kernel` (file storage), `data_export`, `audit`; the assistant ([mcp-assistant](mcp-assistant.md)) · **Company kinds:** `Farm`, `GrainMerchant` (AC-32)

Technical decisions: [ADR 0018](../../adr/0018-invoice-import.md). Rules reused: [fiscal, Invoices](../../../backend/crates/fiscal/docs/invoices.md) ("Keeping a note issued elsewhere", `POST /invoices`, `invoice:create`, a repeated `access_key` conflicts), [fiscal, Issuing](../../../backend/crates/fiscal/docs/issuing.md), [fiscal, Integration](../../../backend/crates/fiscal/docs/integration.md), [file-storage](file-storage.md), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [company-data-export](company-data-export.md), [mcp-assistant](mcp-assistant.md) (NF-e issuing through the preview; attachments and XML wait for an upload link, Q-C).

## Problem

- User request (2026-11-05): "quero que seja possível eu importar as notas por XML ou PDF."
- **What exists today [fact]:** the system issues its own NF-e and can already **keep one received/issued-elsewhere note** (`Received` direction): one note per upload, XML (up to 1 MB), PDF (up to 5 MB) or both, fields read from the XML (typed by hand when only a PDF), optionally linked to a purchase, sale, freight or input purchase; a repeated access key is refused. Files sit in `fiscal.invoice_files` (database).
- **What is missing:** nothing reads many notes at once, creates the partner when the CNPJ is unknown, proposes the purchase/payable the note represents, or reads a PDF. Each note is entered one by one and linked by hand.
- The word "import" can mean three things (keep the note, create the purchase, create the payable); AC-24 settles it: only the note.

## Goals

- Send one or many NF-e XML files and have them kept with their data read automatically.
- Know which supplier/producer the note is from, and link it to the operation it represents, without retyping.
- Keep the PDF (DANFE) when there is no XML, with the data confirmed by the member.
- Nothing is created in stock or finance without a member's confirmation (default).

## User stories

- As a financial clerk, I want to drop the XML of a supplier's note and see it kept with number, issuer, date and total, so that I do not type them.
- As a clerk, I want to drop 40 XMLs (or a .zip) from the accountant at once, so that the month is loaded in minutes.
- As an owner, I want the system to say that a note was already imported, so that nothing is counted twice.
- As a clerk, I want an unknown supplier's CNPJ to offer creating the partner with the XML's data, so that I do not leave the screen.
- As a clerk, I want to link the note to a purchase, input purchase, freight or contract, or create the payable from it after reviewing, so that the payable matches the note.
- As an owner, I want the assistant to import notes for me with a preview, so that I do it by talking.

## Acceptance criteria

- **AC-1.** Given a member who may create invoices (`invoice:create`, or the owner), then the "Importar notas" screen takes NF-e (model 55) XML files; each is read, and the result per file is one of: imported, already imported, refused with the reason. One file's failure never stops the others.
- **AC-2.** Given a valid XML, then the note is kept as the existing received/issued-elsewhere note, with access key, number, series, issuer and recipient (name, CNPJ/CPF), issue date, total, and the original XML stored; the fields come from the XML and are not editable (the existing rule `invoice_read_from_xml`).
- **AC-3.** Given an XML whose recipient and issuer are both other than the active company's document, then the file is refused ("Esta nota não é desta empresa.") with no option to keep it. A note counts as this company's when the company is its recipient or its issuer (AC-23); another company's data is never kept here.
- **AC-4.** Given the same access key on a live note of the company, then the file answers "Já importada" with a link to the existing note and creates nothing; the same file twice in one batch counts once. Given the key only on a removed note, then the file shows "Esta nota foi removida." and the note is restored only if the member confirms on that file; there is one record per key over time (AC-36; ADR 0018 Decision 3, Amendment 2 M3). A note the system issued: AC-37.
- **AC-5.** Given the XML's limits and safety, then the existing checks apply (size 1 MB, nesting 64, no document type declaration); a file that is not an NF-e XML is refused without being kept as a note. A CT-e or another model is refused with "Importe aqui só NF-e (modelo 55). CT-e continua pela tela da nota." and a homologation note with "Esta nota é de homologação e não tem valor fiscal." (ADR 0018 Decision 2).
- **AC-6.** Given the XML's issuer document matches a partner of the company, then the note shows that partner; given none, then the review offers "Cadastrar parceiro" pre-filled with the XML's name, document and address, created only after the member confirms (a CPF or CNPJ is validated; nothing is created from a refused or unconfirmed file). Naming: AC-28.
- **AC-7.** Given an imported note, then the member may link it to one purchase, input purchase, freight or sale (the existing link), suggested by the system when exactly one open operation of the same partner and same total exists; the suggestion is never applied without confirmation (AC-27).
- **AC-8.** Given an imported incoming note, then, by default, **nothing else is created**: no stock movement, no contract, no payable. The note shows "Sem operação" until linked, and a list filter shows these (AC-24). The one exception, on the member's confirmation, is AC-25.
- **AC-9.** Given a PDF (DANFE) alone, then the system tries to read the 44-digit access key from it; with a key, the note is kept with the PDF and the data typed or confirmed by the member (the existing PDF-only path), and marked "Sem XML"; with no key found, the PDF is kept as an attachment and the member types the fields. The system **never** presents data guessed from a PDF as read from the XML (AC-26).
- **AC-10.** Given a PDF limit, then it is accepted up to 5 MB (existing) and an image-only/scanned PDF is accepted as an attachment; no OCR in this slice.
- **AC-11.** Given the XML, then the import records whether it carries a protocol of authorization (`protNFe`, status 100) and shows "Protocolo informado no arquivo (não consultado na SEFAZ)" or "Sem protocolo no arquivo", never "autorizada" (ADR 0018 Amendment 1 M1). The signature is verified: AC-29 and AC-35. A live SEFAZ status query is not done in this feature.
- **AC-12.** Given a bulk import, then up to 100 files per batch (and a .zip of the same, up to 50 MB uncompressed, with nesting and file-count limits against zip bombs), each processed independently with a final summary (imported, already imported, refused) the member can download; files are processed as a batch job and the screen shows progress (AC-30).
- **AC-13.** Given a member without `invoice:create`, then the screen is not offered and the routes answer 403; another company's notes never appear; without a session 401. Notes imported are readable to `invoice:read` only.
- **AC-14.** Given an imported note, then the audit records who imported, when, the access key, the files' SHA-256 and the result, never the file content; an import by the assistant adds the "via assistente" mark (mcp-assistant AC-40).
- **AC-15.** Given the assistant, then it may import notes only through a preview and a confirmation, and only with an upload link (files do not pass through the chat; mcp-assistant Q-C); the preview lists, per file, the note's number, issuer, total and result ("nova", "já importada", "recusada"), and one confirmation covers the batch up to the assistant's batch limits. It reads the imported notes' data (no file content) (AC-31).
- **AC-16.** Given the company's export, then the imported files are in the .zip as the existing received-note files; given the company purge, they are deleted with it. Removing an imported note hides and unlinks it and **keeps its files until the retention period ends** (AC-22, AC-36); the audit keeps who removed it. Nothing of a received note is purged by hand before that period (user decision 1a).
- **AC-17.** Given an incoming note of services or inputs (not grain), then it is kept the same way; only linking differs: input purchases and freights exist as operations to link; other expense notes stay "Sem operação" until a later spec.
- **AC-18.** Given the import, then amounts and dates already in the books never change: importing or linking a note changes no title, stock, or account balance (except the title the member confirms through AC-25).
- **AC-19.** (answered by the user, 2026-11-05, with [document-attachments](document-attachments.md) AC-46) **One record per access key:** given a Nota fiscal attached to an account whose access key already exists among the imported notes, then the attachment **links to the existing imported note**, and importing a note whose key is already attached as a Nota fiscal creates the fiscal note, to which the attachment then points (user decision 2a, AC-33): one record per key. The duplicity warning stays only for cases not identifiable by key (same file hash, same transaction ID).
- **AC-20.** (answered, document-attachments AC-47) An imported note linked to an account counts for that account's derived "Sem nota fiscal" (derived from all sources: NF-e issued by the system, an imported note linked to the account, or an attached Nota fiscal). Nothing is stored for it.
- **AC-21.** (answered, document-attachments AC-48) Imported notes and documents on accounts of the **payroll category** (guides, payslips) follow the "Folha" permission of [payroll](payroll.md): without it they are hidden from the account screen, filters, counts, the export of non-owners and the assistant's metadata; the owner always sees them.
- **AC-22.** (answered, document-attachments AC-43) **Retention is 5 years** from the note's issue date (from the upload date when undated), changeable by the team in one place (not on a screen; ADR 0018 Amendment 2 L8) and flagged for the accountant's confirmation (U-1); removal hides and unlinks the note, and the physical purge runs after the period; the company export and purge follow the storage rules. A note always has an issue date, so the upload-date clause does not apply to it. Texts: AC-36.

## Out of scope

- OCR or AI reading of a PDF to fill the fields (a later phase, AC-26).
- Fetching the XML from SEFAZ by access key (needs the company's certificate and the "download de NF-e" web service; a later slice).
- Manifestation of the recipient (ciência/confirmação da operação).
- Creating sales from the company's own notes issued elsewhere (they are kept as notes, AC-23), and importing CT-e/NFS-e (they stay on the existing attach).
- Creating contracts, tickets, stock entries or tax withholdings from a note.
- Replacing the PDF of a note already kept (U-3).
- Tax rules/accounting classification of the note's items.

## Open questions

Q-1..Q-9 were **answered by the user on 2026-11-05** and are in AC-23 to AC-33 below; the earlier answers are AC-19 to AC-22; decisions 1a, 2a, 3a on ADR 0018 are in AC-16, AC-33 and AC-25. **For the user, none blocks a slice (proposals, not decisions):**

- **U-1. Retention counting, with the accountant.** (a) 5 years from the issue date, as AC-22 reads today; (b) 5 years from 1 January of the following year (CTN art. 173, I, as ADR 0018 L8 cites it), up to a year longer. Purge cannot be undone and keeping longer costs little, so **recommended: (b) until the accountant answers**, before the retention job first runs.
- **U-2. A note removed after its period ended.** (a) As decision 1a implies: purged by the next daily job, with the warning of AC-36; (b) a grace period after removal, which changes ADR 0018. Importing old history makes this reachable; bringing the note back then needs the member's copy of the file. **Recommended: (a).**
- **U-3. Replacing or adding a PDF on a note already kept (same key).** (a) No path in this feature, as AC-38 says; (b) a later "Trocar PDF" action that keeps the old file. The XML is the note's evidence, and (b) is new scope. **Recommended: (a), revisit if members ask.**

**For the Architect (technical, not blocking):** imported files stay in the database (`invoice_files`) or move to the shared bucket (recommended: the bucket); one NF-e XML parser and one record per access key shared with [document-attachments](document-attachments.md); a **documentation gap**: the "migration's naming rules" for partners (AC-28) are not written in any document of the repository, see AC-28.

## Answered questions (user, 2026-11-05)

- **AC-23 (Q-1a, which notes).** Both kinds are kept: notes **received** by the company and the company's **own notes issued elsewhere** (another system, the SEFAZ portal). A note of neither (issuer and recipient are both other companies) is refused with no option to keep it, as AC-3 says. Rejected: only incoming; any note of any company.
- **AC-24 (Q-2a, what it creates).** An import creates **only the note record**, linked later (AC-7, AC-8). Nothing in stock, contracts or finance is created by the import itself.
- **AC-25 (Q-2a note, "Criar conta a pagar a partir das duplicatas").** Given an imported note whose XML has duplicatas (installments with due date and amount), then the note shows the action **"Criar conta a pagar a partir das duplicatas"**, or **"Criar conta a receber a partir das duplicatas"** when the company is the note's issuer. It opens a **preview** (partner, one line per installment with due date and amount, the total, the category to pick, and a warning when the total differs from the note's) and creates **nothing until the member confirms**; it is never automatic and never part of the import. It needs the owner, or both `title:create` and `invoice:read` (user decision 3a, rejected: also requiring `invoice:create`); on confirmation it creates one payable with those installments linked to the note, once (a second confirmation for the same note answers with the existing payable, not a duplicate); for an issued-elsewhere note (the company is the issuer) it creates a receivable instead. A note without duplicatas does not show the action. The assistant may do the same with its preview and confirmation (AC-31). Amends AC-8 and AC-18 for this one action.
- **AC-26 (Q-3a, PDF).** A PDF is kept, the 44-digit access key is read from it, and the member **checks or types the data**. OCR or AI extraction comes later (phase 2 of document-attachments). Confirms AC-9.
- **AC-27 (Q-4a, linking).** Manual link, with a **suggestion only when exactly one operation or account matches partner and amount**; never applied without confirmation. Confirms AC-7.
- **AC-28 (Q-5a, unknown CNPJ/CPF).** The review offers a **pre-filled partner** that the member confirms (nothing is created unconfirmed, AC-6), **following the same naming rules as the migration**: the name in **mixed case with accents** (never all capitals, even if the XML sends capitals), and **each CNPJ is its own partner** (a branch is a different partner from its head office; a partner is unique by document within the company, `partner_document_in_use`). Sources found in the repository: [party, Partner](../../../backend/crates/party/docs/partners.md) (name, `normalized_name` for search, `document` unique within the company) and the CNPJ lookup rules of [contract-and-partner-improvements](contract-and-partner-improvements.md#2-partner-lookup-by-cnpj) (AC-8/AC-9: suggests only, nothing saved by the lookup). **Gap:** no repository document spells out the migration's case rule ("mixed case with accents"); it is quoted from the user's decision of 2026-11-05 and the Architect/Database Architect should write the exact rule (how capitals, "LTDA", "S/A", prepositions are handled) once, to be shared by this import and the CNPJ lookup.
- **AC-29 (Q-6b, signature).** The import **verifies the XML's digital signature** (XML-DSig of the NF-e: integrity of the signed block and the signature's validity), needing **no SEFAZ call and no company certificate**. A file whose signature does not verify (tampered, signature missing, or a certificate that cannot be accepted) is **not kept silently**: it is imported only if the member confirms on that file, and is then marked "Assinatura não verificada"; the text per case is AC-35. The protocol found in the XML is shown as in AC-11. The **SEFAZ lookup by access key comes later**, when the certificate is configured. Replaces AC-11. Rejected: showing the protocol only.
- **AC-30 (Q-7a, bulk).** Several XMLs or a .zip, up to 100 files per batch (AC-12).
- **AC-31 (Q-8a, assistant).** The assistant may import notes **with a preview and a confirmation**, through an upload link (files do not pass through the chat); it reads the notes' data, never the file contents (AC-15).
- **AC-32 (Q-9a, company kinds).** Farm and grain merchant.
- **AC-33 (same record, user decision 2a).** Importing a note whose access key exists only as an **attachment of type Nota fiscal** on an account **creates the fiscal note, and the attachment points to it**: one record, as AC-19 and [document-attachments](document-attachments.md) AC-46 say. Rejected: create nothing and only report the attachment. Texts: before the confirmation, "Já é anexo da conta {descrição}"; after it, "Importada; já era anexo da conta {descrição}", each with a link to the account. With more than one account the text says "de {n} contas" and lists them. A member who may not see the account(s) reads "Já é anexo de uma conta" and "Importada; já era anexo de uma conta", with no description, count or link (ADR 0018 Amendment 1 M3). An XML whose content differs from the attachment's is refused as in AC-38.
- **AC-34.** (user rule, 2026-11-05) **Importing a note, or linking it to a purchase, a freight, an input purchase, a sale or an account, never moves stock** (no entry, exit or adjustment, and no change to stock balances). Stock changes only through its own flows: receiving (ticket), pickup (withdrawal) and transfer. So an old note imported as history never creates a grain entry, not even twice, and linking it to a purchase later changes nothing in stock. The "Criar conta a pagar a partir das duplicatas" action (AC-25) creates a payable only, never a stock movement. A stock test covers it: import, link, unlink and re-import leave `inventory` untouched.
- **AC-35 (signature, one text per case).** Given a file on the confirm path of AC-29, then the row says what was found, **without suggesting fraud where nothing shows it and without suggesting safety where it is not known** (a self-signed certificate also falls under "não reconhecemos"). The behaviour is the same in every case: the confirmation per file, the help "Só importe se você conhece quem enviou o arquivo.", and the mark "Assinatura não verificada". [PO wording, 2026-11-06]

  | Verdict | Text in the row |
  |---|---|
  | `digest_mismatch`, `bad_signature`, `reference_mismatch`, `malformed` | "A assinatura digital desta nota não confere. O arquivo pode ter sido alterado depois de assinado." |
  | `signer_not_issuer` | "Esta nota foi assinada por um certificado que não é do emitente." |
  | `certificate_not_valid_at_issue` | "O certificado que assinou esta nota não era válido na data de emissão." |
  | `absent` | "Este XML não tem assinatura digital." |
  | `untrusted_chain`, `valid_unchained` | "Não reconhecemos o certificado que assinou esta nota." |
  | `unsupported_algorithm` | "Esta nota usa um tipo de assinatura que o sistema não consegue conferir." |
  | any other code | "Não foi possível verificar a assinatura digital desta nota." |

- **AC-36 (removal and retention, user decision 1a).** [PO wording, 2026-11-06] Given a received note, then "Remover" asks "Remover a nota {número}?" with "Cancelar" and "Remover", and the text follows the note's retention end ({data}, AC-22):
  - **Period still running:** "Ela sai da lista e fica sem vínculo. Os arquivos ficam guardados até {data}. Até lá, importar ou anexar a nota de novo a traz de volta com os arquivos que já tinha, sem vínculo."
  - **Period already over** (an old note): "Ela sai da lista e fica sem vínculo. O prazo de guarda desta nota terminou em {data}: os arquivos serão apagados em definitivo em até um dia. Esta ação não pode ser desfeita."

  Given a removed note restored, then its link does not come back; the member links it again. Given a purge by the owner within the period, then the answer is `invoice_retained`: "Esta nota fica guardada até {data} (prazo de guarda). Ela já está removida das telas." The words "prazo legal" are not used while the accountant has not confirmed the period (U-1).
- **AC-37 (a note the system issued).** [PO wording, 2026-11-06] Given an XML whose key belongs to a note the system issued, then the row shows the badge "Já cadastrada" (not "Já importada": it was never imported), the text "Esta nota foi emitida pelo sistema." and "Ver a nota"; nothing is created.
- **AC-38 (replacing a file).** [PO wording, 2026-11-06; applies to the hand attach and the note screens too] "Remova a nota e anexe de novo" is **no longer an instruction anywhere**, because attaching a removed key restores the note with its old files (ADR 0018 Amendment 2 M3). What a member can do:
  - **The note is the wrong one (another key):** remove it and attach or import the right one.
  - **A verified XML for a note with only a PDF or an unverified signature:** "Importar notas", which offers "Usar este XML na nota" (Amendment 1 M8).
  - **A different XML for the same key:** refused, "Conteúdo diferente da nota já cadastrada."; the new file is not kept.
  - **A wrong or missing PDF on the same key:** no path in this feature (U-3).

  Texts: the note screen, "Para mudar o vínculo ou os dados digitados, use Editar. Os arquivos não mudam. Para incluir ou confirmar o XML, use Importar notas. Se é a nota errada, remova-a e anexe a certa."; the edit form, "Os arquivos não mudam. Para incluir ou confirmar o XML, use Importar notas. Se é a nota errada, remova-a e anexe a certa."; `invoice_read_from_xml`, "Os dados desta nota vieram do XML e não mudam. Se é a nota errada, remova-a e anexe a certa." The "Importar notas" sentence appears only to a member who may import (AC-13).
  **A hand attach of a removed key** (ADR 0018 Amendment 3, proposed) restores the note. The answer says what happened, with one line per case below the first sentence; while any line reports something not used, the notice stays until the member closes it:
  - Always: "A nota {número} estava removida e voltou para a lista." Only when no file was added, it ends "…voltou para a lista com os arquivos que já tinha."
  - A file added: "O PDF enviado foi adicionado à nota." · "O XML enviado foi adicionado à nota, e os dados agora vêm dele."
  - An XML with the same content: "O XML enviado tem o mesmo conteúdo do que a nota já tinha."
  - A PDF not used, since the note has one: "O PDF enviado não foi usado: a nota continua com o PDF que já tinha."
  - Typed fields not used: on a note without XML, "Os dados digitados não foram usados. Para mudá-los, use Editar."; on a note with XML, "Os dados digitados não foram usados: os dados desta nota vêm do XML."
  - No link chosen in the form: "Ela voltou sem vínculo." (true whether or not the note ever had one)
  - A different XML, which restores nothing: "Conteúdo diferente da nota removida com esta chave. A nota não foi restaurada."
  - A signature that does not verify: the text of AC-35, the confirmation of AC-29, and the help "Só anexe se você conhece quem enviou o arquivo."
- **AC-39 (access key wording).** [PO wording, 2026-11-06] The key has 44 characters and may hold letters (ADR 0018 Amendment 2 M9). Texts: "A chave de acesso tem 44 caracteres." and "Chave de acesso inválida. Confira os caracteres." (the same as the attachments design). "44 números" is no longer used.
- **AC-40 (leaving a batch open or taking files out).** [PO wording, 2026-11-06; routes per ADR 0018 Amendment 3, proposed] Only the batch's creator acts on it (the owner included: another member's batch is not found, and it expires in 24 hours).
  - **Discard a batch:** asks "Descartar este lote?" with "O arquivo enviado é apagado e nada é importado." or "Os {n} arquivos enviados são apagados e nada é importado.", and "Voltar", "Descartar lote". It answers "Lote descartado."; reopening it shows "Este lote foi descartado. Nada foi importado." While it is being imported: "A importação deste lote já está em andamento." A discarded batch stops counting toward the limits.
  - **The limit of open batches:** given the member has open batches of their own, "Abra ou descarte um dos lotes em aberto."; given none (the company's limit), "Os lotes abertos por outras pessoas expiram em até 24 horas. Tente de novo mais tarde."
  - **Take a file out ("Tirar do lote"):** the file leaves the list, the counts, the 100-file limit and the summary, and can be sent again. Without confirmation: "{arquivo} saiu do lote." The audit keeps the action (AC-14). Differs from "Não importar", which keeps the file in the summary as "Não importada".
  - **It asks first when more than a re-send is lost:** a .zip, "Tirar {arquivo} do lote?" with "O arquivo que veio dele também sai." or "Os {n} arquivos que vieram dele também saem." (still being opened: "Nada dele será importado."); a PDF with saved data, "Tirar {arquivo} do lote?" with "Os dados digitados neste PDF também saem."; buttons "Voltar", "Tirar do lote".
  - **An XML with a PDF paired to it:** the status adds "{pdf} volta a pedir os dados." and the PDF row shows it.
  - **A PDF left out at the confirmation:** `pdf_not_attached`, "Este PDF não foi adicionado: o XML dele não foi importado, ou a nota já tem um PDF."; `pdf_fields_missing`, "Este PDF não foi importado porque faltaram os dados."

## For the team

- Software Architect: the import route (a batch job with per-file results), reuse of the attach usecase, the zip limits, the access-key scan of a PDF, the files' storage, the suggestion query, and the assistant's upload link.
- Product Designer: the import screen, per-file result list, the partner creation and linking review, the "Sem operação" mark and filter.
- QA: isolation by company, duplicates (same batch and past), malformed or hostile XML/zip, partial failures, permissions, audit, export/purge, assistant preview.
