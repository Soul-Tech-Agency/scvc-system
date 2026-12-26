use std::sync::Arc;

use shared_kernel::print_image::ImagePurpose;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::image_repository::ImageRepository;
use crate::application::usecases::template::require_manage_draft;
use crate::enterprise::entities::template_image::TemplateImage;

pub struct ListImagesRequest {
    pub purpose: Option<ImagePurpose>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Debug)]
pub struct ListImagesResponse {
    pub data: Vec<TemplateImage>,
    pub meta: PageMeta,
}

pub struct ListImagesUseCase {
    images: Arc<dyn ImageRepository>,
}

impl ListImagesUseCase {
    pub fn new(images: Arc<dyn ImageRepository>) -> Self {
        Self { images }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListImagesRequest,
    ) -> Result<ListImagesResponse, UseCaseError> {
        require_manage_draft(actor)?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let found = self
            .images
            .list(actor.company_id(), request.purpose, &page)
            .await?;
        Ok(ListImagesResponse {
            data: found.items,
            meta: PageMeta::new(&page, found.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::image_repository::FakeImageRepository;
    use crate::application::usecases::image::testing::sample;
    use crate::application::usecases::template::testing::*;

    fn request(purpose: Option<ImagePurpose>) -> ListImagesRequest {
        ListImagesRequest {
            purpose,
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn lists_the_images_of_the_company_by_purpose() {
        let images = Arc::new(FakeImageRepository::default());
        let logo = TemplateImage {
            purpose: ImagePurpose::Logo,
            ..sample(company(), "Marca")
        };
        images.images.lock().unwrap().extend([
            sample(company(), "Fachada"),
            logo.clone(),
            sample(other_company(), "Alheia"),
        ]);
        let usecase = ListImagesUseCase::new(images);

        let all = usecase.handle(&manager(), request(None)).await.unwrap();
        let logos = usecase
            .handle(&manager(), request(Some(ImagePurpose::Logo)))
            .await
            .unwrap();

        assert_eq!((all.data.len(), all.meta.total), (2, 2));
        assert_eq!(logos.data, [logo]);
        let named = usecase.handle(&assistant(), request(None)).await.unwrap();
        assert_eq!(named.data, all.data);
    }

    #[tokio::test]
    async fn only_a_member_who_manages_templates_lists() {
        let usecase = ListImagesUseCase::new(Arc::new(FakeImageRepository::default()));
        for actor in [issuer(), reader(), reading_assistant(), integration()] {
            let refused = usecase.handle(&actor, request(None)).await.unwrap_err();
            assert_eq!(code(&refused), "forbidden");
        }
    }
}
