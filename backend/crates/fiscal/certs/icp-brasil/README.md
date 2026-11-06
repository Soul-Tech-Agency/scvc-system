# ICP-Brasil root certificates

The SEFAZ client (`infra/gateways/sefaz_client.rs`) trusts only the certificates in this folder: no system or webpki root is ever used. Every `*.pem` file here is embedded in the binary at build time (`build.rs`) and loaded when `app` builds `FiscalCrateGateway`, which refuses to start without at least one.

## What goes here

- The ICP-Brasil roots in force (Autoridade Certificadora Raiz Brasileira v5, v10, v11, and any newer one), one PEM file each, named after the root (`ac-raiz-brasileira-v5.pem`).
- Only self-signed ICP-Brasil roots. These files are also the NF-e signature roots (`fiscal::signature_anchors`), and `TrustAnchors` refuses a root that is not self-signed, so an intermediate SSL authority can no longer go here. If a SEFAZ server ever omits its chain, that needs an Architect decision and a separate TLS-only folder.
- The test `the_tls_roots_are_exactly_the_pinned_icp_brasil_roots` (`fiscal`, `icp_brasil_signature.rs`) pins this folder to the SHA-256 fingerprints in the table below. Adding or removing a file means updating that list in the same change.

## Intermediates for NF-e signatures (`acs/`)

The sub-folder `acs/` holds the ICP-Brasil intermediate authorities the NF-e signature verifier (`shared_kernel::nfe`, ADR 0018) builds paths through, with its own provenance in `acs/README.md`. `build.rs` reads only this folder's `*.pem`, never `acs/`, so those files never become TLS anchors for the SEFAZ client. The roots not in this folder (Raiz v1–v4, v6, v7) live in `../icp-brasil-signature/`, signature only (ADR 0018 Erratum 2).

## How to update

1. Download the official bundle from ITI (Instituto Nacional de Tecnologia da Informação): "Repositório > Certificados das ACs da ICP-Brasil (arquivo único compactado)", on gov.br/iti.
2. Convert each certificate you need to PEM, if it is in DER: `openssl x509 -inform der -in ICP-Brasilv5.crt -out ac-raiz-brasileira-v5.pem`.
3. Check each file's SHA-256 fingerprint against the one ITI publishes: `openssl x509 -in ac-raiz-brasileira-v5.pem -noout -fingerprint -sha256`. A file whose fingerprint does not match is never committed.
4. Remove a root once it has expired or ITI revokes it.
5. Run `cargo test -p fiscal`: the test `every_bundled_file_is_a_pem_certificate` refuses a file that is not a PEM certificate.

Never add a certificate from outside the ICP-Brasil tree, and never disable the server verification: a man in the middle could then read the notes and fake SEFAZ's answers.

## Provenance of the bundled files

Downloaded on 2026-10-27 from the official ITI repository, listed at <https://www.gov.br/iti/pt-br/assuntos/repositorio/repositorio-ac-raiz>:

- <https://acraiz.icpbrasil.gov.br/credenciadas/RAIZ/ICP-Brasilv5.crt> (and `v10`, `v11`, `v12`, `v13` in the same folder). They are already PEM; only the file name changed.
- The ZIPs from <https://www.gov.br/iti/pt-br/assuntos/repositorio/certificados-das-acs-da-icp-brasil-arquivo-unico-compactado>: `.../CertificadosAC-ICP-Brasil/ACcompactado.zip` and `ACcompactadox.zip`, with the hash files `hashsha512.txt` and `hashsha512x.txt` ITI publishes beside them. Both ZIPs matched their SHA-512 (`sha512sum -c`). The five files here are byte-identical to the ones inside the ZIPs (`v13` only in `ACcompactadox.zip`).

**What ITI publishes, and what this check is worth.** ITI publishes only the SHA-512 of the ZIPs, not a SHA-256 of each certificate, and the hash files sit on the same host as the downloads (`acraiz.icpbrasil.gov.br`), so the hash alone does not prove authenticity. The host's TLS certificate is issued by Let's Encrypt and the server does not send its intermediate, so the system trust store cannot verify it. It was verified by hand: the intermediate `YE1` and `Root YE` (cross-signed by ISRG Root X2, which is in the system store) were fetched from the AIA URLs, and their SHA-256 fingerprints matched the files Let's Encrypt publishes at <https://letsencrypt.org/certs/gen-y/> (`int-ye1.pem`, `root-ye-by-x2.pem`); the downloads then ran with `curl --cacert` on that chain. The SHA-256 below were computed here (`openssl x509 -noout -fingerprint -sha256`); compare them with an independent download before trusting a new copy. Each file is self-signed (subject equals issuer).

| File | SHA-256 |
|---|---|
| `ac-raiz-brasileira-v5.pem` | `CA:A5:3F:C6:09:1C:69:51:88:7C:97:6E:37:8F:6E:F8:9A:A6:37:7C:55:D9:7B:64:75:42:2B:71:ED:7E:9B:17` |
| `ac-raiz-brasileira-v10.pem` | `6E:0B:FF:06:9A:26:99:4C:15:DE:2C:48:88:CC:54:AF:84:88:2E:54:95:B7:FB:F6:6B:E9:CC:FF:EC:74:89:F6` |
| `ac-raiz-brasileira-v11.pem` | `14:06:71:00:58:18:0F:A4:08:1A:AB:3F:24:6F:17:02:42:9C:55:2A:11:FA:31:43:B8:4C:88:CB:3A:B8:E5:E7` |
| `ac-raiz-brasileira-v12.pem` | `D8:47:8E:37:CE:19:C6:90:CF:65:73:81:E6:8F:E6:00:E4:E1:A0:42:53:68:30:F0:68:47:E0:3E:55:4C:4B:01` |
| `ac-raiz-brasileira-v13.pem` | `2B:07:D0:BC:02:C4:A6:E0:47:8E:D2:2D:0D:99:E8:F9:7E:18:27:B2:69:09:76:96:A7:FE:B6:AA:D3:0C:3A:C8` |

`v10` is the SSL root, `v11` the code-signing root, as ITI labels them; `v12` and `v13` carry no label on the ITI page. Whether the SEFAZ chains end in these roots, or an SSL intermediate must be added too, is only confirmed against SEFAZ in homologation.
