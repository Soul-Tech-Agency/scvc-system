# Sicredi OFX samples (user, 2026-12-15)

Account number masked by the user. Format notes from the user:
- OFX 1.02 SGML header, CHARSET 1252 (not UTF-8), but tags are closed.
- Dates carry the offset as "[-3:GMT]"; LEDGERBAL/DTASOF has no offset.
- BALAMT comes without decimals ("395"); TRNAMT has 2 decimals with a minus sign for debits.
- FITID equals REFNUM; FITID is the dedupe key.
- MEMO has trailing spaces and a trailing hyphen; trim before matching.
- This sample has a single debit (bank fee). A fuller month (PIX/TED/boleto credits and debits) and the CSV will follow.
- ACCTID is all zeros (masked): the account-digit match test (AC-2) needs a real-shaped number; use a synthetic one in tests.
