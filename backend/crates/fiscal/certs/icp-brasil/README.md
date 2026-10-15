# ICP-Brasil root certificates

The SEFAZ client (`infra/gateways/sefaz_client.rs`) trusts only the certificates in this folder: no system or webpki root is ever used. Every `*.pem` file here is embedded in the binary at build time (`build.rs`) and loaded when `app` builds `FiscalCrateGateway`, which refuses to start without at least one.

## What goes here

- The ICP-Brasil roots in force (Autoridade Certificadora Raiz Brasileira v5, v10, v11, and any newer one), one PEM file each, named after the root (`ac-raiz-brasileira-v5.pem`).
- The intermediate SSL authorities that issue the SEFAZ servers' certificates, when a SEFAZ server does not send its full chain. Each is trusted as an anchor, so add only authorities of the ICP-Brasil tree.

## How to update

1. Download the official bundle from ITI (Instituto Nacional de Tecnologia da Informação): "Repositório > Certificados das ACs da ICP-Brasil (arquivo único compactado)", on gov.br/iti.
2. Convert each certificate you need to PEM, if it is in DER: `openssl x509 -inform der -in ICP-Brasilv5.crt -out ac-raiz-brasileira-v5.pem`.
3. Check each file's SHA-256 fingerprint against the one ITI publishes: `openssl x509 -in ac-raiz-brasileira-v5.pem -noout -fingerprint -sha256`. A file whose fingerprint does not match is never committed.
4. Remove a root once it has expired or ITI revokes it.
5. Run `cargo test -p fiscal`: the test `every_bundled_file_is_a_pem_certificate` refuses a file that is not a PEM certificate.

Never add a certificate from outside the ICP-Brasil tree, and never disable the server verification: a man in the middle could then read the notes and fake SEFAZ's answers.
