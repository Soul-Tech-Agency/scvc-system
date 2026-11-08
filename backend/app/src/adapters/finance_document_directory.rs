use async_trait::async_trait;
use shared_kernel::UseCaseError;
use shared_kernel::nfe::AccessKey;
use sqlx::PgPool;
use uuid::Uuid;

/// `fiscal::DocumentDirectory` over the finance nota fiscal attachments (ADR 0016
/// Amendment 4): what finance holds for a key that fiscal has no note for yet.
pub struct FinanceDocumentDirectory {
    pool: PgPool,
}

impl FinanceDocumentDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl fiscal::DocumentDirectory for FinanceDocumentDirectory {
    async fn by_access_key(
        &self,
        company_id: Uuid,
        keys: &[AccessKey],
    ) -> Result<Vec<fiscal::AttachedDocument>, UseCaseError> {
        let mut documents = Vec::new();
        for key in keys {
            if let Some(found) =
                finance::find_document_by_access_key(&self.pool, company_id, key.as_str()).await?
            {
                documents.push(fiscal::AttachedDocument {
                    access_key: key.clone(),
                    // TODO: the titles a document is linked to need a finance query (ADR 0018 AC-33
                    // "Já anexada"); until it exists the import shows the attachment without them.
                    titles: Vec::new(),
                    xml_sha256: found.xml_sha256,
                    signed_digest: found
                        .content_digest
                        .map(|digest| digest.as_str().to_string()),
                });
            }
        }
        Ok(documents)
    }
}

#[cfg(test)]
mod tests {
    use fiscal::DocumentDirectory;
    use shared_kernel::nfe::check_digit;

    use super::*;

    const DIGEST: &str = "sha1:AQEBAQEBAQEBAQEBAQEBAQEBAQE=";

    fn key(number: u32) -> AccessKey {
        let body = format!("41261045723174000110550010{number:08}1{number:08}");
        let digit = check_digit(body.as_bytes());
        AccessKey::new(&format!("{body}{digit}")).unwrap()
    }

    async fn attach(pool: &PgPool, company_id: Uuid, key: &AccessKey, media: &str, digest: bool) {
        let id = Uuid::now_v7();
        let content_type = if media == "xml" {
            "application/xml"
        } else {
            "application/pdf"
        };
        sqlx::query(
            "INSERT INTO finance.documents (id, company_id, doc_type, created_by, created_at, updated_at)
             VALUES ($1, $2, 'nota_fiscal', $3, now(), now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.document_versions
               (id, company_id, document_id, number, media, content_type, size_bytes, sha256,
                uploaded_by, uploaded_at)
             VALUES ($1, $2, $3, 1, $4, $5, 10, $6, $7, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(id)
        .bind(media)
        .bind(content_type)
        .bind("a".repeat(64))
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.document_invoices
               (document_id, company_id, doc_type, source, access_key, signature, content_digest)
             VALUES ($1, $2, 'nota_fiscal', $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(company_id)
        .bind(if media == "xml" { "xml" } else { "manual" })
        .bind(key.as_str())
        .bind((media == "xml").then_some("valid"))
        .bind((media == "xml" && digest).then_some(DIGEST))
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test]
    async fn tells_the_xml_note_finance_holds_for_a_key_and_only_for_the_company(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let company = Uuid::now_v7();
        let other = Uuid::now_v7();
        let (with_xml, from_pdf, unknown) = (key(1), key(2), key(3));
        attach(&pool, company, &with_xml, "xml", true).await;
        attach(&pool, company, &from_pdf, "pdf", false).await;
        let directory = FinanceDocumentDirectory::new(pool.clone());

        let found = directory
            .by_access_key(
                company,
                &[with_xml.clone(), from_pdf.clone(), unknown.clone()],
            )
            .await
            .unwrap();
        let elsewhere = directory
            .by_access_key(other, &[with_xml.clone(), from_pdf.clone()])
            .await
            .unwrap();

        assert_eq!(found.len(), 2);
        let xml = found.iter().find(|doc| doc.access_key == with_xml).unwrap();
        assert_eq!(xml.xml_sha256.as_deref(), Some("a".repeat(64).as_str()));
        assert_eq!(xml.signed_digest.as_deref(), Some(DIGEST));
        let pdf = found.iter().find(|doc| doc.access_key == from_pdf).unwrap();
        assert_eq!(
            (pdf.xml_sha256.clone(), pdf.signed_digest.clone()),
            (None, None)
        );
        assert!(elsewhere.is_empty());
    }
}
