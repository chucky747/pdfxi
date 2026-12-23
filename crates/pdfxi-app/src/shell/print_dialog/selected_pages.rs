//! Give the native print dialog a document containing only the validated
//! selection. Neither All nor an edited driver range can restore omitted pages.

use pdfxi_render::{
    CancellationToken, PageDimensions, PageIndex, Progress, RenderError, RenderedPage, Renderer,
};

pub(super) struct SelectedPages<'a> {
    pub(super) source: &'a dyn Renderer,
    pub(super) pages: &'a [usize],
}

/// The selected pages without the plan's copies.
///
/// The Windows dialog owns the copy count and repeats the whole job itself, so
/// a list that already contains the copies would print them twice.
pub(super) fn once_each(mut planned: Vec<usize>) -> Vec<usize> {
    planned.dedup();
    planned
}

impl SelectedPages<'_> {
    fn original(&self, page: PageIndex) -> Result<PageIndex, RenderError> {
        self.pages
            .get(page.get())
            .copied()
            .map(PageIndex::new)
            .ok_or(RenderError::PageOutOfRange(page.get()))
    }

    pub(super) fn current(&self, original: usize) -> usize {
        self.pages.binary_search(&original).unwrap_or(0)
    }
}

impl Renderer for SelectedPages<'_> {
    fn render_page(
        &self,
        page: PageIndex,
        scale: f32,
        cancellation: &CancellationToken,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<RenderedPage, RenderError> {
        self.source
            .render_page(self.original(page)?, scale, cancellation, progress)
    }

    fn page_count(&self) -> Result<usize, RenderError> {
        Ok(self.pages.len())
    }

    fn page_size(&self, page: PageIndex) -> Result<PageDimensions, RenderError> {
        self.source.page_size(self.original(page)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::{
        DialogPageChoice, PrintContext, PrintModel, PrintPageRange, resolve_dialog_pages,
    };

    struct NumberedPages;

    impl Renderer for NumberedPages {
        fn render_page(
            &self,
            page: PageIndex,
            _: f32,
            cancellation: &CancellationToken,
            _: &mut dyn FnMut(Progress),
        ) -> Result<RenderedPage, RenderError> {
            cancellation.check()?;
            Ok(RenderedPage::empty(page))
        }

        fn page_count(&self) -> Result<usize, RenderError> {
            Ok(5)
        }

        fn page_size(&self, page: PageIndex) -> Result<PageDimensions, RenderError> {
            Ok(PageDimensions {
                width_pt: (page.get() + 1) as f32,
                height_pt: 100.0,
            })
        }
    }

    /// Two copies of three pages are six sheets, not twelve.
    #[test]
    fn copies_are_left_to_the_native_dialog() {
        let model = PrintModel {
            range: PrintPageRange::Custom("1-2,5".into()),
            copies: 2,
            ..PrintModel::default()
        };
        let plan = model
            .build_plan(&PrintContext::new(5, 1, &[]))
            .expect("valid job");
        assert_eq!(plan.pages.len(), 6, "the plan itself includes copies");
        let pages = once_each(plan.pages);
        assert_eq!(pages, [0, 1, 4]);
        let job = SelectedPages {
            source: &NumberedPages,
            pages: &pages,
        };
        let choose = |current, from, to| DialogPageChoice {
            all: false,
            current,
            page_numbers: !current,
            from,
            to,
        };
        let sent = |choice| -> Vec<usize> {
            resolve_dialog_pages(choice, pages.len(), job.current(1))
                .expect("driver selection")
                .into_iter()
                .map(|index| job.original(PageIndex::new(index)).expect("page").get())
                .collect()
        };
        // Part of the job, and the Current choice, still map to real pages.
        assert_eq!(sent(choose(false, 2, 3)), [1, 4]);
        assert_eq!(sent(choose(true, 1, 1)), [1]);
    }

    #[test]
    fn native_confirmation_cannot_restore_omitted_pages() {
        for (expression, expected) in [("1-3,5", vec![1, 2, 3, 5]), ("1,5", vec![1, 5])] {
            let model = PrintModel {
                range: PrintPageRange::Custom(expression.into()),
                ..PrintModel::default()
            };
            let plan = model
                .build_plan(&PrintContext::new(5, 3, &[]))
                .expect("valid job");
            let job = SelectedPages {
                source: &NumberedPages,
                pages: &plan.pages,
            };
            let count = job.page_count().expect("page count");
            assert_eq!(job.current(3), 0);
            assert_eq!(job.current(4), count - 1);
            let cancel = CancellationToken::new();
            for all in [false, true] {
                let choice = DialogPageChoice {
                    all,
                    current: false,
                    page_numbers: !all,
                    from: 1,
                    to: count as u16,
                };
                let mut sent = Vec::new();
                for index in
                    resolve_dialog_pages(choice, count, job.current(3)).expect("driver selection")
                {
                    let page = PageIndex::new(index);
                    let raster = job
                        .render_page(page, 1.0, &cancel, &mut |_| {})
                        .expect("raster");
                    let number = raster.page().get() + 1;
                    assert_eq!(
                        job.page_size(page).expect("dimensions").width_pt,
                        number as f32
                    );
                    sent.push(number);
                }
                assert_eq!(sent, expected);
            }
            let subset = DialogPageChoice {
                all: false,
                current: false,
                page_numbers: true,
                from: count as u16,
                to: count as u16,
            };
            let last = resolve_dialog_pages(subset, count, job.current(3)).expect("last only");
            assert_eq!(last, vec![count - 1]);
            assert_eq!(job.original(PageIndex::new(last[0])).expect("map").get(), 4);
            assert!(job.page_size(PageIndex::new(count)).is_err());
            cancel.cancel();
            assert!(
                job.render_page(PageIndex::new(0), 1.0, &cancel, &mut |_| {})
                    .is_err()
            );
        }
    }
}
