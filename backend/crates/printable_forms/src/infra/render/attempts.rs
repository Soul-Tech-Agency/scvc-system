use std::cell::Cell;
use std::future::Future;

tokio::task_local! {
    static RENDER_SLOT_TAKEN: Cell<bool>;
}

pub async fn track_renders<F: Future>(work: F) -> (F::Output, bool) {
    RENDER_SLOT_TAKEN
        .scope(Cell::new(false), async move {
            let output = work.await;
            (output, RENDER_SLOT_TAKEN.with(Cell::get))
        })
        .await
}

pub(crate) fn record_render_slot() {
    let _ = RENDER_SLOT_TAKEN.try_with(|taken| taken.set(true));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_request_that_took_a_render_slot_is_tracked_as_rendered() {
        let ((), rendered) = track_renders(async { record_render_slot() }).await;

        assert!(rendered);
    }

    #[tokio::test]
    async fn a_request_that_took_no_render_slot_is_tracked_as_not_rendered() {
        let ((), rendered) = track_renders(async {}).await;

        assert!(!rendered);
    }

    #[test]
    fn recording_outside_a_tracked_request_does_nothing() {
        record_render_slot();
    }
}
